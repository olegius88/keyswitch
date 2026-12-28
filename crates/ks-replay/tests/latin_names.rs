//! A Latin name in a Russian sentence with the change of layout forgotten: `собери через гзч` for `upx`, alone or with signs
//! (`это ГИб` for `UB,`). Until cycle v113 the model left such a name or only suggested it wherever texts write it less than the
//! commonest terms, and a rule refused every reading with a comma or a full stop at its end, whatever the model said. What a
//! person types beside it, a Russian word cut short, one ended by the key of a comma of the other layout, a name spelt in
//! Russian letters and a number with a unit, stays as typed. Names of two and three letters (`qr`, `gcc`) are a list of their
//! own: nearly every such pair of keys is a letter from some Russian word, and until that cycle less than half of them came back.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CONTEXT_POLICY, DETECTION_CONTEXT_READ_FIELD};
use ks_replay::harness::{Bundle, CaretReader, KEYS, Session};
use ks_text::layouts::LayoutPair;

/// The words before a name, typed in the Russian layout as meant.
const OPENINGS: [&str; 6] = ["собери это через", "открой файл в", "вопрос был про", "поставь сначала", "разобрался с", "сегодня смотрел"];
const NAMES: [&str; 20] = [
    "tqdm", "vcpkg", "KMP", "djvu", "pdb", "C#", "F#", "UB,", "DI.", "VS,", "PL/SQL", "vcpkg,", "sqlite.", "next.js,", "[test", "argv[0]", "A[N]", "<meta", "map<int", "wpf",
];
/// Russian words cut short or ended by the key of a comma or a full stop of the English layout, names spelt in Russian letters,
/// and numbers with a unit.
const KEPT: [&str; 18] = ["теб", "докум", "ещеб", "приветю", "тожеб", "напис", "пров", "жет", "митап", "чатгпт", "нетфликс", "гуглдок", "20 м2", "5 шт", "10кг", "2х", "нужноб", "т.е."];
/// How many of the 120 names come back at least: 112 did when the head was fitted, and 20 before it.
const LEAST_GIVEN_BACK: usize = 100;

/// Names of two and three letters, and Russian words and abbreviations of as few, most of them of keys that type a Latin name.
const SHORT_NAMES: [&str; 30] = [
    "qr", "ip", "os", "js", "pr", "ui", "id", "mv", "cp", "vm", "as", "an", "py", "cs", "ws", "pm", "gcc", "usb", "pdf", "api", "ssl", "sms", "vpn", "gpt", "len", "ref", "rtf", "pre", "ptr", "eth",
];
const SHORT_KEPT: [&str; 24] =
    ["шью", "ух", "эх", "ой", "ну", "вы", "мы", "ту", "те", "жкх", "рф", "фсб", "мчс", "зп", "пк", "чп", "оз", "ооо", "сша", "егэ", "вуз", "гост", "мкад", "зож"];
/// How many of the 180 short names come back at least: 113 did when the head was fitted, and 78 before it.
const LEAST_SHORT_GIVEN_BACK: usize = 110;

/// Names of a letter and a number beside words people name such things with. The head of letters and digits had learned them in
/// messages of developers alone until cycle v120, which hold hardly any phones.
const NUMBERED_NAMES: [(&str, &str); 14] = [
    ("обнови страницу клавишей", "F5"), ("нажми", "F12"), ("купил себе телефон", "A54"), ("поменял старый телефон на", "S23"), ("обнови до версии", "v2"), ("новый процессор", "M1"), ("витамин", "B12"),
    ("раньше ездил на", "X5"), ("сохрани в формате", "MP3"), ("разъём", "M2"),
    ("листы формата", "A4"), ("обновил до", "v2"), ("протокол", "v3"), ("саммит", "G20"),
];
/// Rooms, roads, paper, classes and volumes, whose keys are the same names, and names people write with Russian letters.
const NUMBERED_KEPT: [(&str, &str); 17] = [
    ("лекция в", "А12"), ("пара в кабинете", "Б5"), ("едем по трассе", "М4"), ("распечатай на листах", "А4"), ("вылили 10", "м3"), ("живёт в доме", "12А"), ("учится в", "7Б"), ("студент группы", "П11"), ("наш корпус", "К2"),
    ("площадь 35", "м2"), ("рейс из зала", "Г7"), ("место у окна", "Д15"), ("самолёт", "А320"), ("совещание в", "В3"), ("едет ауди", "а6"), ("нужна лампа", "е27"), ("летел на", "ф16"),
];

/// The keys that type `text` in a layout, pressed in whatever layout is on.
fn keys(session: &mut Session, text: &str, meant: usize) {
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[meant] == character).expect("a key of the layout");
        let group = session.backend.group();
        let strings = key.strings();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: key.characters[0].to_string(),
            character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
        session.idle(0.1);
    }
}

/// What the field holds after `opening` typed as meant and `word` with the keys that type it in the layout `meant`, the Russian
/// layout on, each with a space after it.
fn typed(bundle: &mut Bundle, opening: &str, word: &str, meant: usize) -> String {
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_CONTEXT_POLICY, "assist".to_owned(), false).expect("in memory");
    session.core.context_policy.reader = Some(Arc::new(CaretReader { backend: session.backend.clone() }));
    keys(&mut session, &format!("{opening} "), 1);
    keys(&mut session, &format!("{word} "), meant);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

/// The names typed after each opening that did not come back, and the Russian words that did not stay.
fn mistakes(names: &[&str], kept: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut bundle = Bundle::load(None);
    let layouts = LayoutPair::default();
    let (mut left, mut turned) = (Vec::new(), Vec::new());
    for opening in OPENINGS {
        for name in names {
            let shown = typed(&mut bundle, opening, name, 0);
            if shown != format!("{opening} {name} ") {
                left.push(format!("{opening} {name} ({})", layouts.translate(name, "us", "ru").expect("us/ru")));
            }
        }
        for word in kept {
            let shown = typed(&mut bundle, opening, word, 1);
            if shown != format!("{opening} {word} ") {
                turned.push(shown);
            }
        }
    }
    bundle.clean();
    (left, turned)
}

#[test]
fn a_latin_name_typed_in_the_russian_layout_comes_back_and_what_is_russian_stays() {
    let (left, turned) = mistakes(&NAMES, &KEPT);
    assert!(OPENINGS.len() * NAMES.len() - left.len() >= LEAST_GIVEN_BACK, "{} left: {left:?}", left.len());
    assert!(turned.is_empty(), "{turned:?}");
}

#[test]
fn a_latin_name_of_two_or_three_letters_comes_back_too() {
    let (left, turned) = mistakes(&SHORT_NAMES, &SHORT_KEPT);
    assert!(OPENINGS.len() * SHORT_NAMES.len() - left.len() >= LEAST_SHORT_GIVEN_BACK, "{} left: {left:?}", left.len());
    assert!(turned.is_empty(), "{turned:?}");
}

#[test]
fn a_letter_with_a_number_is_a_key_or_a_phone_by_the_words_before_it_and_a_room_or_a_road_by_others() {
    let mut bundle = Bundle::load(None);
    let mut wrong = Vec::new();
    for (phrases, meant) in [(&NUMBERED_NAMES[..], 0), (&NUMBERED_KEPT[..], 1)] {
        for (opening, name) in phrases {
            let shown = typed(&mut bundle, opening, name, meant);
            if shown != format!("{opening} {name} ") {
                wrong.push(shown);
            }
        }
    }
    bundle.clean();
    assert!(wrong.is_empty(), "{wrong:?}");
}
