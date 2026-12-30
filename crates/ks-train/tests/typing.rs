//! The bench that types messages through the engine: the jobs of a recipe, each typing mode, the questions captured from a run and the chat test.
#![expect(clippy::disallowed_types, clippy::disallowed_macros, clippy::disallowed_methods, reason = "temporary: these tests still build and read their JSON as untyped trees; step 7 of the strict-json plan types them and removes this")]
mod support;

use flate2::Compression;
use flate2::write::GzEncoder;
use ks_train::mixed::{DevchatRequest, capture, devchat, evaluate, jobs_for};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use support::{chat_messages, digest, recipe, scratch, small_tree, trainer, tree};

/// Messages of the kinds a person types: Russian with terms, signs, digits, a word of capitals, a line with a mention.
const MIXED: [&str; 25] = [
    "привет как дела сегодня",
    "запусти git status и покажи вывод",
    "открой файл config.yaml и поправь порт",
    "Я думаю что это bug в docker-compose",
    "в python3 есть метод sorted, он быстрее",
    "мой адрес test@example.com, напиши",
    "сделай commit и push в main!",
    "почему API возвращает 500?",
    "если (x > 5) то выходим",
    "ссылка https://example.com/page тут",
    "npm install затем npm run build",
    "это \"тест\" и ещё 'цитата' здесь",
    "версия 2.5.1 вышла, обнови pip",
    "кто-то сломал CI, посмотри логи",
    "ФАЙЛ README лежит в docs/",
    "вот 42 строки кода на Rust",
    "ну и ладно, я ушёл",
    "дай мне minute, сейчас vernus",
    "она сказала: hello, world",
    "tot файл ещё не готов",
    "а что если set -e убрать",
    "в логе ERROR, потом WARN",
    "пятый шаг: make test",
    "итог: 3 из 5 прошли",
    "3. TLV в самом SNMP",
];
const RUSSIAN: [&str; 7] = ["просто обычный текст", "мы пошли домой вечером", "хорошая погода сегодня", "книга лежит на столе", "надо купить хлеба", "он читает новую книгу", "ответ пришёл из МВД вчера"];

fn gz(lines: &[String]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    for line in lines {
        encoder.write_all(line.as_bytes()).expect("in memory");
        encoder.write_all(b"\n").expect("in memory");
    }
    encoder.finish().expect("in memory")
}

/// The lines of a file of messages: the texts given, of one kind and one mix, numbered from `first`.
fn message_lines(kind: &str, mix: &str, first: usize, texts: &[&str]) -> Vec<String> {
    #[derive(serde::Serialize)]
    struct Line<'a> {
        kind: &'a str,
        text: &'a str,
        mix: &'a str,
        qid: usize,
    }
    texts.iter().enumerate().map(|(index, text)| ks_text::json::dumps(&Line { kind, text, mix, qid: first + index }, &ks_text::JsonOptions::default())).collect()
}

struct Bench {
    folder: PathBuf,
    messages: PathBuf,
    code: PathBuf,
    resources: PathBuf,
    model: PathBuf,
}

static BENCH: LazyLock<Bench> = LazyLock::new(|| {
    let folder = scratch("typing");
    let mut lines = message_lines("comment", "mixed", 0, &MIXED);
    lines.extend(message_lines("comment", "russian", 100, &RUSSIAN));
    lines.extend(message_lines("other", "mixed", 999, &["не тот вид"]));
    let messages = folder.join("messages.jsonl.gz");
    std::fs::write(&messages, gz(&lines)).expect("a file");
    let above = message_lines("note", "russian", 500, &["строка сверху про проект", "ещё одна строка выше"]);
    std::fs::write(folder.join("above.jsonl.gz"), gz(&above)).expect("a file");
    let code = folder.join("code.txt.gz");
    std::fs::write(&code, gz(&["let x = 1;".to_owned(), "fn main() {}".to_owned()])).expect("a file");
    let root = tree();
    // The pair of 0.73.0, kept as the frozen base of the pairs fitted onto it: what the bench types does not change with the
    // pair the program ships.
    Bench { folder, messages, code, resources: root.join("resources"), model: root.join("model/context_v3/frozen-base-48a863e75bb6.json") }
});

fn base_recipe() -> Value {
    json!({"seed": "typing-test", "kinds": ["comment"], "count": 25, "russian_share": 0.28})
}

fn typed(recipe: &Value, name: &str) -> Value {
    let bench = &*BENCH;
    let output = bench.folder.join(format!("{name}.json"));
    let summary = evaluate(&bench.resources, &bench.messages, recipe, Some(&bench.code), &bench.model, &output, 2).expect("typed");
    assert!(output.is_file());
    summary
}

#[test]
fn every_mode_types_every_message() {
    let summary = typed(&base_recipe(), "modes");
    for mode in ["correct", "forget_ru", "forget_en", "start_wrong"] {
        assert!(summary["summary"][mode]["n"].as_i64().expect("a count") > 0, "{mode}");
    }
    let mut more = base_recipe();
    more["modes"] = json!(["slip", "slip_letter", "slip_letter_back", "slip_capitals", "slip_latin", "unprotected", "us_signs"]);
    let summary = typed(&more, "more-modes");
    assert!(summary["summary"].as_object().expect("a table").len() >= 4);
    let mut edit = base_recipe();
    edit["edit"] = json!(true);
    let summary = typed(&edit, "edit");
    assert!(summary["summary"]["insert"]["n"].as_i64().expect("a count") > 0);
}

#[test]
fn a_recipe_puts_typos_and_lines_above_into_the_messages() {
    let mut recipe = base_recipe();
    recipe["typo_rate"] = json!(0.6);
    recipe["typo_kinds"] = json!(["missed", "swapped", "doubled", "neighbour", "extra", "split"]);
    recipe["typo_min_letters"] = json!(2);
    recipe["prefix_rate"] = json!(1.0);
    assert!(typed(&recipe, "typos")["summary"].is_object());
    // The line above comes from the code, from another pool or from the messages themselves.
    recipe["lines_above"] = json!({"messages": "above.jsonl.gz", "kinds": ["note"], "mix": "russian", "seed": "above", "count": 2});
    let jobs = jobs_for(&BENCH.messages, &recipe, Some(&BENCH.code)).expect("jobs");
    let prefixes: Vec<&str> = jobs.iter().map(|job| job.prefix.as_str()).collect();
    assert!(prefixes.iter().any(|line| line.contains("fn main") || line.contains("let x")), "{prefixes:?}");
    assert!(prefixes.iter().any(|line| line.contains("строка")), "{prefixes:?}");
    recipe.as_object_mut().expect("an object").remove("lines_above");
    let jobs = jobs_for(&BENCH.messages, &recipe, None).expect("jobs");
    assert!(jobs.iter().all(|job| job.prefix.ends_with('\n')));
    recipe["prefix_rate"] = json!(0.0);
    assert!(jobs_for(&BENCH.messages, &recipe, Some(&BENCH.code)).expect("jobs").iter().all(|job| job.prefix.is_empty()));
}

#[test]
fn a_recipe_that_cannot_be_is_refused() {
    let refused = |recipe: &Value, words: &str| {
        let said = jobs_for(&BENCH.messages, recipe, None).map(|_| ()).expect_err(words);
        assert!(said.contains(words), "{words}: {said}");
    };
    refused(&json!({}), "without a seed");
    let mut typos = base_recipe();
    typos["typo_kinds"] = json!(["unheard of"]);
    refused(&typos, "unknown typo kinds");
    let mut least = base_recipe();
    least["typo_min_letters"] = json!(0);
    refused(&least, "unknown typo kinds");
    let mut modes = base_recipe();
    modes["modes"] = json!(["unheard of"]);
    refused(&modes, "unknown typing modes");
    assert!(jobs_for(Path::new("/nonexistent/messages.gz"), &base_recipe(), None).is_err());
    let garbage = BENCH.folder.join("garbage.gz");
    std::fs::write(&garbage, gz(&["not json".to_owned()])).expect("a file");
    assert!(jobs_for(&garbage, &base_recipe(), None).is_err());
    let mut pool = base_recipe();
    pool["lines_above"] = json!({"messages": "gone.gz", "kinds": [], "mix": "", "seed": "", "count": 1});
    assert!(jobs_for(&BENCH.messages, &pool, None).is_err());
    let unreadable = base_recipe();
    let output = BENCH.folder.join("no-model.json");
    assert!(evaluate(&BENCH.resources, &BENCH.messages, &unreadable, None, Path::new("/nonexistent/model.json"), &output, 1).is_err());
}

/// One capture source per class of questions.
fn manifest(folder: &Path, schema: i64, classes: &[Option<&str>]) -> PathBuf {
    let sources: Vec<Value> = classes
        .iter()
        .enumerate()
        .map(|(index, question)| {
            let mut recipe = base_recipe();
            recipe["messages"] = "messages.jsonl.gz".into();
            recipe["count"] = 8.into();
            if let Some(name) = question {
                recipe["questions"] = (*name).into();
            }
            if index % 2 == 1 {
                recipe["labels"] = json!(["convert", "keep"]);
            }
            json!({"file": format!("source{index}.jsonl.xz"), "recipe": recipe})
        })
        .collect();
    let path = folder.join("manifest.json");
    std::fs::write(&path, serde_json::to_vec(&json!({"schema_version": schema, "sources": sources})).expect("json")).expect("a manifest");
    path
}

#[test]
fn a_capture_of_the_third_schema_marks_the_questions_asked_again() {
    let bench = &*BENCH;
    let folder = scratch("capture-revisit");
    let columns = ks_train::captured::captured_columns(3).expect("the third schema");
    let path = folder.join("manifest.json");
    // The recipe of every other capture here, typed the plain way and by a person who forgets both changes, after words the program leaves
    // the English layout on after.
    write_messages("again.jsonl.gz", &["ставлю duplex сегодня вечером", "метод dragon работает быстро", "сервер стоит дома", "сегодня идёт дождь", "завтра будет теплее", "окно открыто настежь"]);
    let written = json!({"schema_version": 3, "columns": columns, "sources": [{"file": "again.jsonl.xz", "weight": 1.0, "recipe": {
        "seed": "typing-test", "kinds": ["comment"], "count": 25, "russian_share": 0.28, "messages": "again.jsonl.gz", "modes": ["correct", "believe_ru"],
        "enter_share": 0.5}}]});
    std::fs::write(&path, written.to_string()).expect("a manifest");
    capture(&bench.resources, &path, &bench.folder, &bench.model, None, false, 2).expect("captured");
    let source = &ks_train::captured::captured_sources(&path).expect("the sources")[0];
    let rows = ks_train::captured::captured_rows(source).expect("the rows");
    // The person who forgets the change back types the Russian word after a converted one in English letters.
    assert!(rows.iter().any(|(item, _)| item.revisit) && rows.iter().any(|(item, _)| !item.revisit), "{} rows", rows.len());
    // Half the messages are sent with Return after their last word, which the engine is asked about at it.
    assert!(rows.iter().any(|(item, _)| matches!(item.trigger.as_str(), "enter")) && rows.iter().any(|(item, _)| matches!(item.trigger.as_str(), "space")), "{} rows", rows.len());
}

/// How a capture of the bench's messages treats them: the shares of messages typed as their first token alone, of messages
/// typed in small letters, of messages whose first questions of the letters-and-digits class wait, of messages typed with a
/// pause after each token of letters and digits, of messages with a unit typed again with another number, of messages with a
/// Latin name before a sign typed again with the signs of the Russian layout, and the one class of questions kept.
#[derive(Default, serde::Serialize)]
struct Treatment<'a> {
    alone_share: f64,
    small_share: f64,
    hold_share: f64,
    pause_share: f64,
    number_share: f64,
    russian_signs_share: f64,
    enter_share: f64,
    stop_share: f64,
    english_signs_share: f64,
    questions: Option<&'a str>,
}

/// The recipe of a capture of the bench's messages by the typing modes given.
#[derive(serde::Serialize)]
struct Shares<'a> {
    seed: &'a str,
    kinds: [&'a str; 1],
    count: i64,
    russian_share: f64,
    messages: &'a str,
    modes: &'a [&'a str],
    #[serde(flatten)]
    treatment: Treatment<'a>,
}

#[derive(serde::Serialize)]
struct SharesSource<'a> {
    file: &'a str,
    weight: f64,
    recipe: Shares<'a>,
}

#[derive(serde::Serialize)]
struct SharesManifest<'a> {
    schema_version: i64,
    columns: Vec<String>,
    sources: [SharesSource<'a>; 1],
}

/// The rows of one capture in `folder` of the bench's messages of the file `messages`, typed by `modes`.
fn captured_with(folder: &str, messages: &str, modes: &[&str], treatment: Treatment<'_>) -> Vec<(ks_context::context_model::ContextEvidence, usize)> {
    let bench = &*BENCH;
    let path = scratch(folder).join("manifest.json");
    let columns = ks_train::captured::captured_columns(3).expect("the third schema");
    let recipe = Shares { seed: "typing-test", kinds: ["comment"], count: 25, russian_share: 0.28, messages, modes, treatment };
    let written = SharesManifest { schema_version: 3, columns, sources: [SharesSource { file: "shares.jsonl.xz", weight: 1.0, recipe }] };
    std::fs::write(&path, ks_text::json::dumps(&written, &ks_text::JsonOptions::default())).expect("a manifest");
    capture(&bench.resources, &path, &bench.folder, &bench.model, None, false, 2).expect("captured");
    let source = &ks_train::captured::captured_sources(&path).expect("the sources")[0];
    ks_train::captured::captured_rows(source).expect("the rows")
}

#[test]
fn a_message_of_one_token_is_asked_about_at_its_return_with_nothing_before() {
    // Every message typed as its first token of letters and digits alone (`python3` of the bench), right and by a person
    // who starts in the other layout; a person who forgets a change has none to forget in a message of one token.
    let rows = captured_with("capture-alone", "messages.jsonl.gz", &["correct", "start_wrong"], Treatment { alone_share: 1.0, ..Treatment::default() });
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|(item, _)| matches!(item.trigger.as_str(), "enter") && item.field.before.is_empty()), "{:?}", rows.iter().map(|(item, _)| (&item.original, &item.trigger, &item.field.before)).collect::<Vec<_>>());
}

/// Writes the texts given as the bench's file of messages `name`.
fn write_messages(name: &str, texts: &[&str]) {
    std::fs::write(BENCH.folder.join(name), gz(&message_lines("comment", "mixed", 700, texts))).expect("a file");
}

#[test]
fn a_message_is_typed_in_small_letters_for_the_share_asked() {
    // Text writes `A4` and `X64`; a chat types them as often small, in a reply of that token alone and in a sentence.
    write_messages("small.jsonl.gz", &["нужен A4 для печати", "скачай X64 сегодня"]);
    let typed = |folder: &str, mode: &str, alone_share: f64, small_share: f64| -> Vec<String> {
        let rows = captured_with(folder, "small.jsonl.gz", &[mode], Treatment { alone_share, small_share, questions: Some("alnum"), ..Treatment::default() });
        rows.into_iter().map(|(item, _)| item.original).collect()
    };
    for (mode, alone_share) in [("start_wrong", 1.0), ("forget_en", 0.0)] {
        let (written, small) = (typed("capture-written", mode, alone_share, 0.0), typed("capture-small", mode, alone_share, 1.0));
        assert!(!written.is_empty() && written.iter().all(|word| word.chars().any(char::is_uppercase)), "{mode} {written:?}");
        assert!(!small.is_empty() && small.iter().all(|word| !word.chars().any(char::is_uppercase)), "{mode} {small:?}");
    }
}

#[test]
fn a_message_with_a_russian_unit_is_typed_again_with_the_number_of_another_for_the_share_asked() {
    // A Russian unit takes any number, so each message holding one comes a second time with a number of the others; a name
    // in capitals (`1С`, in a message typed small as well), a token with the digits last (`М4`, `мп3`), a year, thousands
    // written apart, a number alone, a Latin name and the signs around a unit stay as written.
    let written = ["скинь (20р) мне", "диск 500гб, не больше", "нёс 3кг и 15кг  домой", "зашёл в 1С", "трасса М4 и мп3", "дом 70 и 4K рядом", "отчёт 2015г на 20 000р"];
    write_messages("numbers.jsonl.gz", &written);
    let texts = |messages: &str, number_share: f64| -> BTreeSet<String> {
        let treatment = Treatment { number_share, small_share: number_share, ..Treatment::default() };
        let recipe = Shares { seed: "typing-test", kinds: ["comment"], count: 25, russian_share: 0.28, messages, modes: &["correct"], treatment };
        let jobs = jobs_for(&BENCH.folder.join(messages), &serde_json::to_value(&recipe).expect("a recipe"), None).expect("jobs");
        jobs.into_iter().map(|job| job.text).collect()
    };
    let plain = texts("numbers.jsonl.gz", 0.0);
    assert_eq!(plain, written.iter().map(|text| (*text).to_owned()).collect());
    let small: BTreeSet<String> = written.iter().map(|text| text.to_lowercase()).collect();
    let drawn = texts("numbers.jsonl.gz", 1.0);
    assert!(drawn.is_superset(&small), "{drawn:?}");
    let added: Vec<&String> = drawn.difference(&small).collect();
    let numberless = |text: &str| text.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    let units: Vec<String> = written[..3].iter().map(|text| numberless(text)).collect();
    assert!(!added.is_empty() && added.iter().all(|text| units.contains(&numberless(text))), "{added:?}");
    let numbers = |text: &str| text.split(|c: char| !c.is_ascii_digit()).filter(|run| !run.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    assert!(added.iter().flat_map(|text| numbers(text)).all(|number| ["20", "500", "3", "15"].contains(&number.as_str())), "{added:?}");
    // Messages without a unit have no numbers to draw from.
    write_messages("numberless.jsonl.gz", &written[3..]);
    assert_eq!(texts("numberless.jsonl.gz", 1.0), written[3..].iter().map(|text| text.to_lowercase()).collect());
}

#[test]
fn a_capture_of_general_text_leaves_out_one_small_letter_before_digits_and_one_meant_as_latin_after_them() {
    // General text writes metres as `м2` and `м3`, which teach nothing about `м4` typed for `v4`; a road, a unit and a name
    // of more letters are kept, a token of several runs (`1с8`) is not. Typed in the Russian layout, `3d` is the unit `3в`,
    // which such text writes apart: the name in capitals and the one of more letters are kept, the small one is not.
    write_messages("general.jsonl.gz", &["трасса М4 сегодня свободна", "купил 4к телевизор", "кубов м3 привезли", "версия 1с8 давно стоит", "скачал мп3 вечером"]);
    write_messages("general-latin.jsonl.gz", &["фильм 3D вечером", "модель 3d готова", "диск 500gb отдам"]);
    let words = |folder: &str, messages: &str, mode: &str, questions: &str| -> BTreeSet<String> {
        let rows = captured_with(folder, messages, &[mode], Treatment { questions: Some(questions), ..Treatment::default() });
        rows.into_iter().map(|(item, _)| item.original).collect()
    };
    let (every, general) = (words("capture-alnum", "general.jsonl.gz", "correct", "alnum"), words("capture-general", "general.jsonl.gz", "correct", "alnum-general"));
    assert!(["М4", "4к", "м3"].iter().all(|word| every.contains(*word)) && !every.contains("мп3"), "{every:?}");
    assert_eq!(general.into_iter().collect::<Vec<_>>(), ["4к", "М4"]);
    let (every, general) = (words("capture-alnum-latin", "general-latin.jsonl.gz", "forget_en", "alnum"), words("capture-general-latin", "general-latin.jsonl.gz", "forget_en", "alnum-general"));
    assert!(["3В", "3в"].iter().all(|word| every.contains(*word)) && !every.contains("500пи"), "{every:?}");
    assert_eq!(general.into_iter().collect::<Vec<_>>(), ["3В"]);
    // A token of two letters or more is a question of the other head, taken by its own classes.
    let (every, general) = (words("capture-numbered", "general.jsonl.gz", "correct", "numbered"), words("capture-numbered-general", "general.jsonl.gz", "correct", "numbered-general"));
    assert_eq!((every.into_iter().collect::<Vec<_>>(), general.into_iter().collect::<Vec<_>>()), (vec!["мп3".to_owned()], vec!["мп3".to_owned()]));
    let general = words("capture-numbered-latin", "general-latin.jsonl.gz", "forget_en", "numbered-general");
    assert_eq!(general.into_iter().collect::<Vec<_>>(), ["500пи"]);
}

#[test]
fn a_person_who_stops_after_a_token_is_asked_about_it_on_the_pause() {
    // Tokens of letters and digits typed right, in a message and alone: with the pause the engine asks before the space or
    // Return, with nothing after the token, and only about such tokens; without it, at the space or Return alone.
    write_messages("pauses.jsonl.gz", &["трасса М4 сегодня свободна", "купил 4к телевизор"]);
    let asked = |folder: &str, alone_share: f64, pause_share: f64| -> BTreeSet<(String, String)> {
        let rows = captured_with(folder, "pauses.jsonl.gz", &["correct"], Treatment { alone_share, pause_share, ..Treatment::default() });
        rows.into_iter().map(|(item, _)| (item.trigger, item.original)).collect()
    };
    for (alone_share, folder, plain) in [(0.0, "capture-pause", "capture-no-pause"), (1.0, "capture-pause-alone", "capture-no-pause-alone")] {
        let (paused, typed) = (asked(folder, alone_share, 1.0), asked(plain, alone_share, 0.0));
        let stopped = |asked: &BTreeSet<(String, String)>| -> Vec<String> { asked.iter().filter(|(trigger, _)| matches!(trigger.as_str(), "pause")).map(|(_, word)| word.clone()).collect() };
        assert_eq!(stopped(&paused), ["4к", "М4"], "{paused:?}");
        assert!(!typed.is_empty() && stopped(&typed).is_empty(), "{typed:?}");
    }
}

#[test]
fn a_message_with_a_name_before_a_sign_is_typed_again_with_the_sign_of_the_russian_layout_for_the_share_asked() {
    // The change to English forgotten before a name that a sign follows: the person who thinks of the English layout presses
    // its keys (`шзм6б` for `ipv6,`, and the question mark is the comma of the Russian one), and the one who writes a Russian
    // sentence presses the sign of the Russian layout. A name with no such sign after it is typed once.
    write_messages("signs.jsonl.gz", &["включи ipv6, потом проверь", "скачай mp3. Потом послушай", "кодировка utf8? Или другая", "поставь win11 (домашнюю), потом"]);
    let asked = |folder: &str, mode: &str, russian_signs_share: f64| -> Vec<(String, String, usize)> {
        let rows = captured_with(folder, "signs.jsonl.gz", &[mode], Treatment { russian_signs_share, questions: Some("numbered"), ..Treatment::default() });
        let first = rows.into_iter().filter(|(item, _)| item.after_origin == ks_context::context_model::AfterOrigin::None).map(|(item, _)| (item.original, item.boundary_text));
        let mut counted = std::collections::BTreeMap::new();
        for row in first {
            *counted.entry(row).or_insert(0_usize) += 1;
        }
        counted.into_iter().map(|((word, sign), times)| (word, sign, times)).collect()
    };
    let told = |rows: &[(&str, &str)]| rows.iter().map(|(word, sign)| ((*word).to_owned(), (*sign).to_owned(), 1)).collect::<Vec<_>>();
    assert_eq!(asked("capture-english-signs", "forget_en", 0.0), told(&[("геа8", ","), ("цшт11", " "), ("шзм6б", " "), ("ьз3ю", " ")]));
    assert_eq!(asked("capture-russian-signs", "forget_en", 1.0), told(&[("геа8", ","), ("геа8", "?"), ("цшт11", " "), ("шзм6", ","), ("шзм6б", " "), ("ьз3", "."), ("ьз3ю", " ")]));
    // A name typed in the English layout ends in the signs of that layout: the engine is asked nothing about it.
    assert_eq!(asked("capture-signs-typed-right", "correct", 1.0), told(&[]));
}

#[test]
fn a_held_first_question_is_asked_again_beside_the_next_word() {
    // Short tokens of letters and digits typed in the Russian layout by a person who forgets to change it, each before a
    // Russian word: held, the engine waits at the token's space and asks about it again once the next word is typed,
    // whatever the bench's model answers at the space.
    use ks_context::context_model::AfterOrigin;
    let tokens = ["mp3", "ipv6", "utf8", "p67"];
    write_messages("held.jsonl.gz", &["скачай mp3 сегодня вечером", "включи ipv6 на роутере", "кодировка utf8 везде нужна", "плата p67 ещё живая"]);
    let asked = |rows: &[(ks_context::context_model::ContextEvidence, usize)], again: bool| {
        rows.iter().filter(|(item, _)| tokens.contains(&item.alternative.as_str()) && (item.after_origin != AfterOrigin::None) == again).count()
    };
    let held = captured_with("capture-held", "held.jsonl.gz", &["forget_en"], Treatment { hold_share: 1.0, ..Treatment::default() });
    let plain = captured_with("capture-plain", "held.jsonl.gz", &["forget_en"], Treatment::default());
    let shown = held.iter().map(|(item, _)| (&item.original, &item.alternative, item.after_origin.as_str())).collect::<Vec<_>>();
    assert!(asked(&held, false) > 0, "{shown:?}");
    assert_eq!(asked(&held, true), asked(&held, false), "{shown:?}");
    assert!(asked(&held, true) > asked(&plain, true), "held {} plain {}", asked(&held, true), asked(&plain, true));
}

#[test]
fn a_capture_of_the_letters_holds_them_stops_after_them_and_labels_them_by_their_own_keys() {
    // Words of one letter after a Latin word, of a person who forgets to change the layout (`d` for `в`) and of one who types
    // right (`y`): the questions kept are the letters' alone, asked at the space, on the pause after the letter for those who
    // stop there and, held, again beside the next word. `d` stands in the keys of the next word too (`docker`), and the label
    // is the letter's own.
    use ks_context::context_model::{ACTIONS, AfterOrigin};
    write_messages("letters.jsonl.gz", &["запусти docker в docker сегодня", "точки x, y и z рядом", "запусти docker в виде службы"]);
    let asked = |folder: &str, mode: &str, pause_share: f64| -> BTreeSet<(String, String, bool, &'static str)> {
        let treatment = Treatment { hold_share: 1.0, pause_share, questions: Some("letter"), ..Treatment::default() };
        let rows = captured_with(folder, "letters.jsonl.gz", &[mode], treatment);
        assert!(rows.iter().all(|(item, _)| item.original.chars().count() == 1), "{folder}");
        rows.into_iter().map(|(item, label)| (item.original, item.trigger, item.after_origin == AfterOrigin::None, ACTIONS[label].as_str())).collect()
    };
    let has = |rows: &BTreeSet<(String, String, bool, &'static str)>, word: &str, trigger: &str, first: bool, label: &'static str| {
        assert!(rows.contains(&(word.to_owned(), trigger.to_owned(), first, label)), "{word} {trigger} {first} {label}: {rows:?}");
    };
    has(&asked("capture-letters-forgotten", "forget_ru", 0.0), "d", "space", true, "convert");
    // The next word may begin with the letter (`в виде`): what was typed for it says nothing of the letter.
    has(&asked("capture-letters-slipped", "slip", 0.0), "в", "space", false, "keep");
    has(&asked("capture-letters-forgotten-pause", "forget_ru", 1.0), "d", "pause", true, "convert");
    let (typed, paused) = (asked("capture-letters", "correct", 0.0), asked("capture-letters-pause", "correct", 1.0));
    for (trigger, first) in [("space", true), ("space", false)] {
        has(&typed, "y", trigger, first, "keep");
    }
    has(&paused, "y", "pause", true, "keep");
    assert!(typed.iter().all(|row| !matches!(row.1.as_str(), "pause")), "{typed:?}");
    assert!(typed.iter().chain(&paused).all(|row| matches!(row.3, "keep")), "{typed:?} {paused:?}");
    // A letter typed with a sign after it is found by the letter alone. Who forgets to change the layout for `visual` has it
    // changed by the program, which leaves it so after this word, and types the letters after it right.
    write_messages("signed-letters.jsonl.gz", &["метод visual a, b тут"]);
    let signed = |folder: &str, mode: &str| -> BTreeSet<(String, &'static str)> {
        let rows = captured_with(folder, "signed-letters.jsonl.gz", &[mode], Treatment { questions: Some("letter"), ..Treatment::default() });
        rows.into_iter().map(|(item, label)| (item.original, ACTIONS[label].as_str())).collect()
    };
    for (folder, mode) in [("capture-signed-letters", "correct"), ("capture-signed-letters-forgotten", "forget_en")] {
        assert_eq!(signed(folder, mode), BTreeSet::from([("a".to_owned(), "keep"), ("b".to_owned(), "keep")]), "{mode}");
    }
}

#[test]
fn a_capture_of_joined_numbers_of_capitals_or_of_clipped_words_holds_them_and_stops_after_them() {
    // `С-300` and `ФСБ` as meant, asked at the space, on the pause after the token for those who stop there and, held,
    // again beside the next word; a word of no such shape in the same message is no question of theirs.
    use ks_context::context_model::AfterOrigin;
    // A clipped word no word starts with: on a pause `шт` is the start of `штука` still being typed, and nothing is asked.
    write_messages("joined.jsonl.gz", &["поставки С-300 идут сегодня", "работа в ФСБ идёт сегодня", "живу в пгт сейчас", "дом 12 на углу"]);
    for (questions, token) in [("serial", "С-300"), ("upperru", "ФСБ"), ("clipped", "пгт")] {
        let asked = |pause_share: f64| -> BTreeSet<(String, bool)> {
            let treatment = Treatment { hold_share: 1.0, pause_share, questions: Some(questions), ..Treatment::default() };
            let rows = captured_with(&format!("capture-{questions}-{pause_share}"), "joined.jsonl.gz", &["correct"], treatment);
            assert!(rows.iter().all(|(item, _)| item.original == token), "{:?}", rows.iter().map(|(item, _)| &item.original).collect::<Vec<_>>());
            rows.into_iter().map(|(item, _)| (item.trigger, item.after_origin == AfterOrigin::None)).collect()
        };
        let (typed, paused) = (asked(0.0), asked(1.0));
        assert!(typed.contains(&("space".to_owned(), true)) && typed.contains(&("space".to_owned(), false)), "{questions}: {typed:?}");
        assert!(typed.iter().all(|row| !matches!(row.0.as_str(), "pause")), "{questions}: {typed:?}");
        assert!(paused.contains(&("pause".to_owned(), true)), "{questions}: {paused:?}");
    }
}

#[test]
fn a_capture_of_letters_and_digits_holds_them_in_either_layout() {
    use ks_context::context_model::ACTIONS;
    // A name no change of layout was made for (`А5` for `F5`), one typed right after another English word (the first word after a
    // layout picked by hand is not asked about), and a Russian unit typed right. The first word of a field, a word without digits and
    // the rest of a decimal number are not asked about either.
    write_messages("digits.jsonl.gz", &["нужно нажать F5 сегодня", "нужно в docker F5 нажать", "дом у docker это 60см всего", "v2 стоит между 3,3в уже"]);
    let asked = |folder: &str, mode: &str, hold_share: f64| -> BTreeSet<(String, &'static str)> {
        let rows = captured_with(folder, "digits.jsonl.gz", &[mode], Treatment { questions: Some("digitkeys"), hold_share, ..Treatment::default() });
        rows.into_iter().map(|(item, label)| (item.original, ACTIONS[label].as_str())).collect()
    };
    let held = |rows: &BTreeSet<(String, &'static str)>, word: &str, label: &'static str| rows.contains(&(word.to_owned(), label));
    let forgotten = asked("capture-digits-forgotten", "forget_en", 0.0);
    assert!(held(&forgotten, "А5", "convert"), "{forgotten:?}");
    // Held back until the next word, the name is asked about once more beside it.
    let held_back = asked("capture-digits-held", "forget_en", 1.0);
    assert!(held(&held_back, "А5", "convert"), "{held_back:?}");
    let right = asked("capture-digits", "correct", 0.0);
    assert!(held(&right, "F5", "keep") && held(&right, "60см", "keep"), "{right:?}");
    let known = BTreeSet::from(["А5", "F5", "60см", "60cv"]);
    for rows in [&forgotten, &right] {
        assert!(rows.iter().all(|(word, _)| known.contains(word.as_str())), "{rows:?}");
    }
}

#[test]
fn a_capture_of_letters_alone_holds_them_in_either_layout() {
    use ks_context::context_model::ACTIONS;
    // A variable no change of layout was made for (`т` for `n`), and an abbreviation after an English word where a person goes on as if
    // the Russian layout were on: the program leaves the English one after `visual`, and `т.` comes out `n/`. The first word after a layout picked
    // by hand, a Russian word of one letter typed right, a letter with a digit and longer words are not asked about.
    write_messages("letters-alone.jsonl.gz", &["нужно найти n элементов", "ставим visual т. е. сервер", "и вот уже v2 тут", "дом и сад у реки"]);
    let asked = |folder: &str, mode: &str, hold_share: f64| -> BTreeSet<(String, &'static str)> {
        let rows = captured_with(folder, "letters-alone.jsonl.gz", &[mode], Treatment { questions: Some("lonekeys"), hold_share, ..Treatment::default() });
        rows.into_iter().map(|(item, label)| (item.original, ACTIONS[label].as_str())).collect()
    };
    let rows = [
        asked("capture-letters-forgotten", "forget_en", 0.0), asked("capture-letters", "correct", 0.0), asked("capture-letters-believed", "believe_ru", 0.0),
        // Held back until the next word, the letter is asked about once more beside it.
        asked("capture-letters-held", "forget_en", 1.0),
    ];
    for (rows, word, label) in [(&rows[0], "т", "convert"), (&rows[1], "е", "keep"), (&rows[2], "n/", "convert"), (&rows[3], "т", "convert")] {
        assert!(rows.contains(&(word.to_owned(), label)), "{word} {label}: {rows:?}");
    }
    for (word, _) in rows.iter().flatten() {
        assert!(word.chars().filter(|character| character.is_alphabetic()).count() == 1 && !word.contains('2') && !["и", "у"].contains(&word.as_str()), "{word}");
    }
}

#[test]
fn a_capture_of_short_words_of_both_languages_asks_of_the_russian_ones_too() {
    use ks_context::context_model::ACTIONS;
    // `vs` typed with the switch before it forgotten comes out `мы`, and `мы` typed as meant is asked about as well; `вы`, far commoner than
    // its keys, a word of four letters and one letter are not.
    write_messages("short-both.jsonl.gz", &["открой проект в vs сегодня", "когда мы придём домой", "когда вы были дома я спал"]);
    let asked = |folder: &str, mode: &str, share: f64| -> BTreeSet<(String, &'static str)> {
        let rows = captured_with(folder, "short-both.jsonl.gz", &[mode], Treatment { questions: Some("fewkeys"), hold_share: share, pause_share: share, ..Treatment::default() });
        rows.into_iter().map(|(item, label)| (item.original, ACTIONS[label].as_str())).collect()
    };
    let (forgotten, right) = (asked("capture-short-forgotten", "forget_en", 0.0), asked("capture-short", "correct", 0.0));
    // Held back until the next word, it is asked about once more beside it.
    let held = asked("capture-short-held", "forget_en", 1.0);
    for rows in [&forgotten, &held] {
        assert!(rows.contains(&("мы".to_owned(), "convert")), "{rows:?}");
    }
    assert_eq!(right, BTreeSet::from([("мы".to_owned(), "keep")]));
}

#[test]
fn a_capture_of_whole_messages_holds_words_sent_alone() {
    use ks_context::context_model::ACTIONS;
    // Of a message of more words, and of a word of more than four letters, nothing is asked; an English word is typed with the full stop of either layout, and one the
    // program has not switched by then is asked about with the letter that key types (`Еню` for `Ty.`).
    write_messages("whole.jsonl.gz", &["Ну!", "ok.", "Ty.", "ну да", "привет"]);
    let asked = |folder: &str, mode: &str, share: f64| -> BTreeSet<(String, &'static str)> {
        let treatment = Treatment { questions: Some("whole"), enter_share: 1.0, russian_signs_share: 1.0, hold_share: share, pause_share: share, ..Treatment::default() };
        captured_with(folder, "whole.jsonl.gz", &[mode], treatment).into_iter().map(|(item, label)| (item.original, ACTIONS[label].as_str())).collect()
    };
    let (other, right) = (asked("capture-whole-other", "start_wrong", 0.0), asked("capture-whole", "correct", 0.0));
    // A rest after the word and an answer that waits for the next one, which never comes, leave the question as it is.
    assert_eq!(asked("capture-whole-held", "start_wrong", 1.0), other);
    for typed in ["Ye", "щл", "Ен", "Еню"] {
        assert!(other.contains(&(typed.to_owned(), "convert")), "{typed}: {other:?}");
    }
    assert!(right.contains(&("Ну".to_owned(), "keep")) && right.contains(&("ok".to_owned(), "keep")), "{right:?}");
    assert!(other.iter().chain(&right).all(|(word, _)| word.chars().filter(|letter| letter.is_alphabetic()).count() < 4), "{other:?} {right:?}");
}

#[test]
fn a_capture_of_conversions_to_take_back_holds_those_the_model_makes() {
    use ks_context::context_model::ACTIONS;
    // `docker` typed with the switch before it forgotten comes out `вщслук`, which the model converts; of words typed as meant it converts one with a
    // slip in it (`чеез`), and what it leaves is not asked about.
    write_messages("back.jsonl.gz", &["запусти docker сегодня", "чеез час вернусь", "зачем нужно выбрать шаблон здесь"]);
    let asked = |folder: &str, mode: &str| -> BTreeSet<(String, &'static str)> {
        let rows = captured_with(folder, "back.jsonl.gz", &[mode], Treatment { questions: Some("takeback"), ..Treatment::default() });
        rows.into_iter().map(|(item, label)| (item.original, ACTIONS[label].as_str())).collect()
    };
    let (forgotten, right) = (asked("capture-back-forgotten", "forget_en"), asked("capture-back", "correct"));
    // With the signs of the Russian layout looked for, a Latin word before one is typed a second time, and asked about at that sign.
    write_messages("back-signs.jsonl.gz", &["сначала поставь docker, потом пробуй", "сначала поставь сервер, потом пробуй"]);
    let at = |folder: &str, share: f64| -> BTreeSet<(String, String)> {
        let treatment = Treatment { questions: Some("takeback"), russian_signs_share: share, ..Treatment::default() };
        captured_with(folder, "back-signs.jsonl.gz", &["believe_ru"], treatment).into_iter().map(|(item, _)| (item.original, item.trigger)).collect()
    };
    let at_the_sign = ("вщслук".to_owned(), "punctuation".to_owned());
    assert!(at("capture-back-signs", 1.0).contains(&at_the_sign) && !at("capture-back-no-signs", 0.0).contains(&at_the_sign));
    // A rest comes after a word the head may be asked about, one capital letter included, and after no other: not after `и` and `12`.
    write_messages("back-rests.jsonl.gz", &["запусти docker и 12 раз", "в здании B и рядом"]);
    let resting = Treatment { questions: Some("takeback"), pause_share: 1.0, ..Treatment::default() };
    let rests: BTreeSet<(String, String)> = captured_with("capture-back-rests", "back-rests.jsonl.gz", &["forget_en"], resting).into_iter().map(|(item, _)| (item.original, item.trigger)).collect();
    assert!(rests.contains(&("вщслук".to_owned(), "pause".to_owned())), "{rests:?}");
    assert!(forgotten.contains(&("вщслук".to_owned(), "convert")), "{forgotten:?}");
    assert!(right.contains(&("чеез".to_owned(), "keep")) && !right.contains(&("зачем".to_owned(), "keep")), "{right:?}");
    assert_eq!(right.iter().map(|(_, label)| *label).collect::<BTreeSet<_>>(), BTreeSet::from(["keep"]));
}

#[test]
fn a_capture_of_the_keys_of_latin_names_holds_scraps_and_russian_words_with_signs_of_the_other_layout() {
    use ks_context::context_model::ACTIONS;
    // A name no change of layout was made for (`гзч` for `upx`), and Russian words of a person who types right: whole, they are
    // words Russian text writes, and nothing is asked. A stop inside a word leaves a scrap of it, one asked about where its keys
    // type a word texts write (`зде` `plt`), and the comma looked for where the English layout has it comes out a letter of the
    // word.
    write_messages("names.jsonl.gz", &["работа через upx сегодня", "мы хотели тебя, спросить", "зачем нужно выбрать шаблон здесь"]);
    let asked = |folder: &str, mode: &str, treatment: Treatment<'_>| -> BTreeSet<(String, String, &'static str)> {
        let rows = captured_with(folder, "names.jsonl.gz", &[mode], Treatment { questions: Some("latinkeys"), ..treatment });
        rows.into_iter().map(|(item, label)| (item.original, item.trigger, ACTIONS[label].as_str())).collect()
    };
    let row = |word: &str, trigger: &str, label: &'static str| (word.to_owned(), trigger.to_owned(), label);
    assert!(asked("capture-names-forgotten", "forget_en", Treatment::default()).contains(&row("гзч", "space", "convert")));
    assert_eq!(asked("capture-names", "correct", Treatment::default()), BTreeSet::new());
    let stopped = asked("capture-names-stopped", "correct", Treatment { stop_share: 1.0, ..Treatment::default() });
    assert_eq!(stopped, BTreeSet::from([row("зде", "pause", "keep")]));
    let signed = |folder: &str, mode: &str| asked(folder, mode, Treatment { english_signs_share: 1.0, ..Treatment::default() });
    assert_eq!(signed("capture-names-signed", "correct"), BTreeSet::from([row("тебяб", "space", "keep")]));
    // Who starts in the other layout looks for no sign there while that layout is on.
    assert_eq!(signed("capture-names-started", "start_wrong"), BTreeSet::from([row("тебяб", "space", "keep")]));
    // Held, the question of a name left is asked again beside the next word, and a rest after the name asks it on a pause.
    let held = asked("capture-names-held", "forget_en", Treatment { hold_share: 1.0, pause_share: 1.0, ..Treatment::default() });
    assert!(held.contains(&row("гзч", "pause", "convert")), "{held:?}");
}

#[test]
fn a_capture_of_the_second_look_stops_after_every_word_and_one_of_words_asked_again_converts_them_boldly() {
    // `Abu` is the keys of `Фиг` and `Dj` those of `Во`: typed as meant, such a word converts when the model leans to its other
    // reading at all, and the next word, whose keys went with the layout, has it asked again.
    write_messages("twins.jsonl.gz", &["Abu came home", "Dj is here", "Привет, Abu came", "Привет, zxqwv came", "I came home"]);
    let asked = |questions: &str| -> Vec<(ks_context::context_model::ContextEvidence, &'static str)> {
        let treatment = Treatment { pause_share: 1.0, questions: Some(questions), ..Treatment::default() };
        let rows = captured_with(&format!("capture-{questions}"), "twins.jsonl.gz", &["correct"], treatment);
        assert!(!rows.is_empty(), "{questions}");
        rows.into_iter().map(|(item, label)| (item, ks_context::context_model::ACTIONS[label].as_str())).collect()
    };
    let shown = |rows: &[(ks_context::context_model::ContextEvidence, &'static str)]| format!("{:?}", rows.iter().map(|(item, label)| (&item.original, &item.trigger, &item.field.after, item.revisit, *label)).collect::<Vec<_>>());
    // Held, the first question waits, and the word is asked about again beside the next one.
    let held = captured_with("capture-second-held", "twins.jsonl.gz", &["correct"], Treatment { hold_share: 1.0, questions: Some("second"), ..Treatment::default() });
    assert!(held.iter().any(|(item, _)| item.after_origin != ks_context::context_model::AfterOrigin::None && !item.revisit), "{}", held.len());
    let every = asked("second");
    assert!(every.iter().any(|(item, _)| matches!(item.original.as_str(), "Abu" | "Dj") && matches!(item.trigger.as_str(), "pause") && !item.revisit), "{}", shown(&every));
    let again = asked("second-again");
    assert!(again.iter().all(|(item, _)| item.revisit && !item.field.after.is_empty()), "{}", shown(&again));
    assert!(again.iter().any(|(item, label)| matches!(item.original.as_str(), "Abu" | "Dj") && matches!(*label, "keep")), "{}", shown(&again));
}

#[test]
fn a_capture_keeps_the_questions_a_recipe_names_and_verifies_against_its_files() {
    let bench = &*BENCH;
    let folder = scratch("capture");
    let classes = [None, Some("variable"), Some("dotted"), Some("alnum"), Some("alnum-general"), Some("numbered"), Some("numbered-general"), Some("hypothesis"), Some("short"), Some("slip"), Some("sign"), Some("resume"), Some("cyrletter"), Some("dash"), Some("digitdot"), Some("quote"), Some("upper"), Some("common"), Some("letter"), Some("serial"), Some("upperru"), Some("signtail"), Some("whole"), Some("latinkeys"), Some("digitkeys"), Some("lonekeys"), Some("fewkeys")];
    let path = manifest(&folder, 2, &classes);
    let results = capture(&bench.resources, &path, &bench.folder, &bench.model, None, false, 2).expect("captured");
    assert_eq!(results.as_object().expect("a table").len(), classes.len());
    let written = serde_json::from_slice::<Value>(&std::fs::read(&path).expect("the manifest")).expect("json");
    assert!(written["sources"][0]["sha256"].is_string());
    // The same run reads the same questions.
    let again = capture(&bench.resources, &path, &bench.folder, &bench.model, None, true, 2).expect("verified");
    assert_eq!(again, results);
    // One source only, and a file that differs.
    let only = capture(&bench.resources, &path, &bench.folder, &bench.model, Some("source0.jsonl.xz"), true, 1).expect("verified");
    assert_eq!(only.as_object().expect("a table").len(), 1);
    let other = folder.join("source0.jsonl.xz");
    let mut encoder = xz2::write::XzEncoder::new(Vec::new(), 1);
    encoder.write_all(b"other").expect("in memory");
    std::fs::write(&other, encoder.finish().expect("in memory")).expect("a file");
    assert!(capture(&bench.resources, &path, &bench.folder, &bench.model, Some("source0.jsonl.xz"), true, 1).unwrap_err().contains("differ"));
    std::fs::remove_file(&other).expect("the file goes");
    assert!(capture(&bench.resources, &path, &bench.folder, &bench.model, Some("source0.jsonl.xz"), true, 1).is_err());
    // The older schema, and what no schema allows.
    let old = scratch("capture-old");
    let path = manifest(&old, 1, &[Some("hypothesis"), Some("short"), Some("slip")]);
    capture(&bench.resources, &path, &bench.folder, &bench.model, None, false, 1).expect("captured");
    let refused = |value: &Value, words: &str| {
        let path = old.join("refused.json");
        std::fs::write(&path, serde_json::to_vec(value).expect("json")).expect("a manifest");
        let said = capture(&bench.resources, &path, &bench.folder, &bench.model, None, false, 1).expect_err(words);
        assert!(said.contains(words), "{words}: {said}");
    };
    refused(&json!({"schema_version": 4, "sources": []}), "invalid captured question manifest");
    refused(&json!({"schema_version": 2}), "without sources");
    refused(&json!({"schema_version": 2, "sources": [{"file": "x", "recipe": {}}]}), "without messages");
    let mut unknown = base_recipe();
    unknown["messages"] = json!("messages.jsonl.gz");
    unknown["questions"] = json!("unheard of");
    refused(&json!({"schema_version": 2, "sources": [{"file": "x", "recipe": unknown}]}), "no class of questions");
}

struct Chat {
    tree: PathBuf,
    directory: PathBuf,
    folder: PathBuf,
    ledger: PathBuf,
    sequences: PathBuf,
    candidate: PathBuf,
    baseline: PathBuf,
}

fn chat(name: &str, test_count: u64) -> Chat {
    let folder = scratch(name);
    let tree = small_tree(&format!("{name}-tree"), &recipe());
    let directory = folder.join("messages");
    let texts: Vec<&str> = MIXED.iter().chain(&RUSSIAN).copied().collect();
    chat_messages(&tree, &directory, &texts, test_count);
    let candidate = folder.join("candidate.json");
    std::fs::copy(tree.join("resources/models/context_policy_v1.json"), &candidate).expect("a copy");
    let baseline = tree.join("model/context_v3/baseline-context-v1.json");
    let (ledger, sequences) = (folder.join("ledger"), folder.join("sequences"));
    std::fs::create_dir_all(&ledger).expect("a folder");
    std::fs::create_dir_all(&sequences).expect("a folder");
    Chat { tree, directory, folder, ledger, sequences, candidate, baseline }
}

fn run_chat(chat: &Chat, split: &str, output: &Path, candidate: &Path, baseline: &Path) -> Result<Value, String> {
    read_chat(chat, split, output, candidate, baseline, false)
}

/// Whether the test can be read, as `promote` asks before any sealed byte.
fn check_chat(chat: &Chat, candidate: &Path, baseline: &Path) -> Result<Value, String> {
    read_chat(chat, "test", &chat.folder.join("unwritten.json"), candidate, baseline, true)
}

fn read_chat(chat: &Chat, split: &str, output: &Path, candidate: &Path, baseline: &Path, check_only: bool) -> Result<Value, String> {
    let resources = chat.tree.join("resources");
    devchat(&DevchatRequest {
        root: &chat.tree,
        resource_dir: &resources,
        split,
        directory: &chat.directory,
        candidate,
        released: &chat.candidate,
        baseline,
        output,
        ledger: &chat.ledger,
        sequences_ledger: &chat.sequences,
        workers: 2,
        check_only,
    })
}

/// A sealed test the sequence ledger holds as passed, for a candidate.
fn passed_sequences(chat: &Chat, candidate: &Path, passed: bool) {
    let identity = json!({"artifact_sha256": ks_train::corpus::checksum(candidate).expect("a checksum")});
    std::fs::write(chat.sequences.join("a.access.json"), serde_json::to_vec(&identity).expect("json")).expect("a record");
    std::fs::write(chat.sequences.join("a.outcome.json"), serde_json::to_vec(&json!({"split": "test", "promotion_passed": passed})).expect("json")).expect("a record");
}

#[test]
fn a_chat_test_is_read_after_a_development_result_that_holds() {
    let run = chat("chat", 4);
    let output = run.folder.join("chat.json");
    // The baseline against itself gains nothing, so the floors do not hold.
    let same = run_chat(&run, "dev", &output, &run.baseline, &run.baseline).expect("a result");
    assert_eq!(same["floors"]["f1_better_than_baseline"], json!(false));
    // No development result of this candidate.
    let refused = |words: &str, candidate: &Path, baseline: &Path| {
        let said = run_chat(&run, "test", &output, candidate, baseline).expect_err(words);
        assert!(said.contains(words), "{words}: {said}");
    };
    refused("no development result", &run.candidate, &run.baseline);
    refused("holds no gain", &run.baseline, &run.baseline);
    // Development, for the candidate.
    let result = run_chat(&run, "dev", &output, &run.candidate, &run.baseline).expect("a result");
    assert!(output.is_file());
    let development = run.ledger.join(format!("{}.dev.json", ks_train::corpus::checksum(&run.candidate).expect("a checksum")));
    let mut recorded: Value = serde_json::from_slice(&std::fs::read(&development).expect("the record")).expect("json");
    assert_eq!(recorded["split"], json!("dev"));
    assert!(result["results"]["candidate"]["correct"]["n"].as_i64().expect("a count") > 0);
    // Whatever it held, a test is read only after floors that hold, the same runtime and pairs.
    for floor in recorded["floors"].as_object_mut().expect("the floors").values_mut() {
        *floor = json!(true);
    }
    let holds = serde_json::to_vec(&recorded).expect("json");
    std::fs::write(&development, &holds).expect("a record");
    let mut other_runtime = recorded.clone();
    other_runtime["runtime"] = json!({});
    std::fs::write(&development, serde_json::to_vec(&other_runtime).expect("json")).expect("a record");
    refused("differ from the candidate's development", &run.candidate, &run.baseline);
    // `promote` asks the same before any sealed byte.
    assert!(check_chat(&run, &run.candidate, &run.baseline).expect_err("another runtime").contains("differ from the candidate's development"));
    let mut other_pairs = recorded.clone();
    other_pairs["pairs"]["baseline"]["sha256"] = json!("0");
    std::fs::write(&development, serde_json::to_vec(&other_pairs).expect("json")).expect("a record");
    refused("differ from the candidate's development", &run.candidate, &run.baseline);
    std::fs::write(&development, &holds).expect("a record");
    // Ready, though no Tatoeba test was read yet: that one comes after the check. Nothing is claimed or written.
    let claimed = |ledger: &Path| std::fs::read_dir(ledger).expect("the ledger").flatten().filter(|entry| entry.path().to_string_lossy().ends_with(".access.json")).count();
    let before = claimed(&run.ledger);
    let ready = check_chat(&run, &run.candidate, &run.baseline).expect("ready");
    assert_eq!((ready["ready"].clone(), claimed(&run.ledger)), (json!(true), before));
    assert!(ready["fresh_mixed"].as_i64().is_some_and(|fresh| fresh > 0) && !run.folder.join("unwritten.json").exists());
    // No Tatoeba test passed: none at all, one that failed, one of another model.
    refused("passed no Tatoeba test", &run.candidate, &run.baseline);
    passed_sequences(&run, &run.candidate, false);
    refused("passed no Tatoeba test", &run.candidate, &run.baseline);
    passed_sequences(&run, &run.baseline, true);
    refused("passed no Tatoeba test", &run.candidate, &run.baseline);
    passed_sequences(&run, &run.candidate, true);
    // Somebody else is reading.
    std::fs::write(run.ledger.join(".access-lock"), b"").expect("a lock");
    refused("locked", &run.candidate, &run.baseline);
    std::fs::remove_file(run.ledger.join(".access-lock")).expect("the lock goes");
    // A draw that shares messages with a read before.
    let accepted: Vec<String> = MIXED.iter().map(|text| digest(text.as_bytes())).collect();
    std::fs::write(run.ledger.join("earlier.access.json"), serde_json::to_vec(&json!({"pairs": {"candidate": {"sha256": "0"}}, "test_membership": {"messages": [accepted[0]], "questions": []}})).expect("json")).expect("a record");
    let read = run_chat(&run, "test", &output, &run.candidate, &run.baseline).expect("what is left is read");
    assert!(read["messages"].as_i64().expect("a count") > 0);
    assert_eq!(read["split"], json!("test"));
    // Read again it comes from the ledger.
    assert_eq!(run_chat(&run, "test", &output, &run.candidate, &run.baseline).expect("recorded"), read);
    let access: Vec<PathBuf> = std::fs::read_dir(&run.ledger).expect("the ledger").flatten().map(|entry| entry.path()).filter(|path| path.to_string_lossy().ends_with(".result.json")).collect();
    for path in access {
        std::fs::remove_file(path).expect("the record goes");
    }
    refused("no result was recorded", &run.candidate, &run.baseline);
}

#[test]
fn a_chat_test_of_too_few_messages_or_with_other_files_reads_nothing() {
    let run = chat("chat-few", 1000);
    let output = run.folder.join("few.json");
    run_chat(&run, "dev", &output, &run.candidate, &run.baseline).expect("a result");
    let development = run.ledger.join(format!("{}.dev.json", ks_train::corpus::checksum(&run.candidate).expect("a checksum")));
    let mut recorded: Value = serde_json::from_slice(&std::fs::read(&development).expect("the record")).expect("json");
    for floor in recorded["floors"].as_object_mut().expect("the floors").values_mut() {
        *floor = json!(true);
    }
    std::fs::write(&development, serde_json::to_vec(&recorded).expect("json")).expect("a record");
    passed_sequences(&run, &run.candidate, true);
    let said = run_chat(&run, "test", &output, &run.candidate, &run.baseline).expect_err("too few");
    assert!(said.contains("fewer fresh messages"), "{said}");
    assert!(check_chat(&run, &run.candidate, &run.baseline).expect_err("too few").contains("fewer fresh messages"));
    // Files that are not those the tree pins.
    std::fs::write(run.directory.join("devchat-dev.messages.jsonl.gz"), gz(&["{\"text\": \"другой\"}".to_owned()])).expect("a file");
    let said = run_chat(&run, "dev", &output, &run.candidate, &run.baseline).expect_err("other files");
    assert!(said.contains("differ from the pinned"), "{said}");
    std::fs::remove_file(run.directory.join("devchat-dev.messages.jsonl.gz")).expect("the file goes");
    assert!(run_chat(&run, "dev", &output, &run.candidate, &run.baseline).is_err());
    // A batch the tree lists, read with the rest of a test.
    assert!(run_chat(&run, "dev", &output, Path::new("/nonexistent"), &run.baseline).is_err());
}

/// What `ks-train mixed` writes: how many messages of each way of typing there were, and how many came out right.
#[derive(serde::Deserialize)]
struct Typed {
    summary: std::collections::BTreeMap<String, Counted>,
}

#[derive(serde::Deserialize)]
struct Counted {
    n: i64,
    ok: i64,
}

/// The commands as a person runs them.
#[test]
fn the_commands_type_and_capture() {
    let bench = &*BENCH;
    let root = tree();
    let output = bench.folder.join("cli.json");
    let run = trainer()
        .arg("mixed")
        .arg("--tree")
        .arg(&root)
        .arg("--messages")
        .arg(&bench.messages)
        .args(["--count", "4", "--kinds", "comment", "--seed", "cli", "--russian-share", "0.5", "--typo-rate", "0.1", "--prefix-rate", "0.5", "--jobs", "1"])
        .arg("--code")
        .arg(&bench.code)
        .arg("--output")
        .arg(&output)
        .output()
        .expect("the trainer starts");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let edit = trainer().arg("mixed").arg("--tree").arg(&root).arg("--messages").arg(&bench.messages).args(["--count", "2", "--edit", "--jobs", "1"]).arg("--output").arg(&output).arg("--model").arg(&bench.model).output().expect("the trainer starts");
    assert!(edit.status.success(), "{}", String::from_utf8_lossy(&edit.stderr));
    // A recipe in a file in place of the options, and a file that is not there.
    let recipe = bench.folder.join("cli-recipe.json");
    std::fs::write(&recipe, br#"{"seed": "cli", "kinds": ["comment"], "count": 2, "russian_share": 0.5, "modes": ["correct"], "stop_share": 1.0, "english_signs_share": 1.0}"#).expect("a recipe");
    let whole = |recipe: &Path| trainer().arg("mixed").arg("--tree").arg(&root).arg("--messages").arg(&bench.messages).arg("--recipe").arg(recipe).args(["--jobs", "1"]).arg("--output").arg(&output).output().expect("the trainer starts");
    let run = whole(&recipe);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let typed: Typed = ks_text::json::loads(std::fs::read(&output).expect("what was typed")).expect("a report");
    assert!(typed.summary.keys().eq(["correct"]) && typed.summary.values().all(|counted| counted.n > 0 && counted.ok <= counted.n));
    assert!(!whole(&bench.folder.join("no-such-recipe.json")).status.success());
    let folder = scratch("capture-cli");
    let path = manifest(&folder, 2, &[None]);
    let captured = trainer().arg("capture").arg("--tree").arg(&root).arg("--manifest").arg(&path).arg("--messages").arg(&bench.folder).arg("--model").arg(&bench.model).args(["--jobs", "1"]).output().expect("the trainer starts");
    assert!(captured.status.success(), "{}", String::from_utf8_lossy(&captured.stderr));
    let verified = trainer().arg("capture").arg("--tree").arg(&root).arg("--manifest").arg(&path).arg("--messages").arg(&bench.folder).arg("--model").arg(&bench.model).args(["--verify", "--only", "source0.jsonl.xz", "--jobs", "1"]).output().expect("the trainer starts");
    assert!(verified.status.success(), "{}", String::from_utf8_lossy(&verified.stderr));
    let refused = trainer().arg("devchat").arg("--tree").arg(&root).args(["--split", "dev"]).arg("--directory").arg(&folder).arg("--candidate").arg(&bench.model).arg("--output").arg(&output).args(["--jobs", "1"]).output().expect("the trainer starts");
    assert!(!refused.status.success());
}
