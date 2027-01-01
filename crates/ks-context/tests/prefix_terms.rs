//! The term lists a prefix model of schema four reads, and the features of that schema: what the lists say of each
//! reading of the keys, each reading's own orthotactic score, and a whole word or term at the start of the typed keys.
use ks_backend::FieldContext;
use ks_context::TermTables;
use ks_context::flat_table::{CountTables, load_term_frequency};
use ks_context::prefix_model::{PrefixInput, PrefixSide};
use ks_context::prefix_schema::{PrefixReaders, VersionedPrefixModel, features_with_readers};
use ks_context::prefix_terms::{PrefixTerms, TermEvidence, TermMatch};
use ks_lang::Resources;
use ks_lang::early_switch::PrefixLexicon;
use ks_lang::ortho_model::{OrthoModel, artifact_path};
use std::path::PathBuf;

fn resources() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"))
}

/// Term tables of a few words, in a folder of their own.
fn tables() -> TermTables {
    TermTables::load(&folder()).expect("the tables")
}

fn folder() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!("ks-prefix-terms-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).expect("a folder");
    let table = r#"{"cyrillic": {"бд": 3, "лямбду": 7, "руддщ": 2}, "english": {}, "latin": {"cntk": 5, "ghbdtn": 12, "github": 100, "gitlab": 30, "Git": 9}, "russian": {}}"#;
    std::fs::write(folder.join("context-term-frequency.json"), table).expect("a table");
    folder
}

/// The names that came after the old table's text are Latin words to all that ask of a whole word, and none to the lists of the word-start
/// model, which is fitted without them. A word of the old table keeps its count.
#[test]
fn recent_names_are_latin_words_but_open_no_word() {
    let folder = folder();
    let file = folder.join("context-recent-terms.json");
    assert_eq!(tables().recent().len(), 0);
    std::fs::write(&file, r#"{"latin": {"gitea": 6, "github": 7, "vllm": 3}}"#).expect("the recent names");
    let tables = TermTables::load(&folder).expect("the tables");
    let counts = |words: [&str; 4]| words.map(|word| tables.term("latin").count(word));
    assert_eq!(counts(["vllm", "gitea", "github", "gitlab"]), [3, 6, 100, 30]);
    assert_eq!(tables.term("cyrillic").count("vllm"), 0);
    let lists = PrefixTerms::build(["kubectl"].into_iter(), ["git"].into_iter(), &tables, known);
    assert_eq!([lists.lookup("vllm", 0), lists.lookup("gitea", 0)], [TermMatch::default(), TermMatch::default()]);
    assert_eq!(lists.lookup("gitlab", 0).exact.map(|evidence| evidence.count), Some(30));
    // A file that is no such table is refused, not passed over.
    std::fs::write(&file, r#"{"latin": {"vllm": "3"}}"#).expect("the recent names");
    assert!(TermTables::load(&folder).is_err());
    // The one the program ships.
    let shipped = TermTables::load(&resources().join("models")).expect("the shipped tables");
    assert!(["vllm", "chatgpt", "openai", "ollama", "pnpm"].iter().all(|name| shipped.recent().contains(name) && shipped.term("latin").contains(name)));
}

/// Words are added to the alphabet they are of: a file without that alphabet stays as it is, and a count a word has stays.
#[test]
fn words_are_added_to_their_own_alphabet_alone() {
    let file = folder().join("counts.json");
    let table = |text: &str| {
        std::fs::write(&file, text).expect("a table");
        load_term_frequency(&file, &["latin"], 1 << 10).expect("the table")
    };
    let read = || table(r#"{"latin": {"github": 100}}"#);
    let added = table(r#"{"latin": {"github": 7, "vllm": 3}}"#).into_alphabet("latin");
    let counts = |tables: CountTables| ["github", "vllm"].map(|word| tables.alphabet("latin").count(word));
    assert_eq!(counts(read().with_added("latin", &added)), [100, 3]);
    assert_eq!(counts(read().with_added("cyrillic", &added)), [100, 0]);
    assert_eq!(read().into_alphabet("cyrillic").len(), 0);
}

/// `привет` and `hello`: what the keys of `ghbdtn` and `руддщ` read as in the other layout.
fn known(word: &str, group: i64) -> bool {
    matches!((group, word), (1, "привет") | (0, "hello"))
}

#[test]
fn the_lists_say_what_each_term_and_each_longer_one_a_reading_begins_is() {
    let tables = tables();
    let terms = PrefixTerms::build(["kubectl", "gthd"].into_iter(), ["git", "Kubectl"].into_iter(), &tables, known);
    // `ghbdtn` and `руддщ` are words of the other layout typed in the wrong one: left out.
    assert_eq!(terms.len(), [6, 2]);
    assert_eq!(terms.lookup("gi", 0), TermMatch::default());
    let git = terms.lookup("GIT", 0);
    assert_eq!(git.exact, Some(TermEvidence { count: 9, identifier: false, protected: true }));
    assert_eq!(git.begins, Some(TermEvidence { count: 100, identifier: false, protected: false }));
    assert_eq!(terms.lookup("kube", 0).begins, Some(TermEvidence { count: 0, identifier: true, protected: true }));
    assert_eq!(terms.lookup("ghbdtn", 0), TermMatch::default());
    assert_eq!(terms.lookup("лям", 1).begins.map(|evidence| evidence.count), Some(7));
    assert_eq!(terms.lookup("руддщ", 1), TermMatch::default());
    assert_eq!(terms.lookup("zzz", 0), TermMatch::default());
    assert_eq!(PrefixTerms::default().len(), [0, 0]);
    // Closed to some tokens, the lists read as if they never held them, in either script.
    let closed = terms.without(&["git".to_owned(), "лямбду".to_owned()].into_iter().collect());
    assert_eq!(closed.len(), [5, 1]);
    assert_eq!(closed.lookup("git", 0).exact, None);
    assert_eq!(closed.lookup("git", 0).begins.map(|evidence| evidence.count), Some(100));
    assert_eq!(closed.lookup("лям", 1), TermMatch::default());
}

#[test]
fn schema_four_reads_the_lists_both_readings_scores_and_a_word_at_the_start() {
    let resources = Resources::new(resources());
    let (en, ru) = (resources.engine_language_model("en_US").expect("en"), resources.engine_language_model("ru_RU").expect("ru"));
    let (en_index, ru_index) = (resources.prefix_index(&en, PrefixLexicon::Plain), resources.prefix_index(&ru, PrefixLexicon::Plain));
    let sides = [&PrefixSide { index: &en_index, model: &en }, &PrefixSide { index: &ru_index, model: &ru }];
    let ortho = OrthoModel::load(&artifact_path(resources.resource_dir()), None, None, Some(resources.clone())).expect("the orthotactic model");
    let tables = tables();
    let terms = PrefixTerms::build(["kubectl"].into_iter(), ["git"].into_iter(), &tables, known);
    let item = |original: &str, alternative: &str, source_group: i64| PrefixInput { original: original.to_owned(), alternative: alternative.to_owned(), source_group, field: FieldContext::new("Editor", "1") };
    let both = PrefixReaders { ortho: Some(&ortho), terms: Some(&terms), typed_terms: None };
    let features = |input: &PrefixInput| features_with_readers(input, sides, 4, both).expect("schema four");
    let refused = |readers: PrefixReaders<'_>| features_with_readers(&item("cntk", "стел", 0), sides, 4, readers).expect_err("a refusal").message;
    assert!(refused(PrefixReaders { ortho: None, terms: Some(&terms), typed_terms: None }).contains("orthotactic"));
    assert!(refused(PrefixReaders { ortho: Some(&ortho), terms: None, typed_terms: None }).contains("term lists"));
    // Lists closed to the reading as typed alone: the typed term is not found, the other reading is still looked up.
    let none = PrefixTerms::default();
    let typed_closed = features_with_readers(&item("cntk", "стел", 0), sides, 4, PrefixReaders { typed_terms: Some(&none), ..both }).expect("schema four");
    assert!(!typed_closed.keys().any(|name| name.starts_with("term:typed:")) && features(&item("cntk", "стел", 0)).keys().any(|name| name.starts_with("term:typed:")));
    // A term of the table, with its count; the other reading is no term.
    let cntk = features(&item("cntk", "стел", 0));
    assert!(cntk.contains_key("term:typed:exact") && cntk.get("term:typed:exact:count").is_some_and(|count| *count > 0.0) && !cntk.keys().any(|name| name.starts_with("term:other")));
    assert!(cntk.contains_key("ortho:typed_mean") && cntk.contains_key("ortho:other_mean") && cntk.keys().any(|name| name.starts_with("ortho:both:")));
    assert!(cntk.keys().any(|name| name.starts_with("ortho:typed_step:4:")) && cntk.keys().any(|name| name.starts_with("ortho:other_step:4:")));
    // Typed in Cyrillic, the other reading is the term, which begins a longer one too.
    let git = features(&item("пше", "git", 1));
    assert!(git.contains_key("term:other:exact:protected") && git.contains_key("term:other:begins:count") && git.contains_key("term:other:begins"));
    // A term at the start of the typed keys and a tail that begins a term.
    let compound = features(&item("gitcntk", "пшесте", 0));
    assert!(compound.keys().any(|name| ["head:term:3", "head:word:3"].contains(&name.as_str())), "{compound:?}");
    assert!(compound.contains_key("head:tail:4") && compound.contains_key("head:tail_term"));
    // A tail that only begins a term, and a term of a list without counts.
    let begun = features(&item("gitgith", "пшепшер", 0));
    assert!(begun.contains_key("head:tail_term"), "{begun:?}");
    let listed = features(&item("kubectl", "лгиусед", 0));
    assert!(listed.contains_key("term:typed:exact:identifier") && !listed.contains_key("term:typed:exact:count"), "{listed:?}");
    // An English word at the start, whose tail goes on as English words do.
    let word = features(&item("homework", "рщьуцщкл", 0));
    assert!(word.contains_key("head:word:4") && word.contains_key("head:tail_continues"), "{word:?}");
    // No word at the start of keys that are none, and no reading without keys.
    let nothing = features(&item("xqzvj", "чйяма", 0));
    assert!(!nothing.keys().any(|name| name.starts_with("head:") || name.starts_with("term:")));
    let empty = features(&item("", "", 0));
    assert!(!empty.keys().any(|name| name.starts_with("ortho:typed_mean")));
}

#[test]
fn a_model_of_schema_four_answers_only_with_the_term_lists() {
    let model = ks_context::prefix_model::PrefixModel { weights: ks_context::flat_table::WeightTable::from_entries(vec![("bias", [0.0, 5.43, 0.0, 0.0])]), version: "prefix-v4-000000000000".to_owned(), conversion_threshold: 0.99 };
    let model = VersionedPrefixModel { model, feature_version: 4, thresholds: None, lexicon: None, minimum_characters: None, length_thresholds: None };
    assert!(model.needs_ortho() && model.needs_terms());
    // Its index holds every word of the language model, as it was trained.
    assert_eq!(model.prefix_lexicon(), PrefixLexicon::Held);
    let resources = Resources::new(resources());
    let (en, ru) = (resources.engine_language_model("en_US").expect("en"), resources.engine_language_model("ru_RU").expect("ru"));
    let (en_index, ru_index) = (resources.prefix_index(&en, model.prefix_lexicon()), resources.prefix_index(&ru, model.prefix_lexicon()));
    let sides = [&PrefixSide { index: &en_index, model: &en }, &PrefixSide { index: &ru_index, model: &ru }];
    let item = PrefixInput { original: "ghbd".to_owned(), alternative: "прив".to_owned(), source_group: 0, field: FieldContext::new("Editor", "1") };
    let ortho = OrthoModel::load(&artifact_path(resources.resource_dir()), None, None, Some(resources.clone())).expect("the orthotactic model");
    assert!(model.predict_with(&item, sides, Some(&ortho)).is_err());
    let terms = PrefixTerms::default();
    let answer = model.predict_with_readers(&item, sides, PrefixReaders { ortho: Some(&ortho), terms: Some(&terms), typed_terms: None }).expect("an answer");
    assert!((answer.probability - 0.987).abs() < 0.001);
}

#[test]
fn schema_five_scores_short_prefixes_and_per_length_thresholds() {
    use ks_context::context_model::ContextAction;
    use ks_context::prefix_schema::length_threshold_bucket;
    use sha2::{Digest as _, Sha256};

    assert_eq!((length_threshold_bucket(1), length_threshold_bucket(2), length_threshold_bucket(3), length_threshold_bucket(4), length_threshold_bucket(9)), (0, 0, 1, 2, 2));

    let folder = std::env::temp_dir().join(format!("ks-prefix-terms-v5-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let v5_table = r#"{"cyrillic": {"бд": 3, "лямбду": 7, "руддщ": 2}, "english": {}, "latin": {"cntk": 5, "ghbdtn": 12, "github": 100, "gitlab": 30, "Git": 9, "grep": 1000, "python": 9000}, "russian": {}}"#;
    std::fs::write(folder.join("context-term-frequency.json"), v5_table).expect("a table");
    let tables = TermTables::load(&folder).expect("the tables");
    let _ = std::fs::remove_dir_all(&folder);
    let terms = PrefixTerms::build(["kubectl", "go", "vtysh"].into_iter(), ["git", "kubectl"].into_iter(), &tables, known);
    assert_eq!(terms.lookup_min("g", 0, 2), TermMatch::default());
    assert_eq!(terms.lookup_min("go", 0, 2).exact.map(|ev| ev.identifier), Some(true));
    assert_eq!(terms.lookup_min("gi", 0, 2).begins.map(|ev| ev.count), Some(100));
    assert_eq!(terms.lookup_min("бд", 1, 2).exact.map(|ev| ev.count), Some(3));
    assert_eq!(terms.lookup_min("ля", 1, 2).begins.map(|ev| ev.count), Some(7));
    assert_eq!(terms.lookup_min("github", 0, 2).exact.map(|ev| ev.count), Some(100));

    let resources = Resources::new(resources());
    let (en, ru) = (resources.engine_language_model("en_US").expect("en"), resources.engine_language_model("ru_RU").expect("ru"));
    let (en_index, ru_index) = (resources.prefix_index(&en, PrefixLexicon::Held), resources.prefix_index(&ru, PrefixLexicon::Held));
    let sides = [&PrefixSide { index: &en_index, model: &en }, &PrefixSide { index: &ru_index, model: &ru }];
    let ortho = OrthoModel::load(&artifact_path(resources.resource_dir()), None, None, Some(resources)).expect("ortho");
    let readers = PrefixReaders { ortho: Some(&ortho), terms: Some(&terms), typed_terms: None };

    let features_role = |orig: &str, alt: &str, group: i64, before: &str, role: ks_backend::FieldRole| {
        let mut field = FieldContext::new("Editor", "1");
        field.before = before.to_owned();
        field.role = role;
        features_with_readers(&PrefixInput { original: orig.to_owned(), alternative: alt.to_owned(), source_group: group, field }, sides, 5, readers).expect("v5")
    };
    let features = |orig: &str, alt: &str, group: i64, before: &str| features_role(orig, alt, group, before, ks_backend::FieldRole::Unknown);

    let sign = features(",s", "бы", 0, "");
    assert_eq!(sign.get("v5:leading_sign:0:2"), Some(&1.0));
    assert_eq!(sign.get("v5:prev_script:0:2:none"), Some(&1.0));
    assert!(sign.contains_key("v5:src_zero_prev:0:2:none"));
    assert!(sign.contains_key("v5:tgt_known:0:2"));
    assert!(sign.keys().any(|key| key.starts_with("v5:freq_diff:0:2:")));
    assert!(sign.keys().any(|key| key.starts_with("v5:ortho_step:0:2:")));
    assert!(sign.keys().any(|key| key.starts_with("v5:ortho_typed_step:0:2:")));
    assert!(sign.keys().any(|key| key.starts_with("v5:ortho_other_step:0:2:")));

    // Unattested identifier (`go` without corpus count) emits hierarchical unattested features, not `term:typed:exact`.
    let term2 = features("go", "пщ", 0, "привет ");
    assert_eq!(term2.get("v5:src_known:0:2"), Some(&1.0));
    assert_eq!(term2.get("v5:src_unattested:0:exact"), Some(&1.0));
    assert_eq!(term2.get("v5:src_unattested:0:2:exact"), Some(&1.0));
    assert_eq!(term2.get("v5:src_unattested:0:2:exact:unknown"), Some(&1.0));
    assert!(!term2.contains_key("v5:src_exact_term:0:2") && !term2.contains_key("term:typed:exact"));
    assert_eq!(term2.get("v5:prev_script:0:2:cyr"), Some(&1.0));

    // Unattested Debian binary prefix (`vty` -> `vtysh`): hierarchical unattested features + `clear_head2`, no `term_freq_diff` duplication.
    let vty_prose = features_role("vty", "мен", 0, "для ", ks_backend::FieldRole::Text);
    assert_eq!(vty_prose.get("v5:src_unattested:0:begins"), Some(&1.0));
    assert_eq!(vty_prose.get("v5:src_unattested:0:3:begins"), Some(&1.0));
    assert_eq!(vty_prose.get("v5:src_unattested:0:3:begins:prose"), Some(&1.0));
    assert!(!vty_prose.contains_key("term:typed:begins") && !vty_prose.contains_key("term:typed:begins:identifier"));
    assert!(!vty_prose.keys().any(|key| key.starts_with("v5:term_freq_diff:")));
    assert_eq!(vty_prose.get("v5:clear_head2:0:vt"), Some(&1.0));

    let vty_term = features_role("vty", "мен", 0, "$ ", ks_backend::FieldRole::Terminal);
    assert_eq!(vty_term.get("v5:src_unattested:0:begins"), Some(&1.0));
    assert_eq!(vty_term.get("v5:src_unattested:0:3:begins"), Some(&1.0));
    assert_eq!(vty_term.get("v5:src_unattested:0:3:begins:technical"), Some(&1.0));

    // Attested term with `src_ev.completions == 0` emits `v5:term_freq_diff` against target lexicon frequency.
    let cntk_att = features("cntk", "стел", 0, "");
    assert_eq!(cntk_att.get("v5:src_exact_tier:0:4:rare"), Some(&1.0));
    assert!(cntk_att.keys().any(|key| key.starts_with("v5:term_freq_diff:0:4:")));

    // Attested and protected rarity tiers (protected, rare, medium, common, very_common) + target-side tiers (incl. unattested).
    let term_begin = features("gi", "пш", 0, "hello ");
    assert_eq!(term_begin.get("v5:src_begins_term:0:2"), Some(&1.0));
    assert_eq!(term_begin.get("v5:src_begins_tier:0:2:medium"), Some(&1.0));
    assert_eq!(term_begin.get("term:typed:begins"), Some(&1.0));
    assert_eq!(term_begin.get("v5:prev_script:0:2:lat"), Some(&1.0));

    let git_rare = features("git", "пше", 0, "");
    assert_eq!(git_rare.get("v5:src_exact_tier:0:3:rare"), Some(&1.0));
    assert_eq!(git_rare.get("v5:src_exact_term:0:3"), Some(&1.0));
    let kube_prot = features("kubectl", "лгиусед", 0, "");
    assert_eq!(kube_prot.get("v5:src_exact_tier:0:6:protected"), Some(&1.0));
    let grep_common = features("grep", "пкуз", 0, "");
    assert_eq!(grep_common.get("v5:src_exact_tier:0:4:common"), Some(&1.0));
    let py_very = features("python", "знерщт", 0, "");
    assert_eq!(py_very.get("v5:src_exact_tier:0:6:very_common"), Some(&1.0));
    let cyr_to_py = features("знер", "pyth", 1, "");
    assert_eq!(cyr_to_py.get("v5:tgt_begins_tier:1:4:very_common"), Some(&1.0));
    let cyr_to_cntk = features("стел", "cntk", 1, "");
    assert_eq!(cyr_to_cntk.get("v5:tgt_exact_tier:1:4:rare"), Some(&1.0));
    assert!(cyr_to_cntk.keys().any(|key| key.starts_with("v5:tgt_term_freq_diff:1:4:")));
    let cyr_to_vty = features("мен", "vty", 1, "");
    assert_eq!(cyr_to_vty.get("v5:tgt_begins_tier:1:3:unattested"), Some(&1.0));

    let both_zero = features("xqzv", "чйям", 0, "αβγ ");
    assert_eq!(both_zero.get("v5:both_empty:0:4"), Some(&1.0));
    assert_eq!(both_zero.get("v5:clear_head2:0:xq"), Some(&1.0));
    assert_eq!(both_zero.get("v5:prev_script:0:4:other"), Some(&1.0));

    let cyr_low = features("ьщ", "mo", 1, "Ёлка ");
    assert_eq!(cyr_low.get("v5:prev_script:1:2:cyr"), Some(&1.0));
    let low_idx = ks_lang::early_switch::PrefixIndex::new(["ьюри"], std::sync::Arc::new(ks_lang::tables::WordTable::default()));
    let low_sides = [&PrefixSide { index: &en_index, model: &en }, &PrefixSide { index: &low_idx, model: &ru }];
    let mut low_field = FieldContext::new("Editor", "1");
    low_field.before = "текст ".to_owned();
    let low_freq = features_with_readers(
        &PrefixInput { original: "ьюри".to_owned(), alternative: "m.hb".to_owned(), source_group: 1, field: low_field },
        low_sides,
        5,
        readers,
    )
    .expect("v5 low");
    assert!(low_freq.keys().any(|key| key.starts_with("v5:src_low_freq:1:4:")));

    // Also cover high completion count (> 50), uppercase `Ё` and lowercase `ё` Cyrillic context & empty input.
    let big = features("in", "шт", 0, "Абв ");
    assert_eq!(big.get("v5:src_comp:0:2:6"), Some(&1.0));
    let yo_upper = features("in", "шт", 0, "Ё ");
    assert_eq!(yo_upper.get("v5:prev_script:0:2:cyr"), Some(&1.0));
    let yo_lower = features("in", "шт", 0, "ё ");
    assert_eq!(yo_lower.get("v5:prev_script:0:2:cyr"), Some(&1.0));
    let _ = features("", "", 0, "123 ");

    // Load & validate schema 5 artifact with minimum_prefix_characters and length_conversion_thresholds.
    let weights_json = r#"{"bias":[0.0,6.5,0.0,0.0]}"#;
    let digest = format!("{:x}", Sha256::digest(weights_json.as_bytes()));
    let version = format!("prefix-v5-{}", digest.get(..12).unwrap_or_default());
    let write_and_load = |extra: &str| {
        static IDX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("ks-pv5-{}-{}.json", std::process::id(), IDX.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let raw = format!(
            r#"{{"actions":["keep","convert","wait","suggest"],"conversion_threshold":0.999,"conversion_thresholds":[0.999,0.999],"feature_version":5,"kind":"keyswitch.prefix-policy","prefix_feature_version":5,"version":"{version}","weights":{weights_json},"weights_sha256":"{digest}"{extra}}}"#
        );
        std::fs::write(&path, raw).unwrap();
        let res = VersionedPrefixModel::load(&path);
        let _ = std::fs::remove_file(&path);
        res
    };

    let model = write_and_load(r#","minimum_prefix_characters":2,"length_conversion_thresholds":[[0.999,0.9999],[0.9,0.985],[0.9,0.95]]"#).expect("valid v5");
    assert_eq!(model.minimum_characters(), 2);
    assert!(model.needs_ortho() && model.needs_terms());
    assert_eq!(model.prefix_lexicon(), PrefixLexicon::Held);
    assert!((model.threshold_for_length(0, 2) - 0.999).abs() < 1e-12);
    assert!((model.threshold_for_length(1, 2) - 0.9999).abs() < 1e-12);
    assert!((model.threshold_for_length(0, 3) - 0.9).abs() < 1e-12);
    assert!((model.threshold_for_length(1, 3) - 0.985).abs() < 1e-12);
    assert!((model.threshold_for_length(0, 4) - 0.9).abs() < 1e-12);
    assert!((model.threshold_for_length(1, 4) - 0.95).abs() < 1e-12);

    // softmax([0, 6.5, 0, 0])[1] ≈ 0.9955 -> waits at len=2 (0.999), converts at len=3 (0.9).
    let pred2 = model.predict_with_readers(&PrefixInput { original: ",s".to_owned(), alternative: "бы".to_owned(), source_group: 0, field: FieldContext::new("Editor", "1") }, sides, readers).expect("p2");
    assert_eq!(pred2.action, ContextAction::Wait);
    let pred3 = model.predict_with_readers(&PrefixInput { original: "ghb".to_owned(), alternative: "при".to_owned(), source_group: 0, field: FieldContext::new("Editor", "1") }, sides, readers).expect("p3");
    assert_eq!(pred3.action, ContextAction::Convert);

    let default_min = write_and_load("").expect("defaults ok");
    assert_eq!(default_min.minimum_characters(), 4);
    assert!((default_min.threshold_for_length(0, 2) - 0.999).abs() < 1e-12);

    assert!(write_and_load(r#","minimum_prefix_characters":1"#).is_err());
    assert!(write_and_load(r#","minimum_prefix_characters":13"#).is_err());
    assert!(write_and_load(r#","length_conversion_thresholds":[[0.84,0.99],[0.99,0.99],[0.99,0.99]]"#).is_err());
    assert!(write_and_load(r#","length_conversion_thresholds":[[0.5,0.99],[0.99,0.99],[0.99,0.99]]"#).is_err());
    assert!(write_and_load(r#","length_conversion_thresholds":"bad""#).is_err());
}
