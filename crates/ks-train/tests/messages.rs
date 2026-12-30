//! The message pools made from their public sources, from small samples of each source's format.
#![expect(clippy::disallowed_types, clippy::disallowed_macros, clippy::disallowed_methods, reason = "temporary: these tests still build and read their JSON as untyped trees; step 7 of the strict-json plan types them and removes this")]
mod support;

use flate2::Compression;
use flate2::write::GzEncoder;
use flate2::read::MultiGzDecoder;
use ks_context::context_model::{ALNUM_ALPHABETS, ALNUM_APART_CYRILLIC, ALNUM_APART_LATIN, ALNUM_GENERAL_CYRILLIC, ALNUM_GENERAL_CYRILLIC_PATTERNS, ALNUM_GENERAL_LATIN, ALNUM_GENERAL_LATIN_PATTERNS, ALNUM_SERIAL_CYRILLIC, ALNUM_SERIAL_LATIN};
use ks_train::apart::Apart;
use ks_train::messages::{post_messages, unescape};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::LazyLock;
use support::{digest, recipe, scratch, small_tree, trainer, tree};

fn tatoeba() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tatoeba")
}

fn gz_lines(path: &Path) -> Vec<String> {
    let mut text = String::new();
    MultiGzDecoder::new(std::fs::File::open(path).expect("a file")).read_to_string(&mut text).expect("text");
    text.lines().map(str::to_owned).collect()
}

fn gz_write(path: &Path, bytes: &[u8]) {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).expect("in memory");
    std::fs::write(path, encoder.finish().expect("in memory")).expect("a file");
}

fn zstd(path: &Path, lines: &[Value]) {
    let text: Vec<String> = lines.iter().map(Value::to_string).collect();
    let bytes = text.join("\n") + "\n";
    std::fs::write(path, ruzstd::encoding::compress_to_vec(bytes.as_bytes(), ruzstd::encoding::CompressionLevel::Fastest)).expect("a file");
}

/// Sentences of the shape the classes of questions look for, for every split a question can fall in.
const POSTS: [&str; 29] = [
    "Запусти git status и покажи вывод.",
    "Открой файл main.py и поправь строку",
    "переменная x равна пяти тут",
    "переменная я равна пяти тут",
    "формула x = 5 тут простая",
    "модель x86 работает быстро сегодня",
    "модель ч86 работает быстро сегодня",
    "ключ -v или --verbose покажет больше",
    "версия 2.5 уже вышла сегодня",
    "версия 3, вышла вчера вечером",
    "код 5б тут лежит рядом",
    "\"цитата\" тут и текст дальше",
    "а я пошёл домой вечером",
    "на проект идёт git и он работает",
    "про git ты знаешь хорошо",
    "в проекте и git и всё",
    "use t. Тут есть текст",
    "сайт ya.ru и почта на нём",
    "сайт нф.ру и почта на нём",
    "Проект большой и проект важный",
    "Проект новый и проект хороший",
    "Проект старый и проект сложный",
    "Проект мой и проект твой",
    "Проект наш и проект общий",
    "код 7zip лежит в папке",
    "код 7zip лежит в корне",
    "код 7zip лежит на диске",
    "код 7zip лежит на сервере",
    "код 7zip лежит в архиве",
];

struct Sources {
    folder: PathBuf,
    so: PathBuf,
    taiga: PathBuf,
    out: PathBuf,
}

fn so_records() -> Vec<Value> {
    let mut records = Vec::new();
    for (index, post) in POSTS.iter().enumerate() {
        let question = 100 + index;
        records.push(json!({
            "question_id": question,
            "title": format!("{post} заголовок"),
            "text_markdown": format!("{post}\n\n```\nlet value = {index};\nx\nlet shared = always_the_same();\nprint(\"кириллица в строке кода\");\n```\n\n    fn indented_{index}() -> i32 {{ 1 }}\n"),
            "comments": [{"text": format!("вопрос к {post}")}, {"text": post}],
            "answers": [{"text_markdown": format!("ответ на {post}\n\n```rust\nprintln!(\"{index}\");\n```"), "comments": [{"text": format!("ещё {post}")}]}],
        }));
    }
    records.push(json!({"question_id": 99, "text_markdown": ""}));
    records
}

fn conllu(folder: &Path, name: &str, sentences: &[&str]) {
    let mut text = String::new();
    for (index, sentence) in sentences.iter().enumerate() {
        text.push_str(&format!("# sent_id = {name}-{index}\n# text = {sentence}\n1\tслово\t_\n\n"));
    }
    std::fs::write(folder.join(format!("{name}.conllu")), text).expect("a file");
}

static SOURCES: LazyLock<Sources> = LazyLock::new(|| {
    let folder = scratch("messages");
    let so = folder.join("so.jsonl.zst");
    zstd(&so, &so_records());
    let taiga = folder.join("taiga");
    std::fs::create_dir_all(&taiga).expect("a folder");
    std::fs::write(taiga.join("notes.txt"), b"").expect("a file");
    conllu(&taiga, "ru_taiga-ud-train-a", &["Мы пошли домой вечером.", "Он читает книгу", "Да!", "Hello world friends", "Это git в тексте!", "Проект большой идёт…", "Вот ⊕ странный знак тут."]);
    conllu(&taiga, "ru_taiga-ud-dev", &["Кошка спит на диване.", "Я"]);
    conllu(&taiga, "ru_taiga-ud-test", &["Собака бежит по двору."]);
    let out = folder.join("out");
    let made = trainer().arg("messages").arg("--tree").arg(tree()).arg("--out").arg(&out).arg("--so").arg(&so).arg("--tatoeba").arg(tatoeba()).arg("--taiga").arg(&taiga).output().expect("the trainer starts");
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    Sources { folder, so, taiga, out }
});

fn tool(command: &str, arguments: &[&std::ffi::OsStr]) -> Output {
    trainer().arg(command).arg("--tree").arg(tree()).args(arguments).output().expect("the trainer starts")
}

#[test]
fn html_entities_read_as_html_reads_them() {
    for (text, read) in [
        ("plain", "plain"),
        ("&amp; &lt;x&gt;", "& <x>"),
        ("&#1071; &#x42f; &#X42F;", "Я Я Я"),
        ("&#128;", "€"),
        ("&#xD800;", "\u{fffd}"),
        ("&#1114112;", "\u{fffd}"),
        ("&#99999999999999999999;", "\u{fffd}"),
        ("&#4294967296;", "\u{fffd}"),
        ("&#x1;", ""),
        ("&#0;", "\u{fffd}"),
        ("&ampere", "&ere"),
        ("&nosuchname;", "&nosuchname;"),
        ("&zz", "&zz"),
        ("a & b", "a & b"),
    ] {
        assert_eq!(unescape(text), read, "{text}");
    }
}

#[test]
fn a_post_is_cut_into_messages_a_person_could_type() {
    let joined = |text: &str| -> Vec<String> { post_messages(text).iter().map(|tokens| tokens.join(" ")).collect() };
    assert_eq!(joined("Привет как дела"), ["Привет как дела"]);
    assert!(joined("Hello my friends here").is_empty(), "no Cyrillic");
    assert!(joined("да").is_empty(), "too short");
    assert_eq!(joined("```\nкод тут внутри\n```\nа это текст снаружи"), ["а это текст снаружи"]);
    assert_eq!(joined("    отступ это код\nа это текст снаружи"), ["а это текст снаружи"]);
    assert_eq!(joined("смотри [ссылку тут](http://example.com) сегодня"), ["смотри ссылку тут сегодня"]);
    assert_eq!(joined("смотри https://example.com/a сегодня вечером"), ["смотри сегодня вечером"]);
    assert_eq!(joined("<b>жирный</b> текст &amp; ещё"), ["жирный текст & ещё"]);
    assert_eq!(joined("@user привет @ тебе как дела"), ["привет @ тебе как дела"]);
    assert_eq!(joined("@ привет тебе друг"), ["@ привет тебе друг"]);
    assert_eq!(joined("@user_name.x-y как тут дела"), ["как тут дела"]);
    assert_eq!(joined("как тут дела @user"), ["как тут дела"]);
    assert_eq!(joined("`код` и **жирный** и __тут__ всё"), ["код и жирный и тут всё"]);
    assert_eq!(joined("«кавычки» и ’апостроф‘ — тире… да\u{a0}нет"), ["\"кавычки\" и 'апостроф' - тире... да нет"]);
    assert_eq!(joined("# заголовок вот такой тут\n> цитата вот такая тут\n\n* пункт вот такой тут"), ["заголовок вот такой тут", "цитата вот такая тут", "пункт вот такой тут"]);
    assert!(joined("смесьlatin тут тоже есть").is_empty(), "letters of two scripts in one token");
    assert!(joined("слово ⊕ тут тоже есть").is_empty(), "a sign nobody types");
    let long = (0..30).map(|_| "слово").collect::<Vec<_>>().join(" ");
    assert!(joined(&long).is_empty(), "too long");
    let cut = joined(&format!("{long}. Вот второе предложение тут!   А третье короткое здесь"));
    assert_eq!(cut, ["Вот второе предложение тут!", "А третье короткое здесь"]);
    assert!(joined("\n \n").is_empty());
}

#[test]
fn every_source_makes_its_pool() {
    let sources = &*SOURCES;
    for name in ["so-train.jsonl.gz", "tatoeba-train.jsonl.gz", "tatoeba-chat-train.jsonl.gz", "tatoeba-bare-train.jsonl.gz", "taiga-train.jsonl.gz", "taiga-chat-train.jsonl.gz", "taiga-dev.jsonl.gz", "taiga-test.jsonl.gz", "code-train.txt.gz", "code-train.qids.txt.gz"] {
        assert!(!gz_lines(&sources.out.join(name)).is_empty(), "{name}");
    }
    let row: Value = serde_json::from_str(&gz_lines(&sources.out.join("taiga-train.jsonl.gz"))[0]).expect("json");
    assert_eq!(row["kind"], json!("taiga"));
    // Only some sources, or none.
    let only = sources.folder.join("only");
    let output = trainer().arg("messages").arg("--tree").arg(tree()).arg("--out").arg(&only).arg("--tatoeba").arg(tatoeba()).output().expect("the trainer starts");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let nothing = sources.folder.join("nothing");
    assert!(trainer().arg("messages").arg("--tree").arg(tree()).arg("--out").arg(&nothing).output().expect("the trainer starts").status.success());
    // A source with no question, or a sentence with no number.
    let bad = sources.folder.join("bad.jsonl.zst");
    zstd(&bad, &[json!({"title": "нет вопроса"})]);
    let output = trainer().arg("messages").arg("--tree").arg(tree()).arg("--out").arg(sources.folder.join("bad")).arg("--so").arg(&bad).arg("--tatoeba").arg(tatoeba()).output().expect("the trainer starts");
    assert!(!output.status.success());
    let wrong = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tatoeba-bad");
    let output = trainer().arg("messages").arg("--tree").arg(tree()).arg("--out").arg(sources.folder.join("bad2")).arg("--tatoeba").arg(&wrong).output().expect("the trainer starts");
    assert!(!output.status.success());
    let garbage = sources.folder.join("garbage.jsonl.zst");
    std::fs::write(&garbage, b"not zstd").expect("a file");
    let output = trainer().arg("messages").arg("--tree").arg(tree()).arg("--out").arg(sources.folder.join("bad3")).arg("--so").arg(&garbage).arg("--tatoeba").arg(tatoeba()).output().expect("the trainer starts");
    assert!(!output.status.success());
    let empty = sources.folder.join("no-taiga");
    std::fs::create_dir_all(&empty).expect("a folder");
    let output = trainer().arg("messages").arg("--tree").arg(tree()).arg("--out").arg(sources.folder.join("bad4")).arg("--taiga").arg(&empty).output().expect("the trainer starts");
    assert!(!output.status.success());
}

#[test]
fn the_tables_of_words_count_what_the_pools_hold() {
    let sources = &*SOURCES;
    let table = sources.folder.join("terms.json");
    let output = tool("terms", &["--messages".as_ref(), sources.out.as_os_str(), "--out".as_ref(), table.as_os_str()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let terms: Value = serde_json::from_slice(&std::fs::read(&table).expect("a table")).expect("json");
    assert!(terms.get("latin").is_some() && terms.get("russian").is_some());
    let table = sources.folder.join("alnum.json");
    let members = sources.folder.join("left-out.jsonl.gz");
    gz_write(&members, b"{\"question\": 100}\n");
    // General text (the Leipzig sentences) is counted apart: a road in capitals is no `м4`, other tokens have no case, and
    // what is written fewer than five times is left out, its pattern counted all the same.
    let sentences: Vec<String> = (1..=6)
        .map(|number| format!("{number}\tна трассе М4 стоит (ПС5) и 4K телевизор\n"))
        .chain((7..=8).map(|number| format!("{number}\tпродаю пс5 или пс4 недорого\n")))
        .chain((9..=13).map(|number| format!("{number}\tкубов м{number} привезли вчера\n")))
        // Names and units apart from their number are counted by their letters, and those rarer than five times left out.
        .chain((14..=19).map(|number| format!("{number}\tмодель Ту-144, кв. {number}, рост 172 см и GTX 1050\n")))
        .chain((20..=23).map(|number| format!("{number}\tпривезли им {number} кг яблок\n")))
        // Words with a slash between them hold no digit: the pattern is the token itself, counted once.
        .chain((24..=29).map(|number| format!("{number}\tнужны логин и/или пароль\n")))
        .collect();
    let general_text = leipzig_folder("alnum-leipzig", ["", ""], [&sentences.concat(), ""]);
    let arguments = |members: &Path| -> Vec<std::ffi::OsString> {
        ["--messages".into(), sources.out.clone().into(), "--leipzig".into(), general_text.clone().into(), "--out".into(), table.clone().into(), "--members".into(), members.into()].to_vec()
    };
    let run = |members: &Path| tool("alnum", &arguments(members).iter().map(std::ffi::OsString::as_os_str).collect::<Vec<_>>());
    let output = run(&members);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let alnum: BTreeMap<String, BTreeMap<String, i64>> = serde_json::from_slice(&std::fs::read(&table).expect("a table")).expect("json");
    assert!(alnum.keys().eq(ALNUM_ALPHABETS));
    let counted = |pairs: &[(&str, i64)]| pairs.iter().map(|&(token, count)| (token.to_owned(), count)).collect::<BTreeMap<String, i64>>();
    for (section, held) in [
        (ALNUM_GENERAL_CYRILLIC, counted(&[("М4", 6), ("пс5", 8)])),
        (ALNUM_GENERAL_CYRILLIC_PATTERNS, counted(&[("М#", 6), ("пс#", 10)])),
        (ALNUM_GENERAL_LATIN, counted(&[("4K", 6)])),
        // A name joined to its number by a hyphen, by its letters and with any number.
        (ALNUM_SERIAL_CYRILLIC, counted(&[("ту-#", 6), ("и/или", 6)])),
        (ALNUM_SERIAL_LATIN, counted(&[])),
        (ALNUM_GENERAL_LATIN_PATTERNS, counted(&[("#K", 6)])),
        (ALNUM_APART_CYRILLIC, counted(&[("ту#", 6), ("кв#", 6), ("#см", 6)])),
        (ALNUM_APART_LATIN, counted(&[("gtx#", 6)])),
    ] {
        assert_eq!(alnum[section], held, "{section}");
    }
    // Patterns are counted over every token, the ones too rare to be kept whole too: none outnumbers its tokens.
    for (tokens, patterns) in [("latin", "latin_pattern"), ("cyrillic", "cyrillic_pattern")] {
        let counted = &alnum[patterns];
        assert!(!counted.is_empty(), "{patterns}");
        assert!(counted.keys().all(|pattern| !pattern.chars().any(|c| c.is_ascii_digit())), "{patterns}");
        assert!(counted.values().sum::<i64>() >= alnum[tokens].values().sum::<i64>(), "{patterns}");
    }
    let bad_members = sources.folder.join("bad-members.jsonl.gz");
    gz_write(&bad_members, b"{}\n");
    assert!(!run(&bad_members).status.success());
    // The Leipzig lists.
    let leipzig = sources.folder.join("leipzig");
    let inner = leipzig.join("x-1/ru/");
    std::fs::create_dir_all(&inner).expect("a folder");
    std::fs::create_dir_all(leipzig.join("other")).expect("a folder");
    std::fs::write(leipzig.join("x-file"), b"").expect("a file");
    std::fs::write(leipzig.join("x-1/notes.txt"), b"").expect("a file");
    std::fs::write(inner.join("notes.txt"), b"").expect("a file");
    std::fs::write(inner.join("ru-words.txt"), "1\tда\t10\n2\tнет\t3\n3\tдлинное\t100\n4\tya\t100\nкороткая\n5\tДА\t2\n6\tДа\t5\n7\tШТ\t9\n").expect("a file");
    // The words right after a word of Cyrillic letters on a line of the ru.stackoverflow messages: digits and signs between
    // them aside, nothing first on a line or after a Latin word, no question of the developer chat.
    let short_messages = sources.folder.join("short-messages");
    std::fs::create_dir_all(&short_messages).expect("a folder");
    let mut lines: Vec<String> = (1..=6).map(|qid| format!("{{\"qid\": {qid}, \"text\": \"почта майл ру работает\"}}")).collect();
    lines.extend((7..=11).map(|qid| format!("{{\"qid\": {qid}, \"text\": \"купил 5 шт, и if\"}}")));
    lines.push("{\"qid\": 12, \"text\": \"ру\\nhe ру\"}".to_owned());
    lines.push("{\"qid\": 100, \"text\": \"майл ру\"}".to_owned());
    // A word of other letters is neither Russian nor Latin.
    lines.push("{\"qid\": 13, \"text\": \"пять їжак\"}".to_owned());
    // Of a thousand words after `зови` most are Latin ones, after `пять` none, and after `дома` as many as after any word; a word
    // seen with fewer than a hundred words after it, `майл`, has no share. A question of a later batch is counted for the words
    // of two and three letters alone.
    lines.extend((200..300).flat_map(|qid| ["зови git\\nпять слов\\nдома git\\nдома слово", "зови ptr4\\nпять слов"].map(|text| format!("{{\"qid\": {qid}, \"text\": \"{text}\"}}"))));
    lines.extend((300..310).map(|qid| format!("{{\"qid\": {qid}, \"text\": \"пять ёж\\nпять git\"}}")));
    let later = sources.folder.join("later.jsonl.gz");
    gz_write(&later, (300..310).map(|qid| format!("{{\"question\": {qid}}}\n")).collect::<String>().as_bytes());
    gz_write(&short_messages.join("so-train.jsonl.gz"), (lines.join("\n") + "\n").as_bytes());
    // Subtitles: a line that is one word, or opens with one before a sign, after the dash of a speaker or a quote; the beginning of a file, cut in its last line.
    let subtitles = sources.folder.join("subtitles");
    std::fs::create_dir_all(&subtitles).expect("a folder");
    let russian = ["Ну?\n", "- Ну...\n", "Ну, пошли.\n", "\"Ну!\"\n", "НУ\r\n", "Ну да\n", "А-а!\n", "Мама: иду\n", "Привет.\n", "ok\n", "м2\n", "...\n", "\n"].concat();
    let english = ["It's.\n", "Ok.. go.\n", "OK…\n", "- Ok!\n", "ok\n", "Ok; ye.\n", "Ok. Go.\n", "Ну.\n", "MAN: Hi.\n"].concat();
    let cut = |name: &str, text: &str| {
        let path = subtitles.join(name);
        gz_write(&path, text.as_bytes());
        let whole = std::fs::read(&path).expect("the file");
        std::fs::write(&path, &whole[..whole.len() - 9]).expect("a file");
    };
    cut("ru.part.gz", &(russian.clone() + &"А-а!\n".repeat(4)));
    cut("en.part.gz", &(english + &"It's\n".repeat(4)));
    let table = sources.folder.join("short.json");
    let short_arguments = |leipzig: &Path, messages: &Path| -> Vec<std::ffi::OsString> {
        ["--leipzig".into(), leipzig.into(), "--messages".into(), messages.into(), "--members".into(), members.clone().into(), "--later-members".into(), later.clone().into(), "--subtitles".into(), subtitles.clone().into(), "--out".into(), table.clone().into()].to_vec()
    };
    let run_short = |arguments: &[std::ffi::OsString]| tool("short", &arguments.iter().map(std::ffi::OsString::as_os_str).collect::<Vec<_>>());
    let output = run_short(&short_arguments(&leipzig, &short_messages));
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let short: ShortTable = serde_json::from_slice(&std::fs::read(&table).expect("a table")).expect("json");
    assert_eq!(short.cyrillic, BTreeMap::from([("да".to_owned(), 17), ("шт".to_owned(), 9)]));
    assert_eq!((short.small_cyrillic, short.title_cyrillic), (BTreeMap::from([("да".to_owned(), 10)]), BTreeMap::from([("да".to_owned(), 5)])));
    assert_eq!(short.after_cyrillic, BTreeMap::from([("git".to_owned(), 210), ("if".to_owned(), 5), ("ptr".to_owned(), 100), ("ёж".to_owned(), 10), ("ру".to_owned(), 6), ("шт".to_owned(), 5)]));
    assert_eq!(short.latin_follows, BTreeMap::from([("зови".to_owned(), 995), ("пять".to_owned(), 5)]));
    assert_eq!(short.alone_cyrillic, BTreeMap::from([("а-а".to_owned(), 5), ("ну".to_owned(), 5)]));
    assert_eq!(short.alone_latin, BTreeMap::from([("it's".to_owned(), 5), ("ok".to_owned(), 5)]));
    assert!(!run_short(&short_arguments(&leipzig, Path::new("/nonexistent"))).status.success());
    std::fs::write(inner.join("ru-words.txt"), "1\tда\tmany\n").expect("a file");
    assert!(!run_short(&short_arguments(&leipzig, &short_messages)).status.success());
    assert!(!run_short(&short_arguments(Path::new("/nonexistent"), &short_messages)).status.success());
    gz_write(&short_messages.join("so-train.jsonl.gz"), b"{\"text\": \"no question\"}\n");
    std::fs::write(inner.join("ru-words.txt"), "1\tда\t10\n").expect("a file");
    assert!(!run_short(&short_arguments(&leipzig, &short_messages)).status.success());
    let bad_members = sources.folder.join("bad-members-short.jsonl.gz");
    gz_write(&bad_members, b"{}\n");
    let output = tool("short", &["--leipzig".as_ref(), leipzig.as_os_str(), "--messages".as_ref(), short_messages.as_os_str(), "--members".as_ref(), bad_members.as_os_str(), "--subtitles".as_ref(), subtitles.as_os_str(), "--out".as_ref(), table.as_os_str()]);
    assert!(!output.status.success());
    std::fs::remove_file(subtitles.join("en.part.gz")).expect("the file goes");
    assert!(!run_short(&short_arguments(&leipzig, &short_messages)).status.success());
    assert!(!tool("terms", &["--messages".as_ref(), "/nonexistent".as_ref(), "--out".as_ref(), table.as_os_str()]).status.success());
    assert!(!tool("short", &[]).status.success());
}

/// The short-token table as `ks-train short` writes it.
#[derive(serde::Deserialize)]
struct ShortTable {
    after_cyrillic: BTreeMap<String, i64>,
    alone_cyrillic: BTreeMap<String, i64>,
    alone_latin: BTreeMap<String, i64>,
    cyrillic: BTreeMap<String, i64>,
    latin_follows: BTreeMap<String, i64>,
    small_cyrillic: BTreeMap<String, i64>,
    title_cyrillic: BTreeMap<String, i64>,
}

/// How many messages `ks-train select` wrote to each part.
#[derive(serde::Deserialize)]
struct SelectSummary {
    messages: SelectedCounts,
}

#[derive(serde::Deserialize)]
struct SelectedCounts {
    train: i64,
    dev: i64,
}

#[test]
fn a_class_selects_its_messages() {
    let sources = &*SOURCES;
    let messages = sources.out.join("so-train.jsonl.gz");
    let out = sources.folder.join("selected");
    let mut found = 0;
    for class in ["opening-short", "slippable", "formula", "resume", "cyrletter-russian", "quote-opener", "variable", "dotted", "dotted-latin", "dotted-russian", "alnum-latin", "alnum-russian", "cyrletter-latin", "letter-latin", "letter-russian", "letter-sign", "dash", "digitdot", "digitdot-letter", "capitals", "serial-latin", "serial-russian"] {
        let output = tool("select", &["--messages".as_ref(), messages.as_os_str(), "--class".as_ref(), class.as_ref(), "--development-share".as_ref(), "0.5".as_ref(), "--out".as_ref(), out.as_os_str()]);
        assert!(output.status.success(), "{class}: {}", String::from_utf8_lossy(&output.stderr));
        let said: Value = serde_json::from_slice(&output.stdout).expect("json");
        found += said["messages"]["train"].as_i64().expect("a count") + said["messages"]["dev"].as_i64().expect("a count");
    }
    assert!(found > 0);
    let unknown = tool("select", &["--messages".as_ref(), messages.as_os_str(), "--class".as_ref(), "unheard of".as_ref(), "--development-share".as_ref(), "0.5".as_ref(), "--out".as_ref(), out.as_os_str()]);
    assert!(!unknown.status.success());
    assert!(!tool("select", &["--messages".as_ref(), messages.as_os_str(), "--development-share".as_ref(), "0.5".as_ref(), "--out".as_ref(), out.as_os_str()]).status.success());
    assert!(!tool("select", &["--messages".as_ref(), messages.as_os_str(), "--class".as_ref(), "dash".as_ref(), "--out".as_ref(), out.as_os_str()]).status.success());
    assert!(!tool("select", &["--messages".as_ref(), messages.as_os_str(), "--class".as_ref(), "dash".as_ref(), "--development-share".as_ref(), "many".as_ref(), "--out".as_ref(), out.as_os_str()]).status.success());
    // Lines of a class that say what its neighbours do not.
    let lines = [
        "только два",
        "слово é тут",
        "слово ч тут",
        "сайт ya.ru и нф.ру тут",
        "формула x 5 тут",
        "формула x = тут",
        "модель x86 и ч86 тут",
    ];
    let own = sources.folder.join("own-classes.jsonl.gz");
    let rows: Vec<String> = lines.iter().enumerate().map(|(index, text)| json!({"qid": index, "text": text}).to_string()).collect();
    gz_write(&own, (rows.join("\n") + "\n").as_bytes());
    for class in ["resume", "variable", "cyrletter-latin", "dotted-russian", "alnum-russian", "formula"] {
        let output = tool("select", &["--messages".as_ref(), own.as_os_str(), "--class".as_ref(), class.as_ref(), "--development-share".as_ref(), "1.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "own".as_ref()]);
        assert!(output.status.success(), "{class}: {}", String::from_utf8_lossy(&output.stderr));
    }
    // The class of the common-reading head reads the packaged tables and the lexicon: a Russian token after a word, an
    // English one typed as meant, neither first in a message nor a word of the lexicon (`вы`, the keys of `ds`).
    let common = sources.folder.join("common.jsonl.gz");
    gz_write(&common, "{\"qid\": 1, \"text\": \"сайт майл ру тут\"}\n{\"qid\": 2, \"text\": \"and then he left\"}\n{\"qid\": 3, \"text\": \"ру в начале\"}\n{\"qid\": 4, \"text\": \"а вы тут\"}\n".as_bytes());
    let output = tool("select", &["--messages".as_ref(), common.as_os_str(), "--class".as_ref(), "common".as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "common".as_ref()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let said: SelectSummary = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!((said.messages.train, said.messages.dev), (2, 0));
    // The class of the messages that open with such a token, which a capture types under a line of text: `ру в начале`
    // alone.
    let output = tool("select", &["--messages".as_ref(), common.as_os_str(), "--class".as_ref(), "common-opening".as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "opening".as_ref()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let said: SelectSummary = ks_text::json::loads(&output.stdout).expect("json");
    assert_eq!((said.messages.train, said.messages.dev), (1, 0));
    // A Russian unit on `б` or `ю` is of the letters-and-digits class: its last letter, a sign in the English layout, is
    // set aside as the engine sets it aside, and what is left reads as letters and digits both ways.
    let units = sources.folder.join("units.jsonl.gz");
    gz_write(&units, "{\"qid\": 1, \"text\": \"нужен диск на 2тб тут\"}\n{\"qid\": 2, \"text\": \"просто слова тут\"}\n".as_bytes());
    let output = tool("select", &["--messages".as_ref(), units.as_os_str(), "--class".as_ref(), "alnum-russian".as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "units".as_ref()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let said: SelectSummary = ks_text::json::loads(&output.stdout).expect("json");
    assert_eq!((said.messages.train, said.messages.dev), (1, 0));
    let no_tables = trainer().arg("select").arg("--tree").arg(sources.folder.join("no-tree")).args(["--class", "common", "--development-share", "0.0"]).arg("--messages").arg(&common).arg("--out").arg(&out).output().expect("the trainer starts");
    assert!(!no_tables.status.success());
    // The classes of the single-letter head: a letter after a Latin word with a sign behind it or after a letter alone, as a
    // name (`b` of `int a, b`) or as a Russian word (`и` of `x, y и z`, whose letters are names too), and a Russian word of
    // two letters with a sign of the English layout under the second (`их`), not under the first (`бы`). A letter alone after
    // a word is no such token (`docker и`), and neither is one after a Russian word.
    let letters = sources.folder.join("letters.jsonl.gz");
    gz_write(&letters, "{\"qid\": 1, \"text\": \"метод int a, b тут\"}\n{\"qid\": 2, \"text\": \"точки x, y и z тут\"}\n{\"qid\": 3, \"text\": \"docker их там\"}\n{\"qid\": 4, \"text\": \"слово их там\"}\n{\"qid\": 5, \"text\": \"docker и дом\"}\n{\"qid\": 6, \"text\": \"docker дом\"}\n{\"qid\": 7, \"text\": \"docker is тут\"}\n{\"qid\": 8, \"text\": \"docker бы там\"}\n".as_bytes());
    for (class, count) in [("letter-latin", 2), ("letter-russian", 1), ("letter-sign", 1)] {
        let output = tool("select", &["--messages".as_ref(), letters.as_os_str(), "--class".as_ref(), class.as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), class.as_ref()]);
        assert!(output.status.success(), "{class}: {}", String::from_utf8_lossy(&output.stderr));
        let said: SelectSummary = ks_text::json::loads(&output.stdout).expect("json");
        assert_eq!((said.messages.train, said.messages.dev), (count, 0), "{class}");
    }
    // Names and units joined to a number by a hyphen, words with a slash between them, by their letters; and capitals with a
    // letter whose key types a sign, which the upper-case head is asked about as typed in Russian letters.
    let joined = sources.folder.join("joined.jsonl.gz");
    gz_write(&joined, "{\"qid\": 1, \"text\": \"поставки С-300, потом\"}\n{\"qid\": 2, \"text\": \"файл в utf-8 тут\"}\n{\"qid\": 3, \"text\": \"едем 90 км/ч тут\"}\n{\"qid\": 4, \"text\": \"кто-то из ФСБ тут\"}\n{\"qid\": 5, \"text\": \"купил 5 шт, утром\"}\n{\"qid\": 6, \"text\": \"живу в Уфе давно\"}\n{\"qid\": 7, \"text\": \"открыл pr утром\"}\n{\"qid\": 8, \"text\": \"docker шт тут, он уже не был там\"}\n{\"qid\": 9, \"text\": \"всё — шт тут, а не in\"}\n{\"qid\": 10, \"text\": \"открыл PR утром\"}\n".as_bytes());
    for (class, count) in [("serial-russian", 2), ("serial-latin", 1), ("capitals", 2), ("clipped-russian", 2), ("clipped-latin", 2)] {
        let output = tool("select", &["--messages".as_ref(), joined.as_os_str(), "--class".as_ref(), class.as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), class.as_ref()]);
        assert!(output.status.success(), "{class}: {}", String::from_utf8_lossy(&output.stderr));
        let said: SelectSummary = ks_text::json::loads(&output.stdout).expect("json");
        assert_eq!((said.messages.train, said.messages.dev), (count, 0), "{class}");
    }
    // The digit-dot class: digits with one dot or comma after a Russian word, or with more of them between digits (a
    // version, an address, a numbered point); two signs side by side and a sign before the digits are no number.
    let numbers = sources.folder.join("numbers.jsonl.gz");
    let lines = ["пункт 2. тут", "версии 5.2 тут", "версии 1.5.3 тут", "адрес 192.168.1.1 тут", "пункт 1.2. тут", "версии 1..2 тут", "версии .5 тут", "это 1.5.3"];
    let rows: Vec<String> = lines.iter().enumerate().map(|(index, text)| format!("{{\"qid\": {index}, \"text\": \"{text}\"}}")).collect();
    gz_write(&numbers, (rows.join("\n") + "\n").as_bytes());
    let output = tool("select", &["--messages".as_ref(), numbers.as_os_str(), "--class".as_ref(), "digitdot".as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "numbers".as_ref()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let said: SelectSummary = ks_text::json::loads(&output.stdout).expect("json");
    assert_eq!((said.messages.train, said.messages.dev), (6, 0));
    // With a list of the questions allowed, and with some of them left out.
    let list = sources.folder.join("allowed.txt.xz");
    let mut encoder = xz2::write::XzEncoder::new(Vec::new(), 1);
    encoder.write_all(b"# questions\n100\n101\tnote\n102\n").expect("in memory");
    std::fs::write(&list, encoder.finish().expect("in memory")).expect("a file");
    let members = sources.folder.join("members.jsonl.gz");
    gz_write(&members, b"{\"question\": 100}\n");
    let output = tool(
        "select",
        &["--messages".as_ref(), messages.as_os_str(), "--class".as_ref(), "opening-short".as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "x".as_ref(), "--only-ids".as_ref(), list.as_os_str(), "--members".as_ref(), members.as_os_str()],
    );
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn whose_text_a_capture_holds_is_written_next_to_it() {
    let sources = &*SOURCES;
    let folder = sources.folder.join("attribution");
    std::fs::create_dir_all(&folder).expect("a folder");
    let manifest = folder.join("manifest.json");
    let common = |messages: &str| json!({"messages": messages, "seed": "s", "kinds": ["comment", "title", "prose", "tatoeba", "taiga"], "count": 10, "russian_share": 1.0});
    let mut with_code = common("so-train.jsonl.gz");
    with_code["code"] = json!("code-train.txt.gz");
    with_code["prefix_rate"] = json!(1.0);
    let mut above = common("so-train.jsonl.gz");
    above["prefix_rate"] = json!(1.0);
    above["lines_above"] = json!({"messages": "tatoeba-train.jsonl.gz", "kinds": ["tatoeba"], "mix": "russian", "seed": "s", "count": 2});
    let mut rare = common("so-train.jsonl.gz");
    rare["prefix_rate"] = json!(1.0);
    rare["code"] = json!("");
    let write = |sources_list: Vec<Value>| std::fs::write(&manifest, serde_json::to_vec(&json!({"sources": sources_list})).expect("json")).expect("a manifest");
    write(vec![json!({"recipe": with_code}), json!({"recipe": above}), json!({"recipe": rare}), json!({"recipe": common("tatoeba-train.jsonl.gz")}), json!({"recipe": common("taiga-train.jsonl.gz")})]);
    let run = || tool("sources", &["--manifest".as_ref(), manifest.as_os_str(), "--messages".as_ref(), sources.out.as_os_str(), "--tatoeba".as_ref(), tatoeba().as_os_str()]);
    let output = run();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(folder.join("so-questions.txt").is_file() && folder.join("tatoeba-authors.tsv.xz").is_file() && folder.join("taiga-sentences.txt").is_file());
    // Without Taiga no list of its sentences is made.
    let _ = std::fs::remove_file(folder.join("taiga-sentences.txt"));
    write(vec![json!({"recipe": common("so-train.jsonl.gz")})]);
    assert!(run().status.success());
    assert!(!folder.join("taiga-sentences.txt").exists());
    // A sentence the detailed export does not hold.
    let few = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tatoeba-few");
    write(vec![json!({"recipe": common("tatoeba-train.jsonl.gz")})]);
    assert!(String::from_utf8_lossy(&tool("sources", &["--manifest".as_ref(), manifest.as_os_str(), "--messages".as_ref(), sources.out.as_os_str(), "--tatoeba".as_ref(), few.as_os_str()]).stderr).contains("missing from the detailed export"));
    let wrong = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tatoeba-bad");
    write(vec![json!({"recipe": common("tatoeba-train.jsonl.gz")})]);
    assert!(!tool("sources", &["--manifest".as_ref(), manifest.as_os_str(), "--messages".as_ref(), sources.out.as_os_str(), "--tatoeba".as_ref(), wrong.as_os_str()]).status.success());
    let empty = sources.folder.join("no-tatoeba");
    assert!(!tool("sources", &["--manifest".as_ref(), manifest.as_os_str(), "--messages".as_ref(), sources.out.as_os_str(), "--tatoeba".as_ref(), empty.as_os_str()]).status.success());
    // What a manifest must hold.
    std::fs::write(&manifest, b"{}").expect("a manifest");
    assert!(!run().status.success());
    write(vec![json!({"recipe": {}})]);
    assert!(!run().status.success());
}

#[test]
fn the_chat_pools_are_made_from_fresh_comments() {
    let sources = &*SOURCES;
    let small = small_tree("devchat-tree", &recipe());
    let folder = sources.folder.join("devchat");
    let comments = folder.join("comments");
    std::fs::create_dir_all(comments.join("posts")).expect("a folder");
    std::fs::write(comments.join("posts/question-of-post.json"), serde_json::to_vec(&json!({"1": 500, "2": "not a number", "x": 3})).expect("json")).expect("a file");
    std::fs::write(comments.join("notes.txt"), b"").expect("a file");
    let mut fresh: Vec<Value> = (0..40).map(|index| json!({"post_id": 1000 + index, "body": format!("свежий комментарий номер {index} тут")})).collect();
    for (post, body) in [
        (json!(7), "abc c def xyz"),
        (json!(7), "abc с дом тут"),
        (json!(7), "abc с abcд тут"),
        (json!("1"), "комментарий строкой про проект"),
        (json!(1), "комментарий строкой про проект"),
        (json!(2), "код с \\ внутри тут"),
        (json!(2), "код a&&b||c тут вот"),
        (json!(3), "c с c слова тут"),
        (json!(3), "ъъъ c ъъъ слова вот"),
        (json!(4), "abc с def и тут"),
        (json!(5), "старый комментарий уже был"),
        (json!(6), "из прошлого набора текст"),
    ] {
        fresh.push(json!({"post_id": post, "body": body}));
    }
    gz_write(&comments.join("comments-1.json.gz"), serde_json::to_vec(&fresh).expect("json").as_slice());
    let dump = folder.join("dump.jsonl.zst");
    zstd(&dump, &[json!({"text_markdown": "старый комментарий уже был", "comments": [{"text": "ещё один старый текст"}], "answers": [{"text_markdown": "старый ответ на вопрос", "comments": [{"text": "старый ответ в комментарии"}]}]})]);
    let earlier = folder.join("earlier.jsonl.gz");
    gz_write(&earlier, format!("{}\n", json!({"text": digest("из прошлого набора текст".as_bytes())})).as_bytes());
    let pin = ks_train::corpus::checksum(&dump).expect("a checksum");
    std::fs::write(small.join("model/context_v3/devchat-test-batches.json"), serde_json::to_vec(&json!({"dump_sha256": pin})).expect("json")).expect("a file");
    let out = folder.join("out");
    let run = |dump: &Path| {
        trainer().arg("devchat-messages").arg("--tree").arg(&small).arg("--comments").arg(&comments).arg("--dump").arg(dump).arg("--out").arg(&out).arg("--earlier").arg(&earlier).output().expect("the trainer starts")
    };
    let output = run(&dump);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let counts: Value = serde_json::from_slice(&output.stdout).expect("json");
    for reason in ["dropped:code", "dropped:dump", "dropped:earlier", "dropped:lookalike"] {
        assert!(counts.get(reason).is_some(), "{reason}: {counts}");
    }
    assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(out.join("receipt.json")).expect("a receipt")).expect("json")["dump_sha256"], json!(ks_train::corpus::checksum(&dump).expect("a checksum")));
    // Made again over what is there.
    assert!(run(&dump).status.success());
    // Another dump, a post that is no post.
    assert!(!run(&sources.so).status.success());
    gz_write(&comments.join("comments-2.json.gz"), serde_json::to_vec(&json!([{"post_id": "no", "body": "текст"}])).expect("json").as_slice());
    assert!(!run(&dump).status.success());
    gz_write(&comments.join("comments-2.json.gz"), serde_json::to_vec(&json!([{"post_id": null, "body": "текст"}])).expect("json").as_slice());
    assert!(!run(&dump).status.success());
    gz_write(&comments.join("comments-2.json.gz"), b"{}");
    assert!(!run(&dump).status.success());
}

#[test]
fn a_command_nobody_knows_says_so() {
    assert!(ks_train::messages::command(&["nothing".to_owned()], &tree(), &ks_lang::Resources::new(tree().join("resources"))).unwrap_err().contains("unknown command"));
    let _ = &SOURCES.taiga;
}

#[test]
fn a_latin_c_beside_a_latin_word_is_no_lookalike() {
    let folder = scratch("devchat-c");
    let (root, comments, out) = (folder.join("root"), folder.join("comments"), folder.join("out"));
    std::fs::create_dir_all(root.join("model/context_v3")).expect("a folder");
    // The receipt names the builder's source by its hash.
    std::os::unix::fs::symlink(tree().join("crates"), root.join("crates")).expect("a link");
    std::fs::create_dir_all(comments.join("posts")).expect("a folder");
    std::fs::write(comments.join("posts/question-of-post.json"), b"{}").expect("a file");
    gz_write(&comments.join("comments-1.json.gz"), serde_json::to_vec(&json!([{"post_id": 1, "body": "работает c docker тут"}, {"post_id": 2, "body": "привет c миром тут"}])).expect("json").as_slice());
    let dump = folder.join("dump.jsonl.zst");
    zstd(&dump, &[json!({"text_markdown": "старый текст"})]);
    let pin = ks_train::corpus::checksum(&dump).expect("a checksum");
    std::fs::write(root.join("model/context_v3/devchat-test-batches.json"), serde_json::to_vec(&json!({"dump_sha256": pin})).expect("json")).expect("a file");
    let counts = ks_train::messages::build_devchat(&root, &comments, &dump, &out, &[]).expect("the pools");
    assert_eq!(counts["dropped:lookalike"].as_i64(), Some(1), "{counts}");
}

/// A folder of Leipzig corpora: one unpacked into a folder of its own, one straight into its `x-` folder.
fn leipzig_folder(name: &str, words: [&str; 2], sentences: [&str; 2]) -> PathBuf {
    let leipzig = SOURCES.folder.join(name);
    let nested = leipzig.join("x-a/a");
    std::fs::create_dir_all(&nested).expect("a folder");
    std::fs::create_dir_all(leipzig.join("x-b")).expect("a folder");
    std::fs::create_dir_all(leipzig.join("other")).expect("a folder");
    std::fs::write(nested.join("a-words.txt"), words[0]).expect("a file");
    std::fs::write(leipzig.join("x-b/b-words.txt"), words[1]).expect("a file");
    std::fs::write(nested.join("a-sentences.txt"), sentences[0]).expect("a file");
    std::fs::write(leipzig.join("x-b/b-sentences.txt"), sentences[1]).expect("a file");
    std::fs::write(leipzig.join("x-b/notes.txt"), "").expect("a file");
    leipzig
}

#[test]
fn the_table_of_capitals_counts_each_source_apart() {
    use ks_train::messages::{CapitalsRequest, build_capitals};
    let sources = &*SOURCES;
    let leipzig = leipzig_folder("capitals-leipzig", ["1\tUSD\t7\n2\tСША\t9\n3\tusd\t100\n4\tНЕ\t1\n5\tU2\t9\n6\tΑΒΓ\t9\n7\tWINDOWS\t9\nкороткая\n", "1\tUSD\t3\n2\tНЕ\t1\n"], ["", ""]);
    let messages = sources.folder.join("capitals-messages");
    std::fs::create_dir_all(&messages).expect("a folder");
    gz_write(&messages.join("so-train.jsonl.gz"), "{\"qid\": 1, \"text\": \"курс USD и (США), API API.\"}\n{\"qid\": 2, \"text\": \"API SQL\"}\n".as_bytes());
    let members = sources.folder.join("capitals-members.jsonl.gz");
    gz_write(&members, b"{\"question\": 2}\n");
    let list = sources.folder.join("capitals-iso.xml");
    std::fs::write(&list, "<ISO_4217 Pblshd=\"2026-01-01\"><CcyNtry><Ccy>USD</Ccy></CcyNtry><CcyNtry><Ccy>KZT</Ccy></CcyNtry><CcyNtry><Ccy>USD</Ccy></CcyNtry></ISO_4217>").expect("a file");
    let root = scratch("capitals-root");
    let lexicon = root.join("model/intent_v1/sources");
    std::fs::create_dir_all(&lexicon).expect("a folder");
    std::fs::write(lexicon.join("ru_RU.lm"), "\\data\\\nngram 1=4\n\n\\1-grams:\n-1.0\tСССР\n-1.0\tСША\t-0.1\n-1.0\tслово\n-1.0\tА\n-1.0\tUSA\n\n\\2-grams:\n-1.0\tСША СССР\n\\end\\\n").expect("a file");
    let pinned = digest(&std::fs::read(&list).expect("the list"));
    let members = [members];
    let documents = sources.folder.join("capitals-documents.json");
    let source = r#"{"origin": "pages", "license": "ODC-By 1.0", "parts_sha256": {"one": "00"}, "documents": 10, "scope": "as spelled"}"#;
    std::fs::write(&documents, format!(r#"{{"source": {source}, "counts": {{"ПВ": 7, "Шу": 3, "GD": 1}}}}"#)).expect("a file");
    let request = CapitalsRequest { root: &root, leipzig: &leipzig, messages: &messages, members: &members, iso4217: &list, iso4217_sha256: &pinned, documents: &documents, minimum: 2 };
    let table = build_capitals(&request).expect("a table");
    let counted = |pairs: &[(&str, i64)]| pairs.iter().map(|&(token, count)| (token.to_owned(), count)).collect::<BTreeMap<String, i64>>();
    assert_eq!(table.web_latin, counted(&[("USD", 10)]));
    assert_eq!(table.web_cyrillic, counted(&[("НЕ", 2), ("США", 9)]));
    assert_eq!(table.technical_latin, counted(&[("API", 2)]));
    assert_eq!(table.technical_cyrillic, counted(&[]));
    assert_eq!(table.iso4217, ["KZT", "USD"]);
    assert_eq!(table.lexicon_capitals, ["СССР", "США"]);
    assert_eq!((table.documents, table.sources.documents.documents), (counted(&[("ПВ", 7), ("Шу", 3)]), 10));
    assert_eq!(table.sources.iso4217.published, "2026-01-01");
    assert_eq!((table.sources.technical.questions_left_out, table.sources.web.word_lists_sha256.len()), (1, 2));
    assert!(table.scope.contains("under 2 is cut"));
    // The command writes the table as it writes the others, the table of two capitals at a word's start beside it, and says
    // how many tokens each section holds.
    let (written, double) = (sources.folder.join("capitals-written.json"), sources.folder.join("capitals-double.json"));
    let counts = ks_train::messages::write_capitals(&request, &written, &double).expect("a table written");
    let expected = ks_train::messages::CapitalsWritten { web_cyrillic: 2, web_latin: 1, technical_cyrillic: 0, technical_latin: 1, iso4217: 2, lexicon_capitals: 2, documents: 2, double_capitals: 0 };
    assert_eq!(counts, expected);
    let text = std::fs::read_to_string(&written).expect("the table");
    assert!(text.ends_with("}\n") && text.contains("\n  \"iso4217\": [\n    \"KZT\",") && text.contains("США"), "{text}");
    let text = std::fs::read_to_string(&double).expect("the table of two capitals");
    assert!(text.ends_with("}\n") && text.contains("\n  \"tokens\": {}") && text.contains("\"minimum_count\": 2"), "{text}");
    // The list is the pinned one, the counts are counts, and the list says when it was published.
    assert!(build_capitals(&CapitalsRequest { documents: &list, ..request }).is_err() && build_capitals(&CapitalsRequest { documents: &root, ..request }).is_err());
    assert!(build_capitals(&CapitalsRequest { iso4217_sha256: "0", ..request }).unwrap_err().contains("differs"));
    let undated = sources.folder.join("capitals-undated.xml");
    std::fs::write(&undated, "<Ccy>USD</Ccy>").expect("a file");
    let undated_digest = digest(&std::fs::read(&undated).expect("the list"));
    assert!(build_capitals(&CapitalsRequest { iso4217: &undated, iso4217_sha256: &undated_digest, ..request }).unwrap_err().contains("publication"));
    let broken = leipzig_folder("capitals-broken", ["1\tUSD\tmany\n", ""], ["", ""]);
    assert!(build_capitals(&CapitalsRequest { leipzig: &broken, ..request }).is_err());
    // The command writes the table and refuses a list other than the pinned one.
    let out = sources.folder.join("capitals.json");
    let mut arguments: Vec<&std::ffi::OsStr> = vec!["--leipzig".as_ref(), leipzig.as_os_str(), "--messages".as_ref(), messages.as_os_str(), "--iso4217".as_ref(), list.as_os_str(), "--documents".as_ref(), documents.as_os_str(), "--out".as_ref(), out.as_os_str()];
    assert!(!tool("capitals", &arguments).status.success(), "no minimum count");
    arguments.push("--minimum-count".as_ref());
    arguments.push("many".as_ref());
    assert!(!tool("capitals", &arguments).status.success());
    arguments.pop();
    arguments.push("2".as_ref());
    let output = tool("capitals", &arguments);
    assert!(String::from_utf8_lossy(&output.stderr).contains("--double-capitals-out is required"), "{}", String::from_utf8_lossy(&output.stderr));
    arguments.push("--double-capitals-out".as_ref());
    arguments.push(double.as_os_str());
    let output = tool("capitals", &arguments);
    assert!(String::from_utf8_lossy(&output.stderr).contains("differs from the pinned one"), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn the_table_of_two_capitals_holds_the_words_prose_writes_so_more_often_than_with_one() {
    use ks_train::messages::{WrittenCounts, build_double_capitals};
    let leipzig = leipzig_folder(
        "double-capitals-leipzig",
        [
            // The second list counts some of the words again: the counts of both are summed.
            "1\tВКонтакте\t7\n2\tВконтакте\t3\n3\tЧТо\t2\n4\tЧто\t50\n5\tCMake\t4\n6\tcmake\t9\n7\tКАк\t1\n8\tXBox\t3\n9\tXbox\t2\n10\tIPad\t2\n11\tIpad\t2\nкороткая\n",
            // Other shapes: capitals throughout, one capital, two letters, a digit, two scripts, a Latin letter beyond
            // ASCII, a third capital.
            "1\tВКонтакте\t1\n2\tXbox\t2\n3\tМВт\t5\n4\tВКО\t9\n5\tВКо1\t9\n6\tВК\t9\n7\tЮMoney\t9\n8\tÉTat\t9\n9\tВКОнтакте\t9\n10\tВко\t9\n",
        ],
        ["", ""],
    );
    let table = build_double_capitals(&leipzig, 2).expect("a table");
    let counted = |written: i64, capitalised: i64| WrittenCounts { written, capitalised };
    // `ЧТо` is written less often than `Что`, `XBox` than `Xbox` over both lists, `КАк` less often than the minimum; `CMake`
    // is weighed against `Cmake`, never written, not against `cmake`, and `IPad` is written as often as `Ipad`.
    let expected: BTreeMap<String, WrittenCounts> =
        [("CMake", counted(4, 0)), ("IPad", counted(2, 2)), ("МВт", counted(5, 0)), ("ВКонтакте", counted(8, 3))].into_iter().map(|(token, counts)| (token.to_owned(), counts)).collect();
    assert_eq!(table.tokens, expected);
    assert_eq!((table.minimum_count, table.sources.web.word_lists_sha256.len()), (2, 2));
    assert!(table.scope.contains("at least 2 times") && table.scope.contains("3 letters or more"), "{}", table.scope);
    assert!(table.sources.web.license.starts_with("CC BY"));
    // A count that is no number fails the reading in which it is read: of a word of the shape, or of the same word with one
    // capital.
    for words in ["1\tВКонтакте\tmany\n", "1\tВКонтакте\t3\n2\tВконтакте\tmany\n"] {
        let broken = leipzig_folder("double-capitals-broken", [words, ""], ["", ""]);
        assert_eq!(build_double_capitals(&broken, 2).err().as_deref(), Some("a count"), "{words}");
    }
    assert!(build_double_capitals(&SOURCES.folder.join("nonexistent"), 2).is_err());
}

/// A message `select` wrote: the fields a Leipzig sentence is given.
#[derive(serde::Deserialize)]
struct Selected {
    qid: i64,
    mix: String,
    text: String,
}

#[test]
fn a_name_or_a_unit_apart_from_its_number_is_counted_and_joined() {
    let read = |texts: &[&str]| {
        let mut apart = Apart::default();
        for text in texts {
            apart.add(text);
        }
        apart
    };
    let keys = |texts: &[&str]| -> Vec<String> { read(texts).table().into_iter().flatten().filter(|(_, count)| *count > 0).map(|(key, _)| key).collect() };
    for (text, found) in [
        ("самолёт Ту-144 взлетел", &["ту#"][..]),
        ("ему исполнилось 20-ти лет", &["#ти"]),
        ("дом 5, кв. 17", &["кв#"]),
        ("(рост 172 см)", &["#см"]),
        ("карта GTX 1050 и 16 GB памяти", &["#gb", "gtx#"]),
        // A Russian word before a number is no name of it, nor a word or a number of another shape.
        ("до 5 вечера в мае 2017", &["#вечера"]),
        ("кто-то купил 007 штук, 12345 штук и 5 ш", &[]),
        ("купил x-5 и тв 5-", &[]),
        // The end of a longer number, the second of two, and a sign between the word and the number.
        ("заплатил 20 000 руб и 5 10 шт", &[]),
        ("всего 172, см выше, и кв. (17)", &[]),
        // Joined, it would be longer than a token of the class.
        ("длина 1234 метров", &[]),
        ("кв.", &[]),
        ("«»", &[]),
    ] {
        assert_eq!(keys(&[text]), found, "{text}");
    }
    // A word by a number in fewer than one of three of its places is no unit, however often it is there; a hyphen needs none.
    assert_eq!(keys(&["купил 5 на сдачу", "на столе", "на полу", "на крыше"]), [""; 0]);
    assert_eq!(keys(&["купил Ту-5", "ту самую", "ту же", "ту ещё"]), ["ту#"]);
    let apart = read(&["самолёт Ту-144 взлетел", "дом 5, (кв. 17)", "рост 172 см", "на 5 см", "в 5 на"]);
    assert_eq!(apart.joined("самолёт Ту-144 взлетел").as_deref(), Some("самолёт Ту144 взлетел"));
    assert_eq!(apart.joined("вот (кв. 17), рост 172 см.").as_deref(), Some("вот (кв17), рост 172см."));
    assert_eq!(apart.joined("самолёт взлетел").as_deref(), None);
    // A unit of many sentences is taught by a part of them, the same one every time.
    let many: Vec<String> = (0..600).map(|number| format!("доска {} мм номер {number}", number % 90 + 10)).collect();
    let apart = read(&many.iter().map(String::as_str).collect::<Vec<_>>());
    let taken = many.iter().filter(|text| apart.joined(text).is_some()).count();
    assert!((30..=90).contains(&taken), "{taken}");
}

#[test]
fn the_sentences_of_names_and_units_are_selected_with_them_joined() {
    let sentences = ["1\tВидели самолёт Ту-144 вчера\n2\tУ меня карта GTX 1050 дома\n3\tПросто хороший день сегодня\n4\tКарта GTX 1050 и рост 172 см\n", ""];
    let leipzig = leipzig_folder("apart-sentences", ["", ""], sentences);
    let out = SOURCES.folder.join("apart-selected");
    let select = |class: &str, source: &str, from: &Path| {
        tool("select", &[source.as_ref(), from.as_os_str(), "--class".as_ref(), class.as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "leipzig".as_ref()])
    };
    for (class, wanted) in [("alnum-apart-russian", &["Видели самолёт Ту144 вчера"][..]), ("alnum-apart-latin", &["У меня карта GTX1050 дома", "Карта GTX1050 и рост 172см"])] {
        let output = select(class, "--leipzig", &leipzig);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let rows: Vec<Selected> = gz_lines(&out.join(format!("leipzig-{class}-train.jsonl.gz"))).iter().map(|line| ks_text::json::loads(line).expect("a message")).collect();
        assert_eq!(rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), wanted, "{class}");
    }
    // Only general text is read for them.
    assert!(!select("alnum-apart-latin", "--messages", &SOURCES.out.join("so-train.jsonl.gz")).status.success());
    assert!(!select("alnum-apart-latin", "--leipzig", Path::new("/nonexistent")).status.success());
}

#[test]
fn the_sentences_of_the_leipzig_corpora_are_selected_as_messages() {
    let leipzig = leipzig_folder(
        "capitals-sentences",
        ["", ""],
        [
            "1\tКурс USD вырос сегодня утром\n2\tбез заглавных тут вообще\nnot a number\tтекст тут такой\nbad\n3\tIn English USD here\n4\tВ США ввели санкции вчера\n5\tКурс 100€ USD вырос утром\n6\tСегодня утром ФСБ задержала его\n7\tцена price USD выросла утром\n",
            "1\tГЫВ опять растёт тут\n2\tкороткая\n3\tтут ФСБ и всё\n",
        ],
    );
    let out = SOURCES.folder.join("capitals-selected");
    let output = tool("select", &["--leipzig".as_ref(), leipzig.as_os_str(), "--class".as_ref(), "capitals".as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str(), "--prefix".as_ref(), "leipzig".as_ref()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let rows: Vec<Selected> = gz_lines(&out.join("leipzig-capitals-train.jsonl.gz")).iter().map(|line| ks_text::json::loads(line).expect("a message")).collect();
    let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
    assert_eq!(texts, ["Курс USD вырос сегодня утром", "В США ввели санкции вчера", "Сегодня утром ФСБ задержала его", "ГЫВ опять растёт тут", "тут ФСБ и всё"]);
    assert_eq!((rows[3].qid, rows[0].mix.as_str()), (10_000_001, "mixed"));
    assert!(!tool("select", &["--leipzig".as_ref(), "/nonexistent".as_ref(), "--class".as_ref(), "capitals".as_ref(), "--development-share".as_ref(), "0.0".as_ref(), "--out".as_ref(), out.as_os_str()]).status.success());
}

#[test]
fn a_rare_abbreviation_is_taken_as_often_as_a_common_one() {
    let folder = scratch("messages-spread");
    let (from, out) = (folder.join("capitals.jsonl.gz"), folder.join("spread.jsonl.gz"));
    // Six messages of `США`, one of them with `ФСБ`, and one of `СГПУ`; a token in small letters is none.
    let texts = ["в США жарко", "США и Куба", "уехал в США", "(США) снова", "сам США", "ФСБ и США", "студент СГПУ", "без сокращений"];
    let lines: Vec<String> = texts.iter().enumerate().map(|(index, text)| format!("{{\"qid\":{index},\"text\":\"{text}\"}}\n")).collect();
    gz_write(&from, lines.concat().as_bytes());
    let spread = |most: &str, out: &Path| tool("spread", &["--messages".as_ref(), from.as_os_str(), "--most".as_ref(), most.as_ref(), "--out".as_ref(), out.as_os_str()]);
    let output = spread("2", &out);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let taken = gz_lines(&out).join("\n");
    // Two messages of `США` at least, and a third only for the token beside it; both rare ones whatever their place.
    assert!((2..=3).contains(&taken.matches("США").count()) && taken.contains("ФСБ") && taken.contains("СГПУ") && !taken.contains("без"), "{taken}");
    let told = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(told.contains("\"messages\": 8") && told.contains("\"tokens\": 3"), "{told}");
    assert!(!spread("many", &out).status.success() && !spread("2", Path::new("/nonexistent/out")).status.success());
    // The same of the tokens of two or three letters that are no common word, of one alphabet or the other.
    let clipped = folder.join("clipped.jsonl.gz");
    let texts = ["купил 5 шт сразу", "ещё 7 шт сразу", "и 8 шт сразу", "живу в Уфе давно", "открыл pr утром", "это не всё"];
    let lines: Vec<String> = texts.iter().enumerate().map(|(index, text)| format!("{{\"qid\":{index},\"text\":\"{text}\"}}\n")).collect();
    gz_write(&clipped, lines.concat().as_bytes());
    let of = |class: &str| tool("spread", &["--messages".as_ref(), clipped.as_os_str(), "--most".as_ref(), "1".as_ref(), "--class".as_ref(), class.as_ref(), "--out".as_ref(), out.as_os_str()]);
    for (class, kept, taken) in [("clipped-russian", "Уфе", 2), ("clipped-latin", "pr", 1)] {
        assert!(of(class).status.success(), "{class}");
        let written = gz_lines(&out);
        assert!(written.len() == taken && written.iter().any(|line| line.contains(kept)), "{class}: {written:?}");
    }
    assert!(of("capitals").status.success() && !of("serial-latin").status.success());
}
