//! The tables of a package: `ks-pack` makes them of the files of the repository, and the program that has nothing beside
//! them answers as the one that reads those files.

use ks_context::context_model::{ContextModel, TermTables, ALNUM_ALPHABETS, SHORT_ALPHABETS, TERM_ALPHABETS};
use ks_context::flat_table::{write_artifact_table, CountTable, WeightSpec, WeightTable};
use ks_context::packaged::{write_tables, PACKAGED_LOCALES};
use ks_context::prefix_schema::VersionedPrefixModel;
use ks_context::prefix_terms::PrefixTerms;
use ks_context::typo_correction::{packaged_lexicon, TypoLexicon};
use ks_lang::early_switch::PrefixLexicon;
use ks_lang::intent_model::{CorrectionTrigger, IntentModelInput};
use ks_lang::ortho_model::{artifact_path, OrthoEvidence, OrthoModel};
use ks_lang::yo::YoTable;
use ks_lang::{LanguageModel, Resources};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The variable that names a folder of word lists in the place of the package's own. The tests of a tree run with it set
/// where the system has no word lists, and a package is opened without it: such a test runs again as a process of its own.
const MODEL_PATH: &str = "KEYSWITCH_MODEL_PATH";
const CHILD: &str = "KS_PACKAGED_TEST_CHILD";

fn tree() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// A folder beside the build and not in the system's temporary one: a package takes seventeen megabytes.
fn scratch(name: &str) -> PathBuf {
    let test = std::env::var(CHILD).unwrap_or_default();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ks-packaged-{name}-{test}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

/// The `resources` folder of a package, made once by the program that makes it for a release, and the two files it copies.
fn package() -> &'static Path {
    static MADE: OnceLock<PathBuf> = OnceLock::new();
    MADE.get_or_init(|| {
        let folder = scratch("package").join("resources");
        let made = Command::new(env!("CARGO_BIN_EXE_ks-pack")).arg(tree()).arg(&folder).output().expect("ks-pack runs");
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        std::fs::copy(tree().join("resources/protected_tokens.txt"), folder.join("protected_tokens.txt")).expect("a copy");
        folder
    })
}

/// Runs `body` in a process of this test alone, with the variable of the word lists as given.
fn apart(test: &str, model_path: Option<&Path>, body: impl FnOnce()) {
    if std::env::var_os(CHILD).is_some_and(|name| name == test) {
        return body();
    }
    let mut child = Command::new(std::env::current_exe().expect("this program"));
    child.args(["--exact", test, "--nocapture"]).env(CHILD, test).env_remove(MODEL_PATH);
    if let Some(path) = model_path {
        child.env(MODEL_PATH, path);
    }
    let output = child.output().expect("this program runs");
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
}

fn same_weights(left: &WeightTable, right: &WeightTable) {
    assert_eq!(left.len(), right.len());
    for (name, other) in left.names().zip(right.names()) {
        assert_eq!(name, other);
        let bits = |table: &WeightTable| table.get(&name).map(|row| row.map(f64::to_bits));
        assert_eq!(bits(left), bits(right), "{name}");
    }
}

fn same_counts(left: &CountTable, right: &CountTable) {
    assert_eq!(left.len(), right.len());
    left.for_each(|word, count| assert_eq!(right.count(word), count, "{word}"));
}

#[test]
fn a_package_answers_as_the_repository_does() {
    apart("a_package_answers_as_the_repository_does", None, || {
        let (resources, sources) = (tree().join("resources"), [tree().join("model/intent_v1/sources")]);
        let (read, mapped) = (Resources::new(&resources), Resources::new(package()));
        // No file of the repository is beside the tables but the ones a package copies.
        assert!(!package().join("identifiers.json").exists() && !package().join("models/ortho_v1.json").exists());

        let dictionaries = PACKAGED_LOCALES.map(|locale| {
            let words = read.supplement_words(locale).expect("the supplement");
            let built = LanguageModel::load(locale, words.iter(), &sources, LanguageModel::disabled_speller());
            let ready = mapped.engine_language_model(locale).expect("the dictionary of the package");
            assert!(ready.is_packaged() && !built.is_packaged());
            assert!(ready.source.ends_with(&format!("{locale}.kst")), "{}", ready.source);
            assert!(*ready.frequencies == *built.frequencies && ready.bigrams == built.bigrams);
            assert_eq!((ready.maximum, ready.maximum_bigram), (built.maximum, built.maximum_bigram));
            assert_eq!((ready.ngram_mean.to_bits(), ready.ngram_deviation.to_bits()), (built.ngram_mean.to_bits(), built.ngram_deviation.to_bits()));
            for word in ["привет", "ghbdtn", "docker", "её", "ем", "gjgfkcz", "you", ""] {
                assert_eq!(ready.score(word), built.score(word), "{word}");
                assert_eq!(ready.is_uncounted(word), built.is_uncounted(word), "{word}");
            }
            // The words before the supplement, which an old prefix model asks for.
            let plain = LanguageModel::load(locale, std::iter::empty::<&str>(), &sources, LanguageModel::disabled_speller());
            for start in ["при", "th", "ва"] {
                assert_eq!(mapped.prefix_index(&ready, PrefixLexicon::Plain).completions(start), ks_lang::early_switch::PrefixIndex::from_lexicon(plain.frequencies.clone(), "").completions(start), "{start}");
            }
            for (list, form) in [(packaged_lexicon(package(), locale), "tomorrow"), (packaged_lexicon(package(), locale), "завтра")] {
                let (list, file) = (list.expect("the list of the package"), packaged_lexicon(&resources, locale).expect("the list"));
                assert_eq!((list.size(), &list.version, list.weight(form), list.occurs(form)), (file.size(), &file.version, file.weight(form), file.occurs(form)));
            }
            built
        });

        let (context, ready) = (ContextModel::load(&resources.join("models")).expect("the model"), ContextModel::load(&package().join("models")).expect("the model of the package"));
        same_weights(&context.weights, &ready.weights);
        assert_eq!((&context.version, context.conversion_threshold.to_bits(), context.feature_version), (&ready.version, ready.conversion_threshold.to_bits(), ready.feature_version));
        for alphabet in TERM_ALPHABETS {
            same_counts(context.tables.term(alphabet), ready.tables.term(alphabet));
        }
        for alphabet in ALNUM_ALPHABETS {
            same_counts(context.tables.alnum().expect("a table").alphabet(alphabet), ready.tables.alnum().expect("a table").alphabet(alphabet));
        }
        for alphabet in SHORT_ALPHABETS {
            same_counts(context.tables.short().expect("a table").alphabet(alphabet), ready.tables.short().expect("a table").alphabet(alphabet));
        }
        same_counts(context.tables.russian_endings(), ready.tables.russian_endings());
        same_counts(context.tables.russian_starts(), ready.tables.russian_starts());
        assert_eq!(YoTable::load(package()).expect("the words with ё of the package"), YoTable::load(&resources).expect("the words with ё"));
        let (capitals, own) = (context.tables.capitals().expect("a table"), ready.tables.capitals().expect("a table"));
        assert_eq!(capitals.currencies(), own.currencies());
        for token in ["USB", "ООО", "KZT", "ФИО", "Ъ"] {
            assert_eq!((capitals.web(token), capitals.technical(token), capitals.currency(token), capitals.lexicon(token)), (own.web(token), own.technical(token), own.currency(token), own.lexicon(token)));
        }
        assert!(ready.tables.written_capitals().expect("a table").contains("ВКонтакте"));

        let (prefix, own) = (VersionedPrefixModel::default_model(&resources.join("models")).expect("the model"), VersionedPrefixModel::default_model(&package().join("models")).expect("the model of the package"));
        same_weights(&prefix.model.weights, &own.model.weights);
        assert_eq!((prefix.version(), prefix.thresholds, prefix.length_thresholds, prefix.minimum_characters()), (own.version(), own.thresholds, own.length_thresholds, own.minimum_characters()));

        let (identifiers, own) = (read.identifier_lexicon().0.expect("the lexicon"), mapped.identifier_lexicon().0.expect("the lexicon of the package"));
        assert_eq!((&identifiers.identifiers, &identifiers.version), (&own.identifiers, &own.version));
        let known = |word: &str, group: i64| dictionaries[usize::from(group == 1)].frequencies.contains(word);
        let terms = PrefixTerms::build(identifiers.identifiers.iter(), read.protected_tokens().iter(), context.tables.term("latin"), context.tables.term("cyrillic"), known);
        assert_eq!(PrefixTerms::packaged(&package().join("models")).expect("the lists open"), Some(terms));

        let load = |resources: &std::sync::Arc<Resources>| OrthoModel::load(&artifact_path(resources.resource_dir()), None, None, None).expect("the orthotactic model");
        let (ortho, own) = (load(&read), load(&mapped));
        assert_eq!(ortho.version, own.version);
        for (keys, source_script) in [("ghbdtn", "en"), ("htop", "en"), ("hello", "ru"), ("d-r", "ru")] {
            let evidence = OrthoEvidence { keys, shape: "lower", source_script };
            assert_eq!(ortho.score(&evidence, None), own.score(&evidence, None), "{keys}");
        }

        let ((intent, status), (own, own_status)) = (read.intent_model(), mapped.intent_model());
        let (intent, own) = (intent.expect("the model"), own.expect("the model of the package"));
        assert_eq!((status.version, status.checksum), (own_status.version, own_status.checksum));
        assert!(own_status.path.is_some_and(|path| path.ends_with("models/layout_intent_v1.kst")));
        let score = dictionaries[0].score("ghbdtn");
        let question = IntentModelInput { original: "ghbdtn", alternative: "привет", source_group: 0, target_group: 1, trigger: CorrectionTrigger::Space, source_score: &score, target_score: &score, context_delta: 0.0, context_group: None };
        assert_eq!(intent.predict(&question).expect("an answer"), own.predict(&question).expect("an answer"));
        assert!((0..usize::try_from(intent.dimension).unwrap()).all(|bucket| intent.weight(bucket) == own.weight(bucket)));
        // The diagnostics of the training stay in the repository.
        assert_eq!(own.metadata().to_string(), "{}");
    });
}

#[test]
fn a_named_folder_of_word_lists_goes_before_the_dictionary_of_the_package() {
    let lists = tree().join("model/intent_v1/sources");
    apart("a_named_folder_of_word_lists_goes_before_the_dictionary_of_the_package", Some(&lists), || {
        let named = Resources::new(package()).engine_language_model("en_US").expect("the dictionary");
        assert!(!named.is_packaged() && named.source.ends_with("en_US.lm") && named.score("hello").known, "{}", named.source);
    });
}

#[test]
fn a_damaged_table_is_an_error_and_not_a_reason_to_read_something_else() {
    let folder = scratch("damaged");
    std::fs::create_dir_all(folder.join("models")).expect("a folder");
    for file in ["models/context-term-frequency.json", "models/context_policy_v1.json", "models/ortho_v1.json", "typo-frequency-ru_RU.bin", "identifiers.json"] {
        std::fs::copy(tree().join("resources").join(file), folder.join(file)).expect("a copy");
        std::fs::write(folder.join(file).with_extension("kst"), b"KSTABLE1 and no table").expect("a file");
    }
    for name in ["models/en_US.kst", "models/layout_intent_v1.kst", "models/prefix-terms.kst"] {
        std::fs::write(folder.join(name), b"short").expect("a file");
    }
    let models = folder.join("models");
    let named = |message: String, file: &str| assert!(message.contains(file) && message.contains("cut short"), "{message}");
    named(TermTables::load(&models).err().expect("refused").message, "context-term-frequency.kst");
    named(ContextModel::try_load(&models).1, "context_policy_v1.kst");
    named(OrthoModel::load(&artifact_path(&folder), None, None, None).err().expect("refused").message, "ortho_v1.kst");
    named(PrefixTerms::packaged(&models).expect_err("refused").message, "prefix-terms.kst");
    assert!(packaged_lexicon(&folder, "ru_RU").is_none());
    let resources = Resources::new(&folder);
    assert!(resources.identifier_lexicon().0.is_none());
    named(resources.intent_model().1.error.expect("a reason"), "layout_intent_v1.kst");
    apart("a_damaged_table_is_an_error_and_not_a_reason_to_read_something_else", None, || {
        let folder = scratch("damaged-dictionary");
        std::fs::create_dir_all(folder.join("models")).expect("a folder");
        std::fs::write(folder.join("models/en_US.kst"), b"short").expect("a file");
        assert!(Resources::new(&folder).engine_language_model("en_US").is_err());
    });
}

#[test]
fn what_no_program_could_load_is_not_packaged() {
    let folder = scratch("refused");
    let models = folder.join("models");
    std::fs::create_dir_all(&models).expect("a folder");
    let spec = || WeightSpec { max_entries: 5, max_name_characters: 5, name_required: true, max_magnitude: Some(1.0), entry_error: "entry", weight_error: "weight", table_error: "table" };
    let refused = |text: &str| {
        std::fs::write(models.join("artifact.json"), text).expect("a file");
        write_artifact_table(&models, "artifact.json", &folder, 1000, &spec()).expect_err("refused").message
    };
    assert_eq!(refused(r#"{"weights": {"a": [2, 0, 0, 0]}}"#), "weight");
    assert_eq!(refused(r#"{"weights": {"toolong": [0, 0, 0, 0]}}"#), "entry");
    assert_eq!(refused("[]"), "the artifact is no object");
    assert!(refused(&" ".repeat(2000)).contains("too large"));
    std::fs::write(models.join("artifact.json"), r#"{"weights": {"a": [1, 0, 0, 0.5]}}"#).expect("a file");
    write_artifact_table(&models, "artifact.json", &folder, 1000, &spec()).expect("a table");
    // A tree without its word lists, and one that is no tree.
    let error = write_tables(&tree().join("resources"), &folder, &folder.join("package")).expect_err("refused");
    assert_eq!(error.message, "no en_US.lm to package");
    let pack = |arguments: &[&Path]| Command::new(env!("CARGO_BIN_EXE_ks-pack")).args(arguments).output().expect("ks-pack runs");
    assert_eq!(pack(&[]).status.code(), Some(2));
    let nowhere = pack(&[&folder.join("nowhere"), &folder.join("package")]);
    assert_eq!(nowhere.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&nowhere.stderr).starts_with("ks-pack: "));
    assert!(TypoLexicon::load(&folder.join("nowhere"), "ru_RU").is_err());
}
