//! Streams of public words typed through the engine: every word must come out as the fixtures have it, without Hunspell and
//! with it. The Python build wrote them; a change that means to change a word writes them again (`ks-replay
//! battery-public.jsonl <report> [--speller]`, the report gzipped as the fixture). The upper-case head wrote them on
//! 10.11.2026 with the installed pair, which has no weights for it yet: the lone-word and short-message heads no longer
//! answer a token in capitals, and 7 rows (4 with Hunspell) came out otherwise; a pair with the head installed writes them
//! again. Written once more on 15.11.2026, when the head came to answer only a pair its counts settle and those heads
//! answer the rest as before: of the Python's rows 2 differ in either mode, `ШЕ` alone before a colon, whose pair (`IT`) the
//! head answers, and the word after it. Written again on 18.11.2026 with the pair of corpus v88 installed, which carries
//! the upper-case and common-reading heads: 35 rows differ in either mode. Right now by the battery's labels: `ШЕ`, `BN`
//! and `КЗ` in capitals, and the words they stand by (10). Wrong now by its labels: `ща` opening a text that goes on in
//! English typed in the Russian layout, which the common-reading head keeps where the label wants `of`, with the words
//! after it (10), and `DKRCV`, which the upper-case head converts to `ВЛКСМ` where the label keeps the keys (2). The
//! rest (13) change the reading a word was typed in, not whether it ends right. Written again on 23.11.2026, when the
//! first word typed after a caret move came to wait for the word after it: one row differs in either mode, the first
//! word of a stream that opens after a caret move, typed in the English layout before Russian words typed so too, which
//! stayed as typed and is now converted with the word after it, as its label has it. Written again on 26.11.2026, when the
//! replay came to give the prefix model the index the program gives it (`Resources::prefix_index`): the installed
//! prefix_v2 reads the lexicon without the supplement, as users have run it since 0.37.0, where the replay had given it
//! every word the reference model holds. Nothing changes for users; the battery now types as their program does. 57 rows
//! differ without Hunspell and 39 with it: by the battery's labels 20 and 18 are right that were wrong, 28 and 15 wrong that
//! were right, the rest change the reading a word was typed in. Most are a word ending in a sign that is a letter of the
//! other layout (`zgydvy;`, labelled `япнвмнж`), switched now at the boundary rather than with that sign. Written again
//! on 08.12.2026, when `take_along` came to keep a single-letter word after a Latin token when other words precede on the
//! line and cross-layout `?`/`/` right after an English word converts with a following converted Russian word: 52 rows
//! differ without Hunspell and 53 with it (5 right that were wrong, 14 and 13 wrong that were right, the rest changing the
//! sign on another reading); 2 are single letters (`D` -> `В`, `e` -> `у`, both right) and 50/51 are `?` -> `,` or `/` -> `.`
//! on synthetic streams where an English word with `?` precedes an unrelated lowercase Russian word typed in the English layout.
//! Written again on 09.12.2026, when mid-word early return was enabled after a dead switched-to prefix: 1 row differs in
//! either mode (`djghjcs...` continued after early-switched `вшдгеу:` now returns early to Russian at key 5).
//! Written again on 10.12.2026, with the promoted v98 pair (`context-v3-b9dd8723896c` + `prefix-v5-daeb02b15087`) installed:
//! 295 rows differ without Hunspell and 289 with it (32 right that were wrong, 99 wrong that were right, 164/158 changing
//! reading or sign timing; most shifts are earlier `prefix-v5` switches on trailing-punctuation synthetic tokens, with
//! `early:right` rising from 688/709 to 1222/1216).
//! Written again on 10.12.2026 (cycle v99, the v98 pair installed), when a converted lone word came to go back with its
//! neighbour whose sign was split off its end (`revert_with_next_word` with the split signs): the model is asked again
//! about the word before such a neighbour, and 2 rows differ in either mode, both of them that question. `Dhe` before
//! `судштуб` (`celine,`) now stays as its label has it, and `rfr` before `ащщ_ифкж` (`foo_bar;`) now stays where its label
//! wants `как`.
//! Written again on 15.12.2026, when a lone letter converted at the start of a text came to stay converted before a word of
//! the other language (`stays_converted`): 2 rows differ in either mode, `j` before `url?` and `e` before `mercury`. Their
//! labels keep the letters: the streams are random words, and in written text such a letter is a Russian one.
//! Written again on 18.12.2026, when a word that waits for the next one no longer holds back the early switch of that
//! word: 26 rows differ without Hunspell and 27 with it (13 right that were wrong, 5 and 6 wrong that were right, the rest
//! changing the reading of a sign), and `early:word` rises from 2681 to 2754. The wrong ones are a sign typed after a word
//! switched while it was typed (`gjcgtib.` is now `поспешию`, as a word that waits for nothing already became); the right
//! ones are the waiting words that now go with their switched neighbour (`f`, `D`, `e`, `z`).
//! Written again on 19.12.2026, when that change met the signs of the Russian layout after an English word and the lone
//! letter that stays converted at the start of a text, and a word converted at its space that waits to be decided again
//! still holds the next word's early switch back: against the rows of the cycle alone 340 rows differ without Hunspell
//! and 339 with it, 300 and 299 right that were wrong (mostly a sign typed after a word switched while it was typed, now
//! the sign of the layout it was typed in: `ыущгд?` is `seoul?`, `цу?` `we?`), 17 wrong that were right (a sign after
//! such a word that goes with its letters, `gjcgtib.` as `поспешию`, and lone letters before a sign that now stay, `b.`,
//! `d!`, `z?`), the rest changing a reading off the label either way.
//! Written again on 22.12.2026, with the pair of cycle v110 (`context-v3-3b869ea1d416`) installed: 161 rows differ without
//! Hunspell and 160 with it, 33 and 32 right that were wrong, 51 wrong that were right, the rest changing a reading off the
//! label. The wrong ones are for the most part keys left on purpose among words of the other language (`ytttn;`, `ddjlt.`,
//! `ljerc;`), whose reading is a Russian word, and `vs.` that opens a text, which every pair before made `мы.` of
//! (`us vs. them` typed right became `us мы. them`).
//! Written again on 23.12.2026, with the pair of cycle v111 (`context-v3-7da2fbfacec5`) installed, whose head of short words
//! reads the word before the token: 3 rows differ in either mode, `шт:` after `the:`, which is `in:` now as its label has it,
//! the word after it, and `ещ)` after a Russian word, whose label keeps the letters and which is `to)`.
//! Written again on 24.12.2026, in cycle v112, when a word converted into Russian came to go back before a word of the
//! other language only where the model is sure of the keys (`RUSSIAN_WORD_LEAVES_PROBABILITY`): 9 rows differ in either
//! mode, and the pair of the cycle (`context-v3-debe2a593049`) changes none. Five are right that were wrong (`gj`, `rfr`,
//! `yf`, `yyt.` and the sign after `ghbdtn;...`), four wrong that were right, keys left on purpose in streams of random
//! words, whose reading is a Russian word (`gj`, `Vths`, `Dhe`, `ghbdtn;...`).
//! Written again on 25.12.2026, with the pair of cycle v113 (`context-v3-e606900141be`, `prefix-v6-304155168d4c`) installed,
//! whose head of Latin names reads the short ones and those with signs after them, and whose word-start model switches at the
//! second letter: 127 rows differ without Hunspell and 128 with it. 44 and 45 are right that were wrong (`фюию` is `a.b.`,
//! `еруж` `the;`), 28 and 27 wrong that were right: keys left on purpose in streams of random words (`ytn`, `yf...`), and a sign
//! typed by its key of the English layout right after the Russian word that key's layout was left for (`но,` came out `ноб`).
//! Written again on 25.12.2026, in cycle v114, when the signs after an English word came to be read as the Russian layout has
//! them while the program is the one that put the English layout on (`kept_signs.rs`), with the pair of the cycle
//! (`context-v3-e5ca3d6f8d12`): 227 rows differ without Hunspell and 232 with it, and nearly all in a sign alone. 32 are right that
//! were wrong (`at^` is `at:`), 36 and 38 wrong that were right: a question mark typed by its key of the English layout between
//! two words of a random stream, which is the comma between two words of a sentence. The rest change a sign off the label either way.
//! Written again on 26.12.2026, in cycle v115, when keys typed while a correction waits came to go with it and a letter alone got a head
//! of its own (`context-v3-d4f6bd55f352`): 54 rows differ in either mode. 20 and 21 are right that were wrong (`Z.` is `Я.`, `d/` is `в.`,
//! `vuejs^` `vuejs:`), 9 and 7 wrong that were right, most of them a letter alone between random words of both scripts. The rest
//! change the reading a word was typed in.
//! Written again on 26.12.2026, in cycle v116, when the parts of a word joined by a hyphen came to be put right while it is typed and
//! the short words both languages write got a head of their own (`context-v3-c019a1e1fcb5`): 52 rows differ without Hunspell and 55
//! with it. 19 and 21 are right that were wrong (`"ghbdtn":` was `@ghbdtn@:`, `how^` is `how:`), 10 and 10 wrong that were right:
//! seven are a Russian name after a hyphen whose keys this stream left on purpose (`mongo-cthdbcf` is `mongo-сервиса`).
//! Written again on 27.12.2026, in cycle v117, when a word came to be switched at its third and fourth letters by how words of either
//! language begin, and the signs of a Russian word begun in the English layout to be read as signs (`prefix-v6-29042135167d`): 256
//! rows differ without Hunspell and 253 with it. 77 are right that were wrong in either, nearly all a sign after such a word
//! (`запустиб` is `запусти,`); 19 and 18 wrong that were right, half of them a sign after a Russian word that this stream types by
//! its English key (`xnj.` is `чтою`: the layout is the Russian one by then, where that key is a letter). The rest change the reading a
//! word was typed in.
//! Written again on 27.12.2026, in cycle v118, when the Russian layout came to go back after an English word in a Russian line
//! (`layout_back.rs`): 960 rows differ without Hunspell and 959 with it, four in five of them in the layout the word was typed in
//! alone. 68 and 63 are right that were wrong (`npm&` is `npm?`, `PJH?` after an English word `ЗОР,`), 74 and 71 wrong that were right:
//! most are a sign typed by its key of the English layout, which was on there before and is not now (`навигатор,` is `навигаторб`),
//! or a word of a random stream whose keys were left in English letters on purpose.
//! Written again on 28.12.2026, in cycle v119, when a colon and a semicolon after a word turned early came to be right as they are typed,
//! and words in capitals and names with two of them to be known by their first letters (`prefix-v6-f4b3707a914a`): 5 rows differ without
//! Hunspell and 6 with it. None is right or wrong by its label for it: `musket$` is `musket;` in a stream that means `ьгылуе;`.
//! Written again on 29.12.2026, for 0.96.4, when a question mark after an English word came to wait for the next one: 13 rows differ
//! without Hunspell and 12 with it, nearly all a comma in the record and the question mark now, and five are right that were wrong (`gave?`).
//! Written again on 29.12.2026, in cycle v121, with a head of letters and digits that learned news, web pages, plain speech and written
//! sentences beside messages of developers: 16 rows differ in either. One is right that was wrong, and six wrong that were right: `м67` in
//! streams of random words, whose label keeps it and whose keys are a version (`v67`).
//! Written again the same day with the head that takes conversions back: 8 rows differ in either, two right that were wrong and three wrong that
//! were right, scraps whose keys are a short English word (`ещ` for `to`).
//! Written again on 30.12.2026, in cycle v122, when that head came to know how many pages spell a word so: 8 rows differ in either, three right that were
//! wrong and three wrong that were right, scraps again (`иу!` for `be!`).
//! Written again on 31.12.2026, in cycle v123, when a short word that is a whole message got a head of its own: 18 rows differ without
//! Hunspell and 19 with it, 9 and 10 of them right that were wrong (`vs)` is `мы)`, `еру?` is `the?`) and two wrong that were right: `DCT)`,
//! whose keys are `ВСЕ)`, and `lf,` after the user put the English layout back by hand. The rest change the reading a word was typed in.
//! Written again the same day, in cycle v124, when a rare Russian word came to go back beside a next word of the other language wherever its keys are the likelier
//! reading: 6 rows differ in either, `Dhe` right that was `Вру`, and `Нею` between random words and the sign of `at?` wrong that were right.
//! Written again on 01.01.2027, in cycle v126, with the head that tells a Russian word with a slip (`context-v3-2f3a4411a062`): 3 rows differ in
//! either, all in one stream of scraps. `иу!` is `be!`, right that was wrong; `ещю`, which is a slip of `ещё` as well as the keys of `to.`, stays
//! as typed, wrong that was right; and the word after them is typed in the other layout.
#![cfg(any(not(debug_assertions), coverage))]

use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn unpacked(name: &str, folder: &Path) -> PathBuf {
    let packed = std::fs::File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(format!("{name}.gz"))).expect("the fixture");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(packed).read_to_end(&mut bytes).expect("gzip");
    let path = folder.join(name);
    std::fs::write(&path, bytes).expect("the copy");
    path
}

/// The public battery replayed into `report` and compared with `reference`; `extra` goes on the command line.
fn replayed(folder: &Path, report: &Path, reference: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ks-replay"))
        .arg(folder.join("battery-public.jsonl"))
        .arg(report)
        .arg("--compare")
        .arg(reference)
        .args(extra)
        .env("FIELD_ENTER", "1")
        .env("KS_RESOURCES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("it runs")
}

/// The comparison lines of a replay, and that it found every word as the reference has it.
fn assert_same(output: &Output) {
    let text = String::from_utf8_lossy(&output.stdout);
    let shown = text.lines().filter(|line| line.starts_with("rows ") || line.starts_with("  ")).collect::<Vec<_>>().join("\n");
    assert!(output.status.success(), "{shown}\n{}", String::from_utf8_lossy(&output.stderr));
    assert!(shown.contains("differing 0"), "{shown}");
}

#[test]
fn every_word_comes_out_as_recorded() {
    let folder = std::env::temp_dir().join(format!("ks-battery-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the folder");
    unpacked("battery-public.jsonl", &folder);
    let reference = unpacked("rows-public.json", &folder);
    assert_same(&replayed(&folder, &folder.join("report.json"), &reference, &[]));
    std::fs::remove_dir_all(&folder).expect("cleaned");
}

fn sha256_of(path: &Path) -> String {
    let digest = Sha256::digest(std::fs::read(path).expect("a dictionary file"));
    digest.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("a string takes it");
        text
    })
}

/// Whether the program finds Hunspell and, for both locales, the dictionary and affix files `model/intent_v1/config.json`
/// pins for the external evaluation: the Python reference with Hunspell was made on those, and its `reference_models(True)`
/// refuses any other.
fn pinned_dictionaries() -> Result<(), String> {
    let config: Value =
        serde_json::from_slice(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../model/intent_v1/config.json")).expect("the config"))
            .expect("the config is JSON");
    let spellers = ks_hunspell::hunspell_speller(ks_config::history::data_dir());
    for locale in ["en_US", "ru_RU"] {
        let speller = spellers(locale);
        if !speller.available() {
            return Err(format!("no Hunspell speller for {locale}"));
        }
        let dictionary = PathBuf::from(speller.source());
        let affix = dictionary.with_extension("aff");
        let pins = &config["external_evaluation"]["hunspell"][locale];
        for (path, pin) in [(dictionary, "dictionary_sha256"), (affix, "affix_sha256")] {
            if pins[pin].as_str() != Some(sha256_of(&path).as_str()) {
                return Err(format!("{} is not the file the reference was made with", path.display()));
            }
        }
    }
    Ok(())
}

/// Hunspell knows short words the lexicons do not (single Latin letters, two-letter forms), and so decides words the
/// replay without it decides otherwise: the replay with `--speller` must answer as the Python's replay whose reference
/// models spell-check (`reference_models(True)`), not as the one without.
#[test]
fn with_hunspell_every_word_comes_out_as_recorded_with_it() {
    if let Err(missing) = pinned_dictionaries() {
        eprintln!("{missing}: skipped");
        return;
    }
    let folder = std::env::temp_dir().join(format!("ks-battery-hunspell-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the folder");
    unpacked("battery-public.jsonl", &folder);
    let reference = unpacked("rows-public-hunspell.json", &folder);
    let report = folder.join("report.json");
    assert_same(&replayed(&folder, &report, &reference, &["--speller"]));
    // The dictionaries decide some of these words: the reference without them is not this one.
    let rows = |path: &Path| -> Vec<Value> {
        let document: Value = serde_json::from_slice(&std::fs::read(path).expect("a report")).expect("JSON");
        document["rows"].as_array().expect("rows").clone()
    };
    let without = rows(&unpacked("rows-public.json", &folder));
    let differing = rows(&report).iter().zip(&without).filter(|(with, without)| with != without).count();
    assert!(differing > 0, "Hunspell changed no word of the public battery");
    std::fs::remove_dir_all(&folder).expect("cleaned");
}
