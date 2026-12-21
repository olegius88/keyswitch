//! Coalesce unsent legacy fragments transactionally, without changing their bytes.
use ks_cast::To as _;
use serde_json::{Value, json};
use sqlite::params;

use crate::config::Config;
use crate::constants::{MAX_DOWNLOAD, MAX_FRAGMENTS_PER_BATCH, ZIP_MANIFEST_OVERHEAD_BYTES, ZIP_ENTRY_OVERHEAD_BYTES, MIN_FRAGMENTS_TO_COMPACT, BATCH_SCHEMA_VERSION};
use crate::error::{Error, Result};
use crate::store::{Bundle, Store, dumps};
use crate::timeutil::{iso_now, new_id, sha256_hex};
use crate::versions::MARKER_KIND;
use crate::zipfile::ZipWriter;

pub fn compact(store: &Store, config: &Config) -> Result<usize> {
    compact_with(store, config, MAX_DOWNLOAD, MAX_FRAGMENTS_PER_BATCH)
}

pub fn compact_with(store: &Store, config: &Config, limit: usize, max_fragments: usize) -> Result<usize> {
    let destination = config.destination();
    let rows: Vec<Bundle> = {
        let mut statement = store.db.prepare("SELECT * FROM bundles WHERE destination=? AND indexed=0 AND file_id IS NULL ORDER BY created,id")?;
        let found = statement.query_map([&destination], Bundle::from_row)?;
        found.collect::<sqlite::Result<_>>()?
    };
    struct Group {
        key: (Value, Value),
        selected: Vec<usize>,
        estimated: usize,
        full: bool,
    }
    let mut groups: Vec<Group> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let meta = row.metadata();
        if meta["batch"].as_bool().unwrap_or(false) || meta["kind"].as_str() == Some(MARKER_KIND) {
            continue;
        }
        let version = meta["keyswitch_version"].clone();
        let truthy = version.as_str().is_some_and(|text| !text.is_empty());
        let key = (if truthy { meta["source_id"].clone() } else { Value::Null }, version);
        let position = if let Some(position) = groups.iter().position(|group| group.key == key) { position } else {
            groups.push(Group { key, selected: Vec::new(), estimated: ZIP_MANIFEST_OVERHEAD_BYTES, full: false });
            groups.len() - 1
        };
        let group = &mut groups[position];
        if group.full {
            continue;
        }
        // ZIP_STORED: payload lengths plus conservative per-entry/manifest overhead.
        let cost = row.payload.as_ref().map_or(0, Vec::len) + row.meta.len() + ZIP_ENTRY_OVERHEAD_BYTES;
        if group.estimated + cost > limit || group.selected.len() >= max_fragments {
            group.full = true;
            continue;
        }
        group.selected.push(index);
        group.estimated += cost;
    }
    let Some(chosen) = groups.iter().find(|group| group.selected.len() >= MIN_FRAGMENTS_TO_COMPACT) else {
        return Ok(0);
    };
    let selected: Vec<&Bundle> = chosen.selected.iter().map(|index| &rows[*index]).collect();
    let mut archive = ZipWriter::new();
    let mut manifest = Vec::new();
    for row in &selected {
        let mut meta = row.metadata();
        let name = format!("fragments/{}.zip", row.id);
        archive.write(&name, row.payload.as_deref().unwrap_or_default(), false);
        meta["archive"] = json!(name);
        manifest.push(meta);
    }
    archive.write("manifest.json", dumps(&json!({"schema": 1, "fragments": manifest}), false).as_bytes(), false);
    let payload = archive.finish();
    let identifier = new_id();
    let mut meta = json!({
        "schema": BATCH_SCHEMA_VERSION, "batch": true, "bundle_id": identifier, "device_id": config.device_id, "device_name": config.device_name,
        "source_label": format!("Пакет из {} фрагментов", selected.len()), "fragments": selected.len(), "created_at": iso_now(),
        "sha256": sha256_hex(&payload), "size": payload.len(),
    });
    let first = selected[0].metadata();
    meta["keyswitch_version"] = first["keyswitch_version"].clone();
    if first["keyswitch_version"].as_str().is_some_and(|text| !text.is_empty()) {
        meta["source_id"] = first["source_id"].clone();
    }
    replace_fragments(store, &selected, &destination, &identifier, &meta, &payload)?;
    Ok(selected.len())
}

/// The package takes the place of its fragments in one transaction, or nothing changes.
fn replace_fragments(store: &Store, selected: &[&Bundle], destination: &str, identifier: &str, meta: &Value, payload: &[u8]) -> Result<()> {
    let transaction = store.db.unchecked_transaction()?;
    let before: usize = selected.iter().map(|row| row.payload.as_ref().map_or(0, Vec::len)).sum();
    if store.bytes_for(destination)? - before.to::<i64>() + payload.len().to::<i64>() > store.capacity {
        return Err(Error::QueueFull("Для упаковки не хватает места в очереди. Фрагменты сохранены.".to_owned()));
    }
    for row in selected {
        if store.db.execute("DELETE FROM bundles WHERE id=? AND file_id IS NULL AND indexed=0", [&row.id])? != 1 {
            return Err(Error::Runtime("Очередь изменилась во время упаковки; упаковка отменена.".to_owned()));
        }
    }
    store.db.execute(
        "INSERT INTO bundles(id,destination,created,name,meta,payload) VALUES (?,?,?,?,?,?)",
        params![identifier, destination, selected[0].created, format!("lc-batch-{identifier}.zip"), dumps(meta, false), payload],
    )?;
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn a_queue_that_changed_under_the_packing_stays_as_it_is() {
        let folder = std::env::temp_dir().join(format!("lc-batching-{}", new_id()));
        let store = Store::open(&folder).expect("the queue");
        let metadata = json!({"bundle_id": "a"});
        store.enqueue_event("place", &metadata, b"x", "a.zip", &[]).expect("queued");
        let rows = store.queue("place").expect("the queue");
        let selected: Vec<&Bundle> = rows.iter().collect();
        store.db.execute("DELETE FROM bundles", []).expect("deleted");
        let refused = replace_fragments(&store, &selected, "place", "b", &metadata, b"y");
        drop(selected);
        assert!(matches!(refused, Err(Error::Runtime(_))), "{refused:?}");
        drop(rows);
        drop(store);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
