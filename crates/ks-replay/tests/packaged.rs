//! The engine over the tables of a package: it takes the term lists the package holds ready, and builds them itself where
//! the dictionaries are not the package's or the package holds none.

use ks_config::config::SettingsStore;
use ks_config::history::HistoryStore;
use ks_context::packaged::{write_tables, PACKAGED_LOCALES};
use ks_context::{ContextModel, ContextPolicy, VersionedPrefixModel};
use ks_engine::engine::{EngineCore, EngineParts};
use ks_lang::{LanguageModel, Resources};
use ks_replay::harness::{Backend, FakeClock};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn tree() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn core(resources: &Arc<Resources>, models: Vec<Arc<LanguageModel>>) -> EngineCore {
    let (clock, models_dir) = (FakeClock::new(), resources.resource_dir().join("models"));
    let ortho = ContextPolicy::load_ortho(resources, EngineCore::known_of(&models));
    let prefix_model = VersionedPrefixModel::default_model(&models_dir).map(Arc::new);
    let lexicon = prefix_model.as_ref().expect("the prefix model").prefix_lexicon();
    let (intent_model, intent_model_status) = resources.intent_model();
    EngineCore::from_parts(EngineParts {
        settings: Arc::new(SettingsStore::new(None)),
        history: Arc::new(HistoryStore::new(None, 10)),
        backend: Arc::new(Backend::new("app", 0, Vec::new())),
        learning: None,
        backend_label: "test".to_owned(),
        prefix_indexes: models.iter().map(|model| resources.prefix_index(model, lexicon)).collect(),
        intent_model,
        intent_model_status,
        protected_tokens: resources.protected_tokens(),
        context_policy: ContextPolicy::with_models(resources, None, ortho, ContextModel::try_load(&models_dir), Some(clock.read())),
        boundary_model: resources.boundary_policy(),
        prefix_model,
        prefix_terms: None,
        resource_dir: resources.resource_dir().to_path_buf(),
        clock: clock.read(),
        platform_reader: None,
        models,
    })
    .expect("the engine")
}

#[test]
fn an_engine_takes_the_term_lists_of_the_package_with_its_dictionaries() {
    // The word lists of the variable go before the package's: this test is about the package.
    if std::env::var_os("KEYSWITCH_MODEL_PATH").is_some() {
        let child = std::process::Command::new(std::env::current_exe().expect("this program")).env_remove("KEYSWITCH_MODEL_PATH").output().expect("this program runs");
        assert!(child.status.success(), "{}{}", String::from_utf8_lossy(&child.stdout), String::from_utf8_lossy(&child.stderr));
        return;
    }
    let (resources, lexicons) = (tree().join("resources"), [tree().join("model/intent_v1/sources")]);
    // Beside the build and not in the system's temporary folder: a package takes seventeen megabytes.
    let package = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ks-replay-packaged");
    write_tables(&resources, &lexicons[0], &package).expect("the tables");
    for name in ["protected_tokens.txt", "models/boundary-v2.json"] {
        std::fs::copy(resources.join(name), package.join(name)).expect("a copy");
    }
    let mapped = Resources::new(&package);
    let dictionaries = PACKAGED_LOCALES.map(|locale| mapped.engine_language_model(locale).expect("the dictionary"));
    let ready = core(&mapped, dictionaries.to_vec()).prefix_terms().expect("the lists of the package");
    let read = |locale: &str| {
        let words = Resources::new(&resources).supplement_words(locale).expect("the supplement");
        Arc::new(LanguageModel::load(locale, words.iter(), &lexicons, LanguageModel::disabled_speller()))
    };
    // Dictionaries read from the word lists: the lists are built with them, and come out the same.
    let built = core(&mapped, PACKAGED_LOCALES.map(read).to_vec()).prefix_terms().expect("the lists built");
    assert!(ready == built && ready.len()[0] > 1000, "{:?} {:?}", ready.len(), built.len());
    // The dictionaries of the package in another order are not the ones its lists were made with.
    let turned = core(&mapped, vec![dictionaries[1].clone(), dictionaries[0].clone()]).prefix_terms().expect("the lists built");
    assert_ne!(turned, ready);
    // A package without the lists: built again. One whose lists are damaged: none, and not others.
    let lists = Path::new(&package).join("models/prefix-terms.kst");
    std::fs::remove_file(&lists).expect("removed");
    assert_eq!(core(&mapped, dictionaries.to_vec()).prefix_terms().expect("the lists built"), built);
    std::fs::write(&lists, b"short").expect("a file");
    assert!(core(&mapped, dictionaries.to_vec()).prefix_terms().is_none());
    let _ = std::fs::remove_dir_all(&package);
}
