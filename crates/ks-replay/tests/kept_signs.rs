//! The signs typed where the program put the English layout on: whoever relies on it goes on pressing the keys of the Russian signs,
//! and the comma, the full stop and the question mark after an English word come out as meant. A layout picked by hand, and Enter
//! right after a question mark, are those of a person who knows the layout: there the signs stay.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::{Injection, InputBackend as _, KeyEvent};
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::DETECTION_LAYOUT_BACK;
use ks_config::learning::{LearnedRule, RuleAction};
use ks_replay::harness::{Bundle, PAUSE_KEYCODE, Session, key_for_group};

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;

fn latin(character: char) -> bool {
    character.is_ascii_alphabetic()
}

/// A session where the English layout the program turned on for a word stays on after it, as it does after a word such as `visual` and
/// with the setting that gives the Russian one back turned off.
fn left_on(bundle: &mut Bundle, application: &str, group: i32) -> Session {
    let session = bundle.session(application, group, Vec::new());
    session.core.settings.write(DETECTION_LAYOUT_BACK, false, false).expect("in memory");
    session
}

/// The key of `character` in `layout`, as it comes in the layout that is on.
fn key(session: &Session, character: char, layout: i32) -> KeyEvent {
    let physical = key_for_group(usize::try_from(layout).expect("a layout"), character).expect("a key of the layout");
    let group = session.backend.group();
    let strings = physical.strings();
    KeyEvent {
        pressed: true,
        keycode: physical.keycode,
        key_name: if character == ' ' { "space".to_owned() } else { character.to_string() },
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if physical.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    }
}

/// Types `text` as a person who never switches: every letter by the key of its script, every sign by that of the Russian layout.
fn type_keys(session: &mut Session, text: &str) {
    for character in text.chars() {
        let pressed = key(session, character, if latin(character) { ENGLISH } else { RUSSIAN });
        session.tap(pressed);
    }
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// What stands in the field after `text` typed so from an empty field with the Russian layout on.
fn typed(bundle: &mut Bundle, early: bool, text: &str) -> String {
    let [left, back] = [false, true].map(|back| {
        let mut session = left_on(bundle, "firefox", RUSSIAN);
        session.core.settings.write(DETECTION_LAYOUT_BACK, back, false).expect("in memory");
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_keys(&mut session, text);
        session.idle(1.0);
        let result = shown(&session);
        bundle.give_back(session);
        result
    });
    assert_eq!(left, back, "it comes out the same whether the Russian layout is given back after the word or not");
    left
}

#[test]
fn a_comma_after_an_english_word_comes_back_with_the_next_word() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for text in [
            // A word the switch puts into the English layout while it is typed, and one converted at the comma itself.
            "изучаю docker, потом расскажу ",
            "доступ в LAN, потом расскажу ",
            // The next word is English too, or a number, and so is the one after it.
            "ставлю nodemon, forever, webpack и всё ",
            "работает в Firefox, Chrome, Safari. вот так ",
            // After a number, a bracket and a quote.
            "версия docker 20, но старая ",
            "в скрипте docker(), потом ещё ",
            // A word of one letter waits for the next one.
            "добавить поле sort, а там посмотрим ",
        ] {
            assert_eq!(typed(&mut bundle, early, text), text, "early={early}");
        }
    }
    bundle.clean();
}

/// `typed`, where the signs of `english` go by their keys of the English layout.
fn typed_with(bundle: &mut Bundle, english: &str, text: &str) -> String {
    let mut session = left_on(bundle, "firefox", RUSSIAN);
    for character in text.chars() {
        let pressed = key(&session, character, if latin(character) || english.contains(character) { ENGLISH } else { RUSSIAN });
        session.tap(pressed);
    }
    session.idle(1.0);
    let result = shown(&session);
    bundle.give_back(session);
    result
}

#[test]
fn a_path_from_the_root_keeps_its_first_slash() {
    let mut bundle = Bundle::load(None);
    for text in ["лежит в /usr/share/nginx и всё ", "поле в /etc/passwd для входа ", "логи (/var/log/auth) и вот ", "папка /var/www и всё "] {
        assert_eq!(typed_with(&mut bundle, "/", text), text);
    }
    // A name that begins with a full stop.
    let text = "файл .gitignore и вот ";
    assert_eq!(typed(&mut bundle, true, text), text);
    bundle.clean();
}

/// Arrows, comparisons and brackets come by the keys of the English layout, and the Russian one stays on.
#[test]
fn arrows_and_brackets_typed_in_the_russian_layout() {
    let mut bundle = Bundle::load(None);
    for text in ["Настройки -> Ссылки ", "ключ => значение ", "пустой {} и всё ", "пустой [] и всё ", "проще <= и быстрее "] {
        assert_eq!(typed_with(&mut bundle, "<>{}[]", text), text);
    }
    // Letters that stand alone in Russian text too stay after a Russian word.
    for text in ["вариант Б и всё ", "это ХХ век ", "буква Ю и всё "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    // The Russian layout stays on; and a rule of the person's that keeps the keys as typed stands.
    for (kept, expected) in [(false, "ключ => "), (true, "ключ =Ю ")] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        if kept {
            session.core.learning.add_rule(LearnedRule { action: RuleAction::Keep, ..LearnedRule::new("=Ю", 1, 0) }).expect("a rule");
        }
        for character in "ключ => ".chars() {
            let pressed = key(&session, character, if character == '>' { ENGLISH } else { RUSSIAN });
            session.tap(pressed);
        }
        assert_eq!((shown(&session).as_str(), session.backend.group()), (expected, RUSSIAN));
        session.core.learning.clear().expect("the rules cleared");
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn a_smile_and_a_colon_by_itself_after_an_english_word() {
    let mut bundle = Bundle::load(None);
    for text in ["напишет в Picker :) всем спасибо ", "напишет в Picker ;) всем спасибо ", "напишет в Picker :-) всем ", "удалить docker : вот так "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    // A dollar by itself is no smile.
    assert_eq!(typed_with(&mut bundle, "$", "терминал bash $ и вот "), "терминал bash $ и вот ");
    bundle.clean();
}

/// A comma, a Russian word of one letter and an English word: the question mark on the key of the comma ends no sentence there.
#[test]
fn a_letter_between_english_words_after_a_comma() {
    let mut bundle = Bundle::load(None);
    for text in ["есть в docker, и nginx тоже ", "возвращает null, и string тоже ", "в JSON data, а в других "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

/// A keyboard with no key of its own for the comma in the English layout: the sign stays as it came.
#[test]
fn a_comma_no_key_types_stays_a_question_mark() {
    let mut bundle = Bundle::load(None);
    let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
    type_keys(&mut session, "ставлю docker, ");
    session.backend.set_untyped_letter(Some(','));
    type_keys(&mut session, "nginx ");
    assert_eq!(shown(&session), "ставлю docker? nginx ");
    session.backend.set_untyped_letter(None);
    bundle.give_back(session);
    bundle.clean();
}

/// A number goes on after a comma as a word does.
#[test]
fn a_comma_before_a_number() {
    let mut bundle = Bundle::load(None);
    for text in ["в docker, 20 и вот ", "вызов docker(table, 10, 20) и вот ", "работает в nginx 1.6, docker и вот "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

/// The quote that closes a quotation of several words stays one, whatever word it ends with.
#[test]
fn a_quotation_of_several_words_closes_with_a_quote() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for text in ["пункт \"ускорьте работу CSS\". вот ", "статья \"учим вместе docker\" и всё ", "статья \"учим вместе docker\". вот ", "раздел \"настройка docker\"? вот ", "пишет \"запусти docker...\" и всё "] {
            assert_eq!(typed(&mut bundle, early, text), text, "early={early}");
        }
    }
    bundle.clean();
}

/// A Russian word that waits for the next one does not go with it into keys no text writes.
#[test]
fn a_known_word_does_not_follow_the_next_one() {
    let mut bundle = Bundle::load(None);
    for text in ["чем RDP лучше ", "чем SSH проще "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

#[test]
fn the_other_signs_after_a_word_are_those_of_the_russian_layout() {
    let mut bundle = Bundle::load(None);
    for text in [
        "есть trac, bagzilla. вот так ",
        "это docker или podman: вот так ",
        "это docker или podman; вот так ",
        "это docker или podman? нет ",
        "это docker 100: вот так ",
        "стоит ubuntu 20.04 и вот ",
        "стоит ubuntu 20.04, и вот ",
        "это docker и forever... вот так ",
        "ставлю docker ... вот так ",
        "зову docker(...) вот так ",
        "вот строка \"docker\" и всё ",
        "вот строка \"docker\", а там посмотрим ",
        "меняю output_buffering. вот так ",
    ] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

/// A quotation whose word is put into the English layout at its end alone: the sign that closes it stays a quote.
#[test]
fn a_quoted_word_corrected_at_its_end_keeps_both_quotes() {
    let mut bundle = Bundle::load(None);
    for text in ["вот строка \"docker\" и всё ", "вот строка \"docker\", а там посмотрим "] {
        assert_eq!(typed(&mut bundle, false, text), text);
    }
    // The quote inside the word by its key of the English layout, as the word itself, and the one that closes it by that of the Russian.
    let text = "вот name=\"docker\" и всё ";
    let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
    session.core.settings.set("detection.early_switch", false.into(), false).expect("in memory");
    for (place, character) in text.char_indices() {
        let english = latin(character) || character == '=' || text.find('"') == Some(place);
        let pressed = key(&session, character, if english { ENGLISH } else { RUSSIAN });
        session.tap(pressed);
    }
    session.idle(1.0);
    assert_eq!(shown(&session), text);
    bundle.give_back(session);
    bundle.clean();
}

/// The sign and the space after it pressed together: the space comes while the correction of the word before them still waits for
/// the keys to come up, in the layout that is on until then.
#[test]
fn the_comma_is_remembered_where_the_space_comes_before_the_correction() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_keys(&mut session, "это docker");
        let mut event = |event: KeyEvent| {
            session.advance(0.03);
            session.backend.type_key(&event);
            session.handle(event);
            session.backend.group()
        };
        let group = event(KeyEvent { pressed: false, key_name: "Shift_L".to_owned(), ..KeyEvent::default() });
        let of = |character: char, layout: i32| {
            let physical = key_for_group(1, character).expect("a key of the layout");
            let characters = physical.strings();
            let shown = characters[usize::try_from(layout).expect("a layout")].clone();
            KeyEvent { pressed: true, keycode: physical.keycode, key_name: shown.clone(), character: shown, characters, group: layout, state: if physical.shift { SHIFT_MASK } else { 0 }, ..KeyEvent::default() }
        };
        let comma = of(',', group);
        let space = of(' ', event(comma.clone()));
        event(space.clone());
        event(KeyEvent { pressed: false, ..comma });
        event(KeyEvent { pressed: false, ..space });
        session.idle(1.0);
        type_keys(&mut session, "но это ");
        session.idle(1.0);
        assert_eq!(shown(&session), "это docker, но это ", "early={early}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// No system types signs of two layouts in one correction, and the window of these tests refuses them as they do.
#[test]
fn a_correction_with_signs_of_two_layouts_is_refused() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("firefox", RUSSIAN, "это docker. ".chars().collect());
    let (stop, space) = (key(&session, '.', RUSSIAN), KeyEvent { group: ENGLISH, ..key(&session, ' ', RUSSIAN) });
    let injection = Injection { strokes: &[], target_group: RUSSIAN, boundary: Some(&space), source_group: None, late: &[], trailing: std::slice::from_ref(&stop), kept_tail: 0, erased: None, mode: "undo" };
    assert!(session.backend.inject_correction(injection).is_err());
    assert_eq!(shown(&session), "это docker. ");
    bundle.give_back(session);
    bundle.clean();
}

/// The sign before a name is typed by its key of the English layout, as the name is, while the Russian one is on.
#[test]
fn a_sign_before_an_english_name_goes_with_it() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        // The next word goes the other way, and the model is asked about the name again: about the name alone.
        for (text, by_the_english_keys) in [("значение $docker и вот ", "$"), ("файл #include и вот ", "#"), ("данные в $checkRegUser и дальше ", "$"), ("в переменной $hwid и дальше ", "$")] {
            let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
            session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
            for character in text.chars() {
                let layout = if latin(character) || by_the_english_keys.contains(character) { ENGLISH } else { RUSSIAN };
                let pressed = key(&session, character, layout);
                session.tap(pressed);
            }
            session.idle(1.0);
            assert_eq!(shown(&session), text, "early={early}");
            bundle.give_back(session);
        }
    }
    // The first slash of a path came as a full stop, and the others show which it was; a name after a full stop stays.
    for (keys, expected) in [("/docker/nginx ", "папка /docker/nginx "), ("/docker ", "папка .docker ")] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        type_keys(&mut session, "папка ");
        for character in keys.chars() {
            let pressed = key(&session, character, if character == ' ' { RUSSIAN } else { ENGLISH });
            session.tap(pressed);
        }
        session.idle(1.0);
        assert_eq!(shown(&session), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A word in brackets, the number of an argument and a call that opens with a dollar, by the keys of the English layout.
#[test]
fn a_word_in_brackets_and_an_argument_come_out_as_meant() {
    let mut bundle = Bundle::load(None);
    for (text, by_the_english_keys) in [
        ("вставь [code] и всё ", "[]"),
        ("первый $1 и второй $2 ", "$"),
        ("путь $(npm и дальше ", "$"),
    ] {
        assert_eq!(typed_with(&mut bundle, by_the_english_keys, text), text);
    }
    // A smile, a number after another sign, and a semicolon with a sign after it before a name.
    for text in ["это не работает ;( ", "и так ;) ", "сегодня -5 и ветер ", "смотри (1 и дальше ", "первое ;!docker и всё ", "смотри №1 и дальше "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

/// A Russian word begun with the English layout on and ended by the keys of its signs: the early switch left before them, and there they are
/// letters. A word texts write so ends with the letter.
#[test]
fn the_signs_of_the_layout_a_word_was_begun_in_come_back() {
    let mut bundle = Bundle::load(None);
    for (keys, expected) in [
        ("ghbdtn, ", "привет, "), ("ghbdtn; ", "привет; "), ("ghbdtn... ", "привет... "), ("levf. ", "думаю "), ("rfybajkm. ", "канифолью "), ("cltkf[ ", "сделах "), ("nhfkfkf, ", "тралалаб "), ("ghbdtn,", "привет,"),
    ] {
        let mut session = left_on(&mut bundle, "firefox", ENGLISH);
        for character in keys.chars() {
            let pressed = key(&session, character, ENGLISH);
            session.tap(pressed);
        }
        if !keys.ends_with(' ') {
            enter(&mut session);
        }
        session.idle(1.0);
        assert_eq!(shown(&session).trim_end_matches('\r'), expected, "{keys}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The slash after two names at the end of a message is the full stop of the Russian layout; a folder, a site and a path keep theirs, and
/// so do two names before a space, which a small letter may follow.
#[test]
fn two_names_with_a_slash_end_with_a_full_stop() {
    let mut bundle = Bundle::load(None);
    for (keys, expected) in [
        ("docker/nginx/", "это docker/nginx."), ("docker/nginx/ ", "это docker/nginx/ "), ("/usr/lib/", "это /usr/lib/"), ("src/main/java/", "это src/main/java/"),
        ("site.com/blog/", "это site.com/blog/"),
    ] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        type_keys(&mut session, "это ");
        for character in keys.chars() {
            let pressed = key(&session, character, ENGLISH);
            session.tap(pressed);
        }
        if !keys.ends_with(' ') {
            enter(&mut session);
        }
        session.idle(1.0);
        assert_eq!(shown(&session).trim_end_matches('\r'), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Where no Russian letter stands on the line yet, the comma comes back between names, whatever the next one begins with; in English prose it
/// may be a question mark.
#[test]
fn a_comma_between_names_that_open_a_line_comes_back() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for (text, expected) in [
            ("docker, nginx и redis ", "docker, nginx и redis "),
            ("docker, Firefox тоже ", "docker, Firefox тоже "),
            ("docker, 20 серверов ", "docker, 20 серверов "),
            ("really, docker тоже ", "really? docker тоже "),
        ] {
            assert_eq!(typed(&mut bundle, early, text), expected, "early={early}");
        }
    }
    bundle.clean();
}

/// Where no Russian letter stands on the line yet, a colon, a semicolon, a closing quote, a question mark and the full stops of a version are
/// those of the Russian layout too; the full stop after a word is not taken for one, for a folder in a command ends with the slash of its key.
#[test]
fn signs_no_english_line_ends_a_word_with_come_back_in_any_line() {
    let mut bundle = Bundle::load(None);
    for text in ["docker: вот так ", "docker server; вот так ", "docker LNK2019: вот так ", "\"nginx server\" и всё ", "это docker str1; вот так ",
        "docker? Yes и всё ", "how are you? I am fine и всё ", "python 2.7 не работает ", "Ubuntu 22.04.3 стоит "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

/// A word between two others: one every text writes stays as typed when a waiting letter before it goes to the other layout, and a Latin one a
/// hundred times commoner than its keys, or one both languages write (`exe`, `учу`), stays converted whatever follows.
#[test]
fn a_word_as_meant_is_not_turned_by_its_neighbour() {
    let mut bundle = Bundle::load(None);
    for text in ["IoC в WPF по правилам ", "Оператор if в коде ", "тут if и else вместе ", "рядом с exe лежит файл ", "еще docker и всё "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

/// The key of `ё` is a backtick in the English layout: a word that ends with it after an English one is a Russian word, unless it closes code.
#[test]
fn a_word_that_ends_with_yo_after_an_english_one() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for text in ["в docker ещё раз ", "ставлю docker, ещё раз ", "nginx и всё ", "nginx server и всё ", "nginx server всё ещё тут ", "это docker моё "] {
            assert_eq!(typed(&mut bundle, early, text), text, "early={early}");
        }
    }
    // In capitals the key is typed with Shift, and it is no backtick; two letters that are no word say nothing.
    assert_eq!(typed(&mut bundle, true, "это docker ЕЁ сервер "), "это docker ЕЁ сервер ");
    assert_eq!(typed_with(&mut bundle, "`", "в файле `docker` и дальше "), "в файле `docker` и дальше ");
    // A string of C# is code, not a quotation whose first quote came out `@`.
    for text in ["вставь docker @\"text\" и дальше ", "вставь docker @\"text\"? и дальше "] {
        assert_eq!(typed_with(&mut bundle, "@\"", text), text);
    }
    bundle.clean();
}

/// A word torn by a space goes back to one whose first letter was taken for a Latin one: the word after it, none by itself, tells.
#[test]
fn the_first_letter_of_a_word_torn_by_a_space_goes_back() {
    let mut bundle = Bundle::load(None);
    for text in ["открой следующие ф айлы ", "изменённые ф айлы лежат тут "] {
        assert_eq!(typed(&mut bundle, true, text), text);
    }
    bundle.clean();
}

/// The undo hotkey gives back the comma with the word it came with, and puts back a word whose sign was typed again after it.
#[test]
fn undo_gives_the_comma_back_with_its_word() {
    let mut bundle = Bundle::load(None);
    for (text, corrected, undone) in [
        ("это docker, но ", "это docker, но ", "это docker? yj "),
        ("это docker. ", "это docker. ", "это вщслук. "),
    ] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        type_keys(&mut session, text);
        session.idle(1.0);
        assert_eq!(shown(&session), corrected);
        session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
        session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
        session.idle(1.0);
        assert_eq!(shown(&session), undone);
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn a_price_a_path_and_a_number_of_one_part_stay() {
    let mut bundle = Bundle::load(None);
    // The keys of the English layout, typed after the program put it on: a price, a folder, a fraction alone, an address, a question
    // with a dash or a smile after it, and an at sign that opens what is quoted.
    for (before, keys, expected) in [
        ("это docker ", "20$ ", "это docker 20$ "),
        ("это docker ", "src/main/ ", "это docker src/main/ "),
        ("это docker ", "/usr/lib/ ", "это docker /usr/lib/ "),
        ("диск docker ", "file:/ ", "диск docker file:/ "),
        ("это docker ", "docker/nginx/ ", "это docker docker/nginx/ "),
        ("это docker ", "nginx// ", "это docker nginx// "),
        ("это docker ", "20// ", "это docker 20// "),
        ("это docker ", "server// ", "это docker server// "),
        ("это docker ", "/ ", "это docker / "),
        ("это docker 20 ", "1/2 ", "это docker 20 1/2 "),
        ("это docker ", "a|b ", "это docker a|b "),
        ("открой ", "https:// ", "открой https:// "),
        ("открой docker ", "localhost:8080/ ", "открой docker localhost:8080/ "),
        ("ограничение ", "app=\"@+id\" ", "ограничение app=\"@+id\" "),
        ("это docker", "? - ", "это docker? - "),
        ("это docker", "? :) ", "это docker? :) "),
    ] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        type_keys(&mut session, before);
        for character in keys.chars() {
            let pressed = key(&session, character, ENGLISH);
            session.tap(pressed);
        }
        session.idle(1.0);
        assert_eq!(shown(&session), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The Russian layout of macOS has its signs on other keys than the one for PC: the comma on that of `^`, the full stop on that of
/// `&`, the colon on that of `%` and the semicolon on that of `*`. The rules go by what a sign means there, and a per cent sign after
/// a number is one.
#[test]
fn the_signs_of_the_russian_layout_of_macos_are_known_by_their_meaning() {
    // The question mark alone is on one key in both.
    const SIGNS: [(char, &str, u32); 5] = [(',', "^", 15), ('.', "&", 16), (':', "%", 14), (';', "*", 17), ('?', "?", 61)];
    let mut bundle = Bundle::load(None);
    for (text, expected) in [
        ("это docker, но ", "это docker, но "),
        ("это webpack. вот так ", "это webpack. вот так "),
        ("это docker: вот ", "это docker: вот "),
        ("ставлю nodemon; вот ", "ставлю nodemon; вот "),
        ("это docker 100: вот ", "это docker 100% вот "),
        ("зову docker()? Вот так ", "зову docker()? Вот так "),
    ] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        for character in text.chars() {
            let pressed = match SIGNS.iter().find(|sign| sign.0 == character) {
                Some((_, english, keycode)) => {
                    let (group, strings) = (session.backend.group(), vec![(*english).to_owned(), character.to_string()]);
                    let shown = strings[usize::try_from(group).expect("a layout of the two")].clone();
                    KeyEvent { pressed: true, keycode: *keycode, key_name: character.to_string(), character: shown, characters: strings, group, state: SHIFT_MASK, ..KeyEvent::default() }
                }
                None => key(&session, character, if latin(character) { ENGLISH } else { RUSSIAN }),
            };
            session.tap(pressed);
        }
        session.idle(1.0);
        assert_eq!(shown(&session), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Enter the hook keeps back until the engine has answered it.
fn enter(session: &mut Session) {
    let event = KeyEvent {
        pressed: true,
        keycode: 36,
        key_name: "Return".to_owned(),
        character: "\r".to_owned(),
        characters: vec!["\r".to_owned(), "\r".to_owned()],
        group: session.backend.group(),
        deferred: true,
        ..KeyEvent::default()
    };
    session.handle(event.clone());
    session.handle(KeyEvent { pressed: false, ..event });
    session.idle(0.3);
}

/// The comma waits for its word in the window it was typed in, for as long as text is remembered, and while the program reads the text
/// around at all; and a layout picked by hand before the next word leaves the question mark one.
#[test]
fn a_comma_whose_word_does_not_come_stays_a_question_mark() {
    let mut bundle = Bundle::load(None);
    let disturbances: [(fn(&mut Session), &str); 4] = [
        (|session| session.core.settings.set("detection.context_policy", "off".into(), false).expect("in memory"), "но "),
        (|session| session.idle(60.0), "но "),
        (|session| session.backend.focus(7, "firefox"), "но "),
        (|session| session.backend.set_group(RUSSIAN), "docker "),
    ];
    for (disturb, next) in disturbances {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        type_keys(&mut session, "это docker, ");
        assert_eq!(shown(&session), "это docker? ");
        disturb(&mut session);
        type_keys(&mut session, next);
        session.idle(1.0);
        assert!(shown(&session).starts_with("это docker? "), "{}", shown(&session));
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A question mark alone is one at the end of the message; before a space it is the sign it came as, which stands between words too.
#[test]
fn a_question_mark_alone_is_one_at_the_end() {
    let mut bundle = Bundle::load(None);
    for (at_the_end, expected) in [(true, "это docker ?"), (false, "это docker & ")] {
        let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
        type_keys(&mut session, "это docker ?");
        if at_the_end { enter(&mut session) } else { type_keys(&mut session, " ") }
        session.idle(1.0);
        assert_eq!(shown(&session).trim_end_matches('\r'), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn a_question_mark_stays_before_enter_and_before_a_layout_picked_by_hand() {
    let mut bundle = Bundle::load(None);
    let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
    type_keys(&mut session, "это docker");
    let question = key(&session, '?', ENGLISH);
    session.tap(question);
    enter(&mut session);
    assert_eq!(shown(&session).trim_end(), "это docker?");
    bundle.give_back(session);
    // The layout picked by hand before the next word: a person who knows it was English.
    let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
    type_keys(&mut session, "это docker");
    let question = key(&session, '?', ENGLISH);
    session.tap(question);
    type_keys(&mut session, " ");
    session.backend.set_group(RUSSIAN);
    type_keys(&mut session, "нет ");
    session.idle(1.0);
    assert_eq!(shown(&session), "это docker? нет ");
    bundle.give_back(session);
    // The English layout picked by hand from the start: nothing there is the program's.
    let mut session = left_on(&mut bundle, "firefox", RUSSIAN);
    type_keys(&mut session, "это ");
    session.backend.set_group(ENGLISH);
    type_keys(&mut session, "docker");
    let question = key(&session, '?', ENGLISH);
    session.tap(question);
    type_keys(&mut session, " podman ");
    session.idle(1.0);
    assert_eq!(shown(&session), "это docker? podman ");
    bundle.give_back(session);
    bundle.clean();
}
