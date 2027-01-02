//! A hyphen joins two words, and the part after it is decided as a word of its own, behind the head as typed: with the
//! field read as the program reads it, and right after a layout picked by hand. The part before it is decided alone
//! when the part after it is a word as typed.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;
use ks_backend::KeyEvent;
use ks_backend::constants::{ALT_MASK, CONTROL_MASK, SHIFT_MASK, SUPER_MASK};
use ks_config::config::SettingsStore;
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DETECTION_CORRECT_ON_SPACE, DETECTION_EARLY_SWITCH, DIAGNOSTICS_TECHNICAL_LOGGING, EXCLUSIONS_APPLICATIONS};
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

/// The key that types `english` in the US layout, pressed in whatever layout is on.
fn press(session: &mut Session, english: char) {
    let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
    let group = session.backend.group();
    let strings = key.strings();
    session.tap(KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: english.to_string(),
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if key.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    });
}

fn keys(session: &mut Session, english: &str) {
    for character in english.chars() {
        press(session, character);
    }
}

/// What stands in the field after `english` was typed from an empty field in the layout `group`; `picked`, if any,
/// is a layout picked by hand after the first word and what was typed in it.
fn typed(bundle: &mut Bundle, group: i32, english: &str, picked: Option<(i32, &str)>, configure: fn(&SettingsStore)) -> String {
    let mut session = bundle.session("firefox", group, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    configure(&session.core.settings);
    keys(&mut session, english);
    if let Some((layout, rest)) = picked {
        session.select_layout(layout);
        keys(&mut session, rest);
    }
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

fn as_shipped(_: &SettingsStore) {}

#[test]
fn the_part_after_a_hyphen_converts_alone_while_the_field_shows_the_whole_token() {
    let mut bundle = Bundle::load(None);
    // The model, asked about the head alone, keeps it; read again, the field showed the whole token and the head had no
    // answer, so the whole token converted (`зкщчн-приложение`).
    assert_eq!(typed(&mut bundle, 0, "proxy-ghbkj;tybt ", None, as_shipped), "proxy-приложение ");
    assert_eq!(typed(&mut bundle, 0, "docker-j,hfp ", None, as_shipped), "docker-образ ");
    // Kept whole before the parts were asked apart, and other signs that join parts, one or several in a row.
    assert_eq!(typed(&mut bundle, 0, "mongo-cthdbcf ", None, as_shipped), "mongo-сервиса ");
    assert_eq!(typed(&mut bundle, 0, "lid-ht;bvt ", None, as_shipped), "lid-режиме ");
    assert_eq!(typed(&mut bundle, 0, "redis+rkfcnth ", None, as_shipped), "redis+кластер ");
    assert_eq!(typed(&mut bundle, 0, "redis--rkfcnth ", None, as_shipped), "redis--кластер ");
    // Both parts in the wrong layout: the head converts too, and so does the whole token.
    assert_eq!(typed(&mut bundle, 0, "ghjrcb-ghbkj;tybt ", None, as_shipped), "прокси-приложение ");
    // Words of one language joined by a hyphen stay whole.
    assert_eq!(typed(&mut bundle, 0, "xnj-nj ", None, as_shipped), "что-то ");
    assert_eq!(typed(&mut bundle, 0, "built-in ", None, as_shipped), "built-in ");
    bundle.clean();
}

#[test]
fn a_term_typed_all_in_the_russian_layout_converts_whole_though_the_model_keeps_its_head_alone() {
    let mut bundle = Bundle::load(None);
    // The model converts `црз-куппук` whole and, asked about `црз` alone, keeps it: the head typed in the Russian layout
    // does not override the whole token (`црз-regger` in the owner's typing), as `мгу` for `vue` does not.
    assert_eq!(typed(&mut bundle, 1, "whp-regger ", None, as_shipped), "whp-regger ");
    assert_eq!(typed(&mut bundle, 1, "vue-email ", None, as_shipped), "vue-email ");
    bundle.clean();
}

#[test]
fn a_layout_picked_by_hand_keeps_the_word_up_to_the_hyphen() {
    let mut bundle = Bundle::load(None);
    // Russian, then English picked for a term and the Russian word after its hyphen typed on in English.
    assert_eq!(typed(&mut bundle, 1, "yjdsq ", Some((0, "frontend-vfufpby ")), as_shipped), "новый frontend-магазин ");
    // A token of English parts in the layout picked for it stays as typed, and so does a protected word with no hyphen.
    assert_eq!(typed(&mut bundle, 1, "yjdsq ", Some((0, "built-in ")), as_shipped), "новый built-in ");
    assert_eq!(typed(&mut bundle, 1, "yjdsq ", Some((0, "frontend ")), as_shipped), "новый frontend ");
    // Nothing is decided where nothing would be: a boundary that corrects nothing, an excluded program.
    let no_space = |settings: &SettingsStore| settings.write(DETECTION_CORRECT_ON_SPACE, false, false).expect("in memory");
    assert_eq!(typed(&mut bundle, 1, "yjdsq ", Some((0, "frontend-vfufpby ")), no_space), "новый frontend-vfufpby ");
    let excluded = |settings: &SettingsStore| settings.write(EXCLUSIONS_APPLICATIONS, vec!["firefox".to_owned()], false).expect("in memory");
    assert_eq!(typed(&mut bundle, 1, "yjdsq ", Some((0, "frontend-vfufpby ")), excluded), "новый frontend-vfufpby ");
    // A path keeps its literal head, and the common Russian word after it is put right; a sign split off the end of the word keeps the token.
    assert_eq!(typed(&mut bundle, 1, "yjdsq ", Some((0, "docs/vfufpby ")), as_shipped), "новый docs/магазин ");
    assert_eq!(typed(&mut bundle, 1, "yjdsq ", Some((0, "hello. ")), as_shipped), "новый hello. ");
    bundle.clean();
}

#[test]
fn a_term_typed_in_the_russian_layout_before_a_russian_word_converts_alone() {
    let mut bundle = Bundle::load(None);
    // `зкщ-тарифу` is no word whole and neither is `pro-nfhbae`, so the model kept the token; asked alone before its sign,
    // `зкщ` is `pro`. The sign and the word after it are typed again as they were, and the Russian layout stays.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    keys(&mut session, "ljcnegty njkmrj pro-nfhbae ");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "доступен только pro-тарифу ");
    assert_eq!(session.backend.group(), 1, "the layout the word after the sign was typed in");
    // The undo hotkey puts the token back as typed.
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "доступен только зкщ-тарифу ");
    bundle.give_back(session);
    // A term the lexicons do not know, which the model knows; one the model was unsure of whole, which waited for the next
    // word and stayed (`ьщтпщ-сервиса`), and the word after it in the layout that stayed.
    assert_eq!(typed(&mut bundle, 1, "ye;yj seo-jgnbvbpfwbz ", None, as_shipped), "нужно seo-оптимизация ");
    assert_eq!(typed(&mut bundle, 1, "mongo-cthdbcf ", None, as_shipped), "mongo-сервиса ");
    assert_eq!(typed(&mut bundle, 1, "mongo-cthdbcf ghjdthm ", None, as_shipped), "mongo-сервиса проверь ");
    // Russian words joined by a hyphen stay, and so does a part whose other reading is no letters: `экс` is `'rc`.
    assert_eq!(typed(&mut bundle, 1, "xnj-nj ", None, as_shipped), "что-то ");
    assert_eq!(typed(&mut bundle, 1, "ye;yj 'rc-xtvgbjy ", None, as_shipped), "нужно экс-чемпион ");
    // Heads the model is asked about and keeps: a word no lexicon knows (`псевдо`), and a word of both lexicons (`руку`,
    // `here`).
    assert_eq!(typed(&mut bundle, 1, "gctdlj-yfexysq ", None, as_shipped), "псевдо-научный ");
    assert_eq!(typed(&mut bundle, 1, "here-yjue ", None, as_shipped), "руку-ногу ");
    // Two signs, and Russian words typed right after the first of them: the part before it is decided at it.
    assert_eq!(typed(&mut bundle, 1, "pro-nfhbae-rkbtyn ", None, as_shipped), "pro-тарифу-клиент ");
    bundle.clean();
}

/// What stands in the field of `application` after `english` was typed from an empty field in the layout `group`.
fn typed_in(bundle: &mut Bundle, application: &str, group: i32, english: &str) -> String {
    let mut session = bundle.session(application, group, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    keys(&mut session, english);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

#[test]
fn a_term_of_several_parts_typed_in_the_russian_layout_before_a_russian_word_converts_alone() {
    let mut bundle = Bundle::load(None);
    // The model converts `Цш-Аш-роутер` whole (`Wi-Fi-hjenth`) and, asked about `Цш-Аш` alone, converts it: the part
    // before the last hyphen converts alone, the word after it is typed again as it was and the Russian layout stays.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    // With the technical log on, which records the question about the head of two parts and that the whole had converted.
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    keys(&mut session, "Wi-Fi-hjenth ");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "Wi-Fi-роутер ");
    assert_eq!(session.backend.group(), 1, "the layout the word after the sign was typed in");
    // The undo hotkey puts the token back as typed.
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "Цш-Аш-роутер ");
    bundle.give_back(session);
    // The same of a head no pair of its first keys switches while it is typed.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    keys(&mut session, "git-hjenth ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "git-роутер ");
    bundle.give_back(session);
    // A sign that is no hyphen joins parts told at the end of the token alone.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    keys(&mut session, "git+hjenth ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "git+роутер ");
    bundle.give_back(session);
    // Kept whole in a sentence, and with a part of one letter; converted whole with three parts before the word, and with
    // one; in a browser field and in an editor.
    for application in ["firefox", "code"] {
        for (english, shown) in [
            ("regbk yjdsq Wi-Fi-hjenth dxthf ", "купил новый Wi-Fi-роутер вчера "),
            ("e-mail-hfccskrf ", "e-mail-рассылка "),
            ("end-to-end-ntcns ", "end-to-end-тесты "),
            ("regbk pro-hjenth ", "купил pro-роутер "),
        ] {
            assert_eq!(typed_in(&mut bundle, application, 1, english), shown, "{application}: {english}");
        }
    }
    // Must stay as they were: a token typed all in the Russian layout whose part after the sign reads a Russian word
    // while its other reading is an English one (`ВО`, `DJ`), Russian words joined by hyphens typed right, and a part before
    // the sign of one letter in a token the model converts whole. In a token of two kinds of joining signs each goes its way.
    assert_eq!(typed_in(&mut bundle, "firefox", 1, "pro-DJ "), "pro-DJ ");
    assert_eq!(typed_in(&mut bundle, "firefox", 1, "git-DJ "), "git-DJ ");
    assert_eq!(typed_in(&mut bundle, "firefox", 1, "git+DJ "), "git+DJ ");
    assert_eq!(typed_in(&mut bundle, "firefox", 1, "Hjcnjd-yf-Ljye "), "Ростов-на-Дону ");
    assert_eq!(typed_in(&mut bundle, "firefox", 1, "in-fo+hjenth "), "in-fo+роутер ");
    assert_eq!(typed_in(&mut bundle, "firefox", 0, "d-nhtnmb[ "), "в-третьих ");
    // Pause asks no model about the head and converts the whole token, as before.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_CORRECT_ON_SPACE, false, false).expect("in memory");
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    keys(&mut session, "in-fo-hjenth ");
    session.core.schedule_manual_conversion(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "in-fo-hjenth ");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn capitals_before_a_hyphen_belong_to_their_part() {
    let mut bundle = Bundle::load(None);
    // An abbreviation or a name before the hyphen and the Russian word after it typed on in the English layout: the
    // capitals made the whole token look like an identifier, the part after the hyphen was never asked about, and the
    // model judged the token whole (`ЫЙД-запрос`, `ПшеРги-репозиторий`; `JSON-afqk` stayed).
    assert_eq!(typed(&mut bundle, 0, "SQL-pfghjc ", None, as_shipped), "SQL-запрос ");
    assert_eq!(typed(&mut bundle, 0, "JSON-afqk ", None, as_shipped), "JSON-файл ");
    assert_eq!(typed(&mut bundle, 0, "GitHub-htgjpbnjhbq ", None, as_shipped), "GitHub-репозиторий ");
    // The same typed in the layout picked by hand for the term: the token stayed whole as typed.
    assert_eq!(typed(&mut bundle, 1, "jnrhjq ", Some((0, "SQL-pfghjc ")), as_shipped), "открой SQL-запрос ");
    // The whole token typed in the Russian layout: the term before the hyphen is asked about alone, and converts alone.
    // `репозиторий` is no word of the lexicon, but Russian prose uses it.
    assert_eq!(typed(&mut bundle, 1, "HTTP-pfghjc ", None, as_shipped), "HTTP-запрос ");
    assert_eq!(typed(&mut bundle, 1, "ye;ty PDF-afqk ", None, as_shipped), "нужен PDF-файл ");
    assert_eq!(typed(&mut bundle, 1, "vjq GitLab-htgjpbnjhbq ", None, as_shipped), "мой GitLab-репозиторий ");
    // Must stay as they were: an identifier whatever its letters, a Russian abbreviation typed right, one typed in the
    // English layout (the model converts the whole token, and its head too when asked alone).
    assert_eq!(typed(&mut bundle, 0, "my_afqk ", None, as_shipped), "my_afqk ");
    assert_eq!(typed(&mut bundle, 1, "UJCN-cnfylfhn ", None, as_shipped), "ГОСТ-стандарт ");
    assert_eq!(typed(&mut bundle, 1, "VAW-wtynh ", None, as_shipped), "МФЦ-центр ");
    assert_eq!(typed(&mut bundle, 0, "UJCN-cnfylfhn ", None, as_shipped), "ГОСТ-стандарт ");
    // A token all in capitals is judged by its parts as any other.
    assert_eq!(typed(&mut bundle, 0, "MONGO-CTHDBCF ", None, as_shipped), "MONGO-СЕРВИСА ");
    // A name of two capitalised parts typed in the English layout stays: its head is not asked about alone (`Vue` reads
    // `Мгу`, which the model takes), at the start of a field and after an English word.
    assert_eq!(typed(&mut bundle, 0, "Vue-Router ", None, as_shipped), "Vue-Router ");
    assert_eq!(typed(&mut bundle, 0, "use Vue-Router ", None, as_shipped), "use Vue-Router ");
    bundle.clean();
}

#[test]
fn tokens_right_or_wrong_as_a_whole_end_as_the_python_left_them() {
    let mut bundle = Bundle::load(None);
    // The tokens of the Python engine's recorded test of this kind, which the engine now asks one question more about:
    // the part after the hyphen of `BB-fccbcntyn`, whose capitals no longer guard the whole token. They end as before.
    for (group, english, shown) in [
        (0, "rfrjq-nj ", "какой-то "),
        (0, "BB-fccbcntyn ", "ИИ-ассистент "),
        (1, "ssh-agent ", "ssh-agent "),
        (1, "xnj-nj ", "что-то "),
        (1, "gj-hfpyjve ", "по-разному "),
        (0, "e-mail ", "e-mail "),
        (0, "node-telegram ", "node-telegram "),
        (0, "state-of-the-art ", "state-of-the-art "),
        (0, "10-chat-export ", "10-chat-export "),
        (0, "foo=bar ", "foo=bar "),
        (0, "a--b ", "a--b "),
    ] {
        assert_eq!(typed(&mut bundle, group, english, None, as_shipped), shown, "{english}");
    }
    bundle.clean();
}

#[test]
fn a_part_before_a_hyphen_the_lexicon_cannot_judge_is_left_to_the_model() {
    let mut bundle = Bundle::load(None);
    // A part of one letter (`C` reads the Russian `С`), and a word of both lexicons (`key` reads `лун`): the head looked
    // typed in the wrong layout, and the token converted whole (`Ензу-С-кабель`) or, in the layout picked for the term,
    // stayed (`key-afqk`).
    assert_eq!(typed(&mut bundle, 0, "Type-C-rf,tkm ", None, as_shipped), "Type-C-кабель ");
    assert_eq!(typed(&mut bundle, 1, "ye;ty ", Some((0, "Type-C-rf,tkm ")), as_shipped), "нужен Type-C-кабель ");
    assert_eq!(typed(&mut bundle, 1, "ye;ty ", Some((0, "key-afqk ")), as_shipped), "нужен key-файл ");
    // The model converts these whole and, asked about the head alone, converts it too: the whole token stands.
    assert_eq!(typed(&mut bundle, 0, "d-nhtnmb[ ", None, as_shipped), "в-третьих ");
    assert_eq!(typed(&mut bundle, 0, "Re-re ", None, as_shipped), "Ку-ку ");
    // Pause asks no model about the head, and converts the whole token as before.
    let mut session = bundle.session("firefox", 0, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_CORRECT_ON_SPACE, false, false).expect("in memory");
    keys(&mut session, "f-kz ");
    session.core.schedule_manual_conversion(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "а-ля ");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn an_arrow_and_a_tag_typed_as_meant_after_russian_text_stay() {
    let mut bundle = Bundle::load(None);
    // The hyphen of an arrow joined `x` and the keys of `Юн`; the sign that closes a tag was split off the keys of `Би`.
    for code in ["x->y ", "node->next ", "a->b ", "<b> ", "<br> ", "<tr> "] {
        assert_eq!(typed(&mut bundle, 1, "Vjcrdf? ", Some((0, code)), as_shipped), format!("Москва, {code}"));
    }
    // A hyphen still joins a word of each language.
    assert_eq!(typed(&mut bundle, 0, "docker-j,hfp ", None, as_shipped), "docker-образ ");
    bundle.clean();
}

#[test]
fn undo_after_an_early_switch_inside_a_joined_token_puts_back_every_key_as_typed() {
    let mut bundle = Bundle::load(None);
    // `ьщтпщ-сервиса` typed in the Russian layout: the early switch makes `ьщтп` `mong` while it is typed, the rest comes in
    // English, and the part after the hyphen converts back at the space.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    keys(&mut session, "ljcnegty njkmrj mongo-cthdbcf ");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "доступен только mongo-сервиса ");
    assert_eq!(session.backend.group(), 1, "the layout the word after the sign was typed in");
    // Undo takes back the whole token, the early switch's part too, as after the early switch of a word of one part.
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "доступен только ьщтпщ-сервиса ");
    bundle.give_back(session);
    // A sign split off the end goes with the rest, and so does a boundary both layouts type alike; one the converted part
    // takes as another sign (`?` is `,`) leaves the part corrected alone.
    for (typed, shown, undone) in [
        ("ljcnegty njkmrj mongo-cthdbcf/ ", "доступен только mongo-сервиса. ", Some("доступен только ьщтпщ-сервиса. ")),
        ("ljcnegty njkmrj mongo-cthdbcf! ", "доступен только mongo-сервиса! ", Some("доступен только ьщтпщ-сервиса! ")),
        ("ljcnegty njkmrj mongo-cthdbcf?", "доступен только mongo-сервиса,", None),
        ("ljcnegty njkmrj redis+rkfcnth?", "доступен только redis+кластер,", None),
    ] {
        let mut session = bundle.session("firefox", 1, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        keys(&mut session, typed);
        session.idle(1.0);
        assert_eq!(session.backend.text().iter().collect::<String>(), shown);
        if let Some(undone) = undone {
            session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
            session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
            session.idle(1.0);
            assert_eq!(session.backend.text().iter().collect::<String>(), undone, "{typed}");
        }
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A Russian word of one letter typed in the English layout between a name of words joined by hyphens and a term the
/// engine keeps: `fast-ws-multi-node-debug d pm2` is `… в pm2`. No term table counts a name joined by hyphens, nor its
/// letters read together, and the single-letter head read the word before the letter as a Latin word nobody writes: `d`
/// stood. Now the part next to the letter speaks for the name; its letters read together still do where a table counts
/// them (`frontend` in Russian technical text, `email` in English prose too). A letter of English prose stays.
#[test]
fn a_letter_after_a_name_joined_by_hyphens_reads_the_part_next_to_it() {
    let mut bundle = Bundle::load(None);
    for (english, shown) in [
        ("fast-ws-multi-node-debug d pm2 ", "fast-ws-multi-node-debug в pm2 "),
        ("api-gateway-dev c nginx ", "api-gateway-dev с nginx "),
        ("docker-compose r prod ", "docker-compose к prod "),
        ("front-end d pm2 ", "front-end в pm2 "),
        ("e-mail d pm2 ", "e-mail в pm2 "),
        ("the read-only a field ", "the read-only a field "),
    ] {
        assert_eq!(typed(&mut bundle, 0, english, None, as_shipped), shown, "{english}");
    }
    bundle.clean();
}

/// The same between two names with no Russian word on the line yet, where the model is not sure: English sentences keep their letters.
#[test]
fn a_russian_letter_in_a_line_that_begins_with_names_is_put_right() {
    let mut bundle = Bundle::load(None);
    for (english, shown) in [
        ("docker b run ", "docker и run "),
        ("postgres d docker ", "postgres в docker "),
        ("app.js b index.js ", "app.js и index.js "),
        ("plan b is ready ", "plan b is ready "),
        ("take vitamin d every day ", "take vitamin d every day "),
    ] {
        assert_eq!(typed(&mut bundle, 0, english, None, as_shipped), shown, "{english}");
    }
    bundle.clean();
}

/// A name with a full stop typed in the Russian layout, where the model is sure of the letters: `мгу` is a university. A Russian word whose keys
/// have a full stop in the same place stays.
#[test]
fn a_name_with_a_full_stop_typed_in_the_russian_layout_is_put_right() {
    let mut bundle = Bundle::load(None);
    for (keys, shown) in [
        ("gbie yf vue.js ", "пишу на vue.js "),
        ("jnrhjq mail.ru ", "открой mail.ru "),
        ("yfqlb google.kz ", "найди google.kz "),
        ("dtxyj ce.cm ", "вечно суюсь "),
    ] {
        assert_eq!(typed(&mut bundle, 1, keys, None, as_shipped), shown, "{keys}");
    }
    bundle.clean();
}

/// A letter that waits for its next word, the next word kept as typed and sent with Enter that the backend holds back
/// until the correction is made (Windows, macOS, Wayland): the letter is asked with that word as at a space, and Enter
/// goes on once, after the correction. Asked at a space alone, the letter went out as typed: `nats b redis` and Enter
/// sent `b` where `и` was meant. Letters of English text go out as typed, and a space held back (no backend holds one)
/// asks nothing more: the letter goes out as typed before it.
#[test]
fn a_waiting_letter_before_a_word_sent_with_enter_is_asked_with_that_word() {
    let mut bundle = Bundle::load(None);
    for (english, (key, character), sent) in [
        ("fast-ws-multi-node-debug d pm2", ("Return", ""), "fast-ws-multi-node-debug в pm2"),
        ("nats b redis", ("Return", ""), "nats и redis"),
        ("plan b then", ("Return", ""), "plan b then"),
        ("the read-only a field", ("Return", ""), "the read-only a field"),
        ("nats b redis", ("space", " "), "nats b redis"),
    ] {
        let mut session = bundle.session("firefox", 0, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        keys(&mut session, english);
        let held = KeyEvent {
            pressed: true,
            deferred: true,
            key_name: key.to_owned(),
            character: character.to_owned(),
            characters: vec![character.to_owned(), character.to_owned()],
            group: session.backend.group(),
            ..KeyEvent::default()
        };
        session.backend.watch_enter(held.clone());
        session.handle(held.clone());
        session.idle(0.2);
        session.handle(KeyEvent { pressed: false, deferred: false, ..held });
        assert_eq!(session.backend.stop_watching_enter().as_deref(), Some(sent), "{english} and {key}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Switching the layout with `Alt+Shift` or `Ctrl+Shift` in an unreadable field keeps observed context (`сравни `)
/// intact even when the backend marks modifier presses with their own flag (Windows, macOS, Wayland); `Super`,
/// `Ctrl+Alt` and real shortcuts (`Ctrl+V`) still clear observed context.
#[test]
fn layout_switch_modifier_chords_keep_observed_context() {
    let mut bundle = Bundle::load(None);
    let mod_tap = |session: &mut Session, name: &str, keycode: u32, state: u32| {
        let event = KeyEvent {
            pressed: true,
            keycode,
            key_name: name.to_owned(),
            characters: vec![String::new(), String::new()],
            group: session.backend.group(),
            state,
            ..KeyEvent::default()
        };
        session.handle(event.clone());
        session.handle(KeyEvent { pressed: false, ..event });
    };
    for chord in [
        [("Alt_L", 64, ALT_MASK), ("Shift_L", 50, ALT_MASK | SHIFT_MASK)],
        [("Control_L", 37, CONTROL_MASK), ("Shift_R", 62, CONTROL_MASK | SHIFT_MASK)],
        [("Shift_L", 50, SHIFT_MASK), ("Alt_R", 108, SHIFT_MASK | ALT_MASK)],
        [("Shift_R", 62, SHIFT_MASK), ("Control_R", 105, SHIFT_MASK | CONTROL_MASK)],
    ] {
        let mut session = bundle.session("firefox", 1, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        keys(&mut session, "chfdyb ");
        for (name, code, state) in chord {
            mod_tap(&mut session, name, code, state);
        }
        assert_eq!(session.core.context_policy.stream.text, "сравни ", "{chord:?}");
        session.select_layout(0);
        keys(&mut session, "docker c ");
        assert_eq!(session.backend.text().iter().collect::<String>(), "сравни docker с ", "{chord:?}");
        bundle.give_back(session);
    }

    // Super, Ctrl+Alt, and Shift while both Ctrl and Alt are held still clear the observed stream.
    for (name, code, state) in [
        ("Super_L", 133, SUPER_MASK),
        ("Alt_L", 64, CONTROL_MASK | ALT_MASK),
        ("Control_L", 37, CONTROL_MASK | ALT_MASK),
        ("Shift_L", 50, CONTROL_MASK | ALT_MASK | SHIFT_MASK),
    ] {
        let mut session = bundle.session("firefox", 1, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        keys(&mut session, "chfdyb ");
        assert!(!session.core.context_policy.stream.text.is_empty());
        mod_tap(&mut session, name, code, state);
        assert!(session.core.context_policy.stream.text.is_empty(), "{name} ({state}) clears stream");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A false early switch must not leave a trailing layout-letter key (`ю`, `б`, ...) stranded as punctuation on Space
/// or turn a hyphenated word into mixed script on Pause, while true early switches with punctuation or mixed tails stay.
#[test]
fn early_switch_settles_trailing_layout_letter_and_hyphenated_pause() {
    let mut bundle = Bundle::load(None);
    // A prefix model of schema two that converts every prefix it is asked about, from the fourth letter.
    let always_early = || {
        let model = ks_context::prefix_model::PrefixModel {
            weights: ks_context::flat_table::WeightTable::from_entries(vec![("bias", [0.0, 9.0, 0.0, 0.0])]),
            version: "prefix-v2-000000000000".to_owned(),
            conversion_threshold: 0.99,
        };
        Arc::new(ks_context::VersionedPrefixModel {
            model,
            feature_version: 2,
            thresholds: None,
            lexicon: None,
            minimum_characters: None,
            length_thresholds: None,
        })
    };

    // 1. A false early switch on a Russian word ending in a punctuation-key letter (`ю` = `.`): Space reverts the whole
    // word.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "ltkf. ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "делаю ");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    // 2. A true early switch on an English word followed by `.`: its reading in the layout it left is no word, so the
    // switched word stays.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "switch. ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "switch. ");
    assert_eq!(session.backend.group(), 0);
    bundle.give_back(session);

    // 3. When the boundary model splits a trailing layout-letter key into `trailing` (`belt.` -> `иудею` after Russian
    // context), `commit_word` rejoins it and settles the false early switch back whole (`settled.should_convert = true`);
    // when context is disabled (`rent;` -> `кутеж`), `settled.should_convert = false` leaves the switched English word.
    let always_split = || {
        Arc::new(ks_lang::boundary_policy::BoundaryPolicy::new(
            [("suffix".to_owned(), 20.0)].into_iter().collect(),
            0.5,
            "boundary-v2-test-split",
            2,
        ))
    };
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    keys(&mut session, "z db;e ");
    session.core.prefix_model = Some(always_early());
    session.core.boundary_model = Some(always_split());
    keys(&mut session, "belt. ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "я вижу иудею ");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    session.core.boundary_model = Some(always_split());
    keys(&mut session, "rent");
    session.core.settings.write(ks_config::constants::DETECTION_CONTEXT_AWARE, false, false).expect("in memory");
    keys(&mut session, "; ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "rent; ");
    bundle.give_back(session);

    // 3b. Early switch with a split trailing sign where the stem already converts on its own (`decided.should_convert == true`).
    let mut session = bundle.session("firefox", 0, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    session.core.boundary_model = Some(always_split());
    keys(&mut session, "ghbdtn.");
    session.core.early_switch_origin = Some(1);
    keys(&mut session, " ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "привет. ");
    bundle.give_back(session);

    // 4. A false early switch inside a Russian hyphenated word followed by Pause: the whole token reverts, not its tail.
    // (`rfrj-nj` has 4 letters before `-` so no 5th letter triggers mid-word early return before the hyphen.)
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "rfrj-nj");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "како-то");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "rfrjq-nj");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "какой-то");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    // 5. A true early switch on an English head joined to a Russian or English tail, followed by Pause:
    // `code-cthdbcf` splits on the hyphen while it is typed (`code-сервиса`), and `code-test` (`!decision.should_convert`)
    // settles via `settle_early_switch` without reverting the English head.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    keys(&mut session, "ljcnegty njkmrj ");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "code-cthdbcf");
    assert_eq!(session.backend.text().iter().collect::<String>(), "доступен только code-сервиса");
    assert_eq!(session.core.early_switch_origin, None, "the part after the hyphen is back in the layout the word was begun in");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "доступен только code-сервиса");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    keys(&mut session, "ljcnegty njkmrj ");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "code-test");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "доступен только code-test");
    assert_eq!(session.backend.group(), 0);
    bundle.give_back(session);

    // 6. A false early switch before literal trailing punctuation (`-`, `!`) settles the stem on Space and on Pause
    // while keeping the trailing sign; a true early switch before `!` on Pause stays switched; and a false early switch
    // ending in a trailing layout-letter key (`ю` = `.`) also settles whole on Pause.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "vtuf- ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "мега- ");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "vtuf!");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "мега!");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "vtufrhenjq- ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "мегакрутой- ");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "vtufrhenjq!");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "мегакрутой!");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "switch!");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "switch!");
    assert_eq!(session.backend.group(), 0);
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    keys(&mut session, "z db;e ");
    session.core.prefix_model = Some(always_early());
    session.core.boundary_model = Some(always_split());
    keys(&mut session, "belt.");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "я вижу иудею");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    bundle.clean();
}

/// Pausing mid-word after a layout-letter key (`gtht[` = `перех…`) must not strand `[` as literal punctuation (`пере[`),
/// while genuine trailing punctuation on Pause (`ghbdtn,`, `dct,`, `hello.`) still splits cleanly; and an orthotactic
/// inline Latin term (`кгыеоы` -> `rustjs`) in Russian prose stays Latin when the next word returns to Russian (`если`).
#[test]
fn pause_mid_word_layout_letter_and_ortho_inline_term_revisit() {
    let mut bundle = Bundle::load(None);
    let no_early = |session: &mut Session| {
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    };

    // 1. Mid-word pause on `gtht[` (`перех…`) keeps `[` as Russian `х` instead of stranding `пере[`.
    let mut session = bundle.session("firefox", 0, Vec::new());
    no_early(&mut session);
    keys(&mut session, "gtht[");
    session.idle(1.0);
    let mid: String = session.backend.text().iter().collect();
    assert_ne!(mid, "пере[", "layout-letter `[` must not be stranded as literal punctuation");
    keys(&mut session, "dfnf ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "перехвата ");
    bundle.give_back(session);

    // A start the prefix index knows goes on with its letter (`полож…`); without the indexes (e.g. context-only replay
    // engines) the mid-word pause falls back safely instead of panicking. No word ends in `[`, with them or without.
    // `акиха` is a word of the packaged list alone, with no count of its own: any word that goes on is the likelier.
    for (indexes, seq, expected) in [(true, "gjkj;", "полож"), (false, "gjkj;", "поло;"), (false, "gtht[", "перех"), (true, "frb[f,", "акихаб")] {
        let mut session = bundle.session("firefox", 0, Vec::new());
        no_early(&mut session);
        if !indexes {
            session.core.prefix_indexes.clear();
        }
        keys(&mut session, seq);
        session.idle(1.0);
        assert_eq!(session.backend.text().iter().collect::<String>(), expected, "{seq}, indexes={indexes}");
        bundle.give_back(session);
    }

    // 2. Genuine trailing punctuation on Pause still splits: short stem (`n,`), zero target continuations (`ghbdtn,`),
    // base-lexicon target stem more frequent than continuations (`ghb,` = `при,` vs `приб…`), and known source stem (`hello.`).
    for (group, seq, expected) in [
        (0, "n,", "n,"),
        (0, "ghbdtn,", "привет,"),
        (0, "ghb,", "при,"),
        (0, "dct,", "все,"),
        (0, "hello.", "hello."),
    ] {
        let mut session = bundle.session("firefox", group, Vec::new());
        no_early(&mut session);
        keys(&mut session, seq);
        session.idle(1.0);
        assert_eq!(session.backend.text().iter().collect::<String>(), expected, "{seq}");
        bundle.give_back(session);
    }

    // 3. An orthotactic Russian->English inline technical term (`сдшслыещку` -> `clickstore`) licensed by `ortho_model`
    // on Space or on Pause is not reverted back to Cyrillic gibberish when the following Russian word (`если`) converts.
    let always_suggest = |model: &ks_context::context_model::ContextModel| {
        let mut copy = model.clone();
        copy.weights = ks_context::flat_table::WeightTable::from_entries(vec![("bias", [0.0, 0.0, 0.0, 9.0])]);
        copy
    };
    let mut session = bundle.session("firefox", 1, Vec::new());
    no_early(&mut session);
    let shipped_context = session.core.context_policy.model.clone().expect("shipped context model");
    let default_confidence = session.core.confidence_threshold();
    keys(&mut session, "ghjtrn yf ");
    session.core.settings.write(ks_config::constants::DETECTION_INTENT_MODEL_ENABLED, false, false).expect("in memory");
    session.core.settings.write(ks_config::constants::DETECTION_CONFIDENCE, 10.0, false).expect("in memory");
    session.core.context_policy.model = Some(always_suggest(&shipped_context));
    keys(&mut session, "clickstore ");
    assert_eq!(
        session.core.context_result.as_ref().map(|r| r.decision_source.as_str()),
        Some("ortho_model"),
        "expected ortho_model on Space"
    );
    session.core.settings.write(ks_config::constants::DETECTION_INTENT_MODEL_ENABLED, true, false).expect("in memory");
    session.core.settings.write(ks_config::constants::DETECTION_CONFIDENCE, default_confidence, false).expect("in memory");
    session.core.context_policy.model = Some(shipped_context.clone());
    keys(&mut session, "tckb ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "проект на clickstore если ");
    bundle.give_back(session);

    let mut session = bundle.session("firefox", 1, Vec::new());
    no_early(&mut session);
    keys(&mut session, "ghjtrn yf ");
    session.core.settings.write(ks_config::constants::DETECTION_INTENT_MODEL_ENABLED, false, false).expect("in memory");
    session.core.settings.write(ks_config::constants::DETECTION_CONFIDENCE, 10.0, false).expect("in memory");
    session.core.context_policy.model = Some(always_suggest(&shipped_context));
    keys(&mut session, "clickstore");
    session.idle(1.0);
    assert_eq!(
        session.core.context_result.as_ref().map(|r| r.decision_source.as_str()),
        Some("ortho_model"),
        "expected ortho_model on Pause"
    );
    assert_eq!(session.backend.text().iter().collect::<String>(), "проект на clickstore");
    session.core.settings.write(ks_config::constants::DETECTION_INTENT_MODEL_ENABLED, true, false).expect("in memory");
    session.core.settings.write(ks_config::constants::DETECTION_CONFIDENCE, default_confidence, false).expect("in memory");
    session.core.context_policy.model = Some(shipped_context);
    keys(&mut session, " tckb ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "проект на clickstore если ");
    bundle.give_back(session);

    bundle.clean();
}

/// Late strokes arriving in the old layout right after an early switch (`ghbd` -> `прив`, then `t`/`n` in English)
/// must never leave mixed script (`привtn`) on screen across Enter rollover, queued Space aborts, BackSpace, or Pause.
#[test]
fn early_switch_late_stroke_never_leaves_mixed_script() {
    let mut bundle = Bundle::load(None);
    let always_early = || {
        let model = ks_context::prefix_model::PrefixModel {
            weights: ks_context::flat_table::WeightTable::from_entries(vec![("bias", [0.0, 9.0, 0.0, 0.0])]),
            version: "prefix-v2-000000000000".to_owned(),
            conversion_threshold: 0.99,
        };
        Arc::new(ks_context::VersionedPrefixModel {
            model,
            feature_version: 2,
            thresholds: None,
            lexicon: None,
            minimum_characters: None,
            length_thresholds: None,
        })
    };
    let telegram = |bundle: &mut Bundle| {
        let mut session = bundle.session("Telegram", 0, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        session.core.prefix_model = Some(always_early());
        session
    };
    let key_in = |english: char, group: i32, pressed: bool| {
        let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
        let strings = key.strings();
        KeyEvent {
            pressed,
            keycode: key.keycode,
            key_name: english.to_string(),
            character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        }
    };
    let send_in_group = |session: &mut Session, english: char, group: i32, pressed: bool| {
        let event = key_in(english, group, pressed);
        if pressed {
            session.backend.type_key(&event);
        }
        session.handle(event);
    };

    // 1. Telegram Enter rollover: `ghbd` early-switches to `прив`, then `t` and `n` arrive with stale group 0
    // (`привtn` on screen) and deferred Enter arrives while `t` and `n` are still held down.
    let mut session = telegram(&mut bundle);
    keys(&mut session, "ghbd");
    assert_eq!(session.backend.text().iter().collect::<String>(), "прив");
    assert_eq!(session.backend.group(), 1);
    send_in_group(&mut session, 't', 0, true);
    send_in_group(&mut session, 'n', 0, true);
    assert_eq!(session.backend.text().iter().collect::<String>(), "привtn");
    let enter = KeyEvent {
        pressed: true,
        keycode: 36,
        key_name: "Return".to_owned(),
        character: "\n".to_owned(),
        characters: vec!["\n".to_owned(), "\n".to_owned()],
        group: 1,
        deferred: true,
        ..KeyEvent::default()
    };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    send_in_group(&mut session, 't', 0, false);
    send_in_group(&mut session, 'n', 0, false);
    session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
    assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("привет"));
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    // 2. Queued Space aborts mid-word `late_stroke` with `unsafe_input_after_word`: `commit_word` still rewrites
    // `"привtn "` to `"привет "` instead of leaving mixed script behind.
    let mut session = telegram(&mut bundle);
    keys(&mut session, "ghbd");
    assert_eq!(session.backend.text().iter().collect::<String>(), "прив");
    send_in_group(&mut session, 't', 0, true);
    send_in_group(&mut session, 'n', 0, true);
    assert_eq!(session.backend.text().iter().collect::<String>(), "привtn");
    let space_down = key_in(' ', 1, true);
    let space_up = key_in(' ', 1, false);
    session.core.shared.enqueue(space_down.clone());
    session.core.shared.enqueue(space_up);
    send_in_group(&mut session, 't', 0, false);
    send_in_group(&mut session, 'n', 0, false);
    // `late_stroke` aborted because Space was already queued; now deliver that Space as the user typed it.
    session.backend.type_key(&space_down);
    while let Some(ks_engine::engine::QueueItem::Key(item)) = session.core.shared.get_nowait() {
        session.handle((*item).clone());
    }
    assert_eq!(session.backend.text().iter().collect::<String>(), "привет ");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    // 3. BackSpace after two late strokes (`привtn` -> BackSpace -> `привt`) keeps `late_stroke` armed and fixes
    // `привt` -> `приве` on release; erasing the only late stroke (`привt` -> BackSpace -> `прив`) clears dirty state.
    let mut session = telegram(&mut bundle);
    keys(&mut session, "ghbd");
    send_in_group(&mut session, 't', 0, true);
    send_in_group(&mut session, 'n', 0, true);
    assert_eq!(session.backend.text().iter().collect::<String>(), "привtn");
    let bs_down = KeyEvent {
        pressed: true,
        keycode: 22,
        key_name: "BackSpace".to_owned(),
        characters: vec![String::new(), String::new()],
        group: 1,
        ..KeyEvent::default()
    };
    let bs_up = KeyEvent { pressed: false, ..bs_down.clone() };
    session.backend.type_key(&bs_down);
    session.handle(bs_down.clone());
    assert_eq!(session.core.late_stroke_dirty_from, Some(4));
    send_in_group(&mut session, 't', 0, false);
    send_in_group(&mut session, 'n', 0, false);
    session.handle(bs_up.clone());
    assert_eq!(session.backend.text().iter().collect::<String>(), "приве");
    assert_eq!(session.core.late_stroke_dirty_from, None);
    bundle.give_back(session);

    let mut session = telegram(&mut bundle);
    keys(&mut session, "ghbd");
    send_in_group(&mut session, 't', 0, true);
    session.backend.type_key(&bs_down);
    session.handle(bs_down);
    assert_eq!(session.core.late_stroke_dirty_from, None);
    send_in_group(&mut session, 't', 0, false);
    session.handle(bs_up);
    assert_eq!(session.backend.text().iter().collect::<String>(), "прив");
    bundle.give_back(session);

    // 4. Pause after an aborted `late_stroke` still rewrites `привt` -> `приве` instead of skipping as `word_begun`.
    let mut session = telegram(&mut bundle);
    keys(&mut session, "ghbd");
    send_in_group(&mut session, 't', 0, true);
    session.core.pending = None;
    send_in_group(&mut session, 't', 0, false);
    assert_eq!(session.backend.text().iter().collect::<String>(), "привt");
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "приве");
    assert_eq!(session.core.late_stroke_dirty_from, None);
    bundle.give_back(session);

    // 5. When `commit_word` already schedules a boundary conversion (`self.pending.is_some()`), an aborted
    // `late_stroke` (`late_stroke_dirty_from.is_some()`) lets the boundary conversion stand without overwriting it.
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
    session.core.prefix_model = Some(always_early());
    keys(&mut session, "fyuk");
    assert_eq!(session.backend.text().iter().collect::<String>(), "fyuk");
    assert_eq!(session.backend.group(), 0);
    // Late stroke `b` (`и`) arrives with stale Russian group 1 while Space is already queued, aborting `late_stroke`;
    // `commit_word` on Space converts `fyukb` back to Russian `англи `.
    send_in_group(&mut session, 'b', 1, true);
    let space_down = key_in(' ', 0, true);
    let space_up = key_in(' ', 0, false);
    session.core.shared.enqueue(space_down.clone());
    session.core.shared.enqueue(space_up);
    send_in_group(&mut session, 'b', 1, false);
    session.backend.type_key(&space_down);
    while let Some(ks_engine::engine::QueueItem::Key(item)) = session.core.shared.get_nowait() {
        session.handle((*item).clone());
    }
    assert_eq!(session.backend.text().iter().collect::<String>(), "англи ");
    assert_eq!(session.backend.group(), 1);
    assert_eq!(session.core.late_stroke_dirty_from, None);
    bundle.give_back(session);

    bundle.clean();
}

/// A false early switch must return to its origin layout mid-word as soon as the switched-to prefix dies and the
/// prefix model favors the origin layout, without ping-ponging back or falsely returning true early switches.
#[test]
fn false_early_switch_returns_mid_word_without_ping_pong() {
    let mut bundle = Bundle::load(None);
    let constant_prefix = |convert_weight: f64| {
        let model = ks_context::prefix_model::PrefixModel {
            weights: ks_context::flat_table::WeightTable::from_entries(vec![("bias", [0.0, convert_weight, 0.0, 0.0])]),
            version: "prefix-v2-000000000000".to_owned(),
            conversion_threshold: 0.99,
        };
        Arc::new(ks_context::VersionedPrefixModel {
            model,
            feature_version: 2,
            thresholds: None,
            lexicon: None,
            minimum_characters: None,
            length_thresholds: None,
        })
    };

    // 1. After a false early switch on `англ` -> `fyuk`, typing the 5th letter `и` immediately returns the word
    // mid-word to `англи` in Russian under the shipped prefix model, and the rest of `английская` never ping-pongs.
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    let shipped = session.core.prefix_model.clone();
    session.core.prefix_model = Some(constant_prefix(9.0));
    keys(&mut session, "fyuk");
    assert_eq!(session.backend.text().iter().collect::<String>(), "fyuk");
    assert_eq!(session.backend.group(), 0);
    assert_eq!(session.core.early_switch_origin, Some(1));
    assert_eq!(session.core.early_switch_length, 4);

    // BackSpace down to 3 and retyping to length 4 (`<= early_switch_length`) must not return yet.
    let bs = KeyEvent {
        pressed: true,
        keycode: 22,
        key_name: "BackSpace".to_owned(),
        characters: vec![String::new(), String::new()],
        group: 0,
        ..KeyEvent::default()
    };
    session.tap(bs);
    session.core.prefix_model = shipped;
    press(&mut session, 'k');
    assert_eq!(session.backend.text().iter().collect::<String>(), "fyuk");
    assert_eq!(session.backend.group(), 0);

    // The 5th letter (`и` = `b`) proves English dead (`fyukb` = 0 completions) and Russian alive (`англи`):
    // returns immediately mid-word, BEFORE Space!
    press(&mut session, 'b');
    assert_eq!(session.backend.text().iter().collect::<String>(), "англи");
    assert_eq!(session.backend.group(), 1);
    assert!(session.core.early_switch_returned);
    assert_eq!(session.core.early_switch_origin, None);

    // Finishing the word never ping-pongs back to English even if the prefix model would convert.
    session.core.prefix_model = Some(constant_prefix(9.0));
    keys(&mut session, "qcrfz ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "английская ");
    assert_eq!(session.backend.group(), 1);
    assert!(!session.core.early_switch_returned);
    bundle.give_back(session);

    // 2. A return is the prefix model's verdict at the threshold it was calibrated with, as a switch is: at a `Convert`
    // posterior of ~0.95 (`exp(4.0) / (exp(4.0) + 3) ≈ 0.948`), below the 0.99 of this model, the word stays in the layout
    // the early switch chose while it is typed, and its boundary decides it whole. At 9.0 it returns.
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(constant_prefix(9.0));
    keys(&mut session, "fuku");
    assert_eq!(session.backend.text().iter().collect::<String>(), "fuku");
    assert_eq!(session.backend.group(), 0);
    session.core.prefix_model = Some(constant_prefix(4.0));
    press(&mut session, 'b');
    assert_eq!(session.backend.text().iter().collect::<String>(), "fukub");
    assert_eq!(session.backend.group(), 0);
    assert!(!session.core.early_switch_returned);
    bundle.give_back(session);
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.prefix_model = Some(constant_prefix(9.0));
    keys(&mut session, "fukub");
    assert_eq!(session.backend.text().iter().collect::<String>(), "аглги");
    assert_eq!(session.backend.group(), 1);
    assert!(session.core.early_switch_returned);
    bundle.give_back(session);

    // 3. True early switches — including English compound (`keyswitch` -> `keysw` has 0 English completions!) and
    // Russian typo (`привте` -> `привт` has 0 Russian completions!) — must NOT falsely return mid-word.
    for (group, seq, expected, final_group) in [
        (0, "ghbdtn ", "привет ", 1),
        (1, "hello ", "hello ", 0),
        (1, "keyswitch ", "keyswitch ", 0),
        (0, "ghbdnt ", "привте ", 1),
        (1, "mongo-cthdbcf ", "mongo-сервиса ", 1),
    ] {
        let mut session = bundle.session("Telegram", group, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        keys(&mut session, seq);
        assert_eq!(session.backend.text().iter().collect::<String>(), expected, "{seq}");
        assert_eq!(session.backend.group(), final_group, "{seq}");
        bundle.give_back(session);
    }

    // 4. A key pressed before the window took the return arrives in the layout the return left (`й` as `q` after
    // `англи`): it is a late stroke like one after the switch itself, converted into the word's layout, and the word
    // goes on as one word instead of starting a new one in a layout taken for a pick by hand (`англиqская`).
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    let shipped = session.core.prefix_model.clone();
    session.core.prefix_model = Some(constant_prefix(9.0));
    keys(&mut session, "fyuk");
    session.core.prefix_model = shipped;
    press(&mut session, 'b');
    assert_eq!(session.backend.text().iter().collect::<String>(), "англи");
    assert_eq!(session.backend.group(), 1);
    let key = KEYS.iter().find(|key| key.characters[0] == 'q').expect("a key of the US layout");
    let late = KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: "q".to_owned(),
        character: "q".to_owned(),
        characters: key.strings(),
        group: 0,
        ..KeyEvent::default()
    };
    session.backend.type_key(&late);
    session.handle(late.clone());
    session.handle(KeyEvent { pressed: false, ..late });
    assert_eq!(session.backend.text().iter().collect::<String>(), "англий");
    keys(&mut session, "crfz ");
    assert_eq!(session.backend.text().iter().collect::<String>(), "английская ");
    assert_eq!(session.backend.group(), 1);
    bundle.give_back(session);

    bundle.clean();
}

#[test]
fn undo_cancels_a_pending_early_switch_and_bundle_runs_without_a_prefix_model() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("Telegram", 0, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    let mut held: Option<KeyEvent> = None;
    for english in "ghbdtn".chars() {
        let key = KEYS.iter().find(|key| key.characters[0] == english).expect("key");
        let strings = key.strings();
        let down = KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: english.to_string(),
            character: strings[0].clone(),
            characters: strings,
            group: 0,
            ..KeyEvent::default()
        };
        session.backend.type_key(&down);
        session.handle(down.clone());
        if session.core.pending.is_some() {
            held = Some(down);
            break;
        }
        let up = KeyEvent { pressed: false, ..down };
        session.backend.type_key(&up);
        session.handle(up);
    }
    let down = held.expect("expected pending early switch");
    session.core.schedule_undo(i64::from(PAUSE_KEYCODE));
    assert!(session.core.pending.is_none());
    assert!(session.core.early_switch_undone);
    let up = KeyEvent { pressed: false, ..down };
    session.backend.type_key(&up);
    session.handle(up);
    bundle.give_back(session);

    bundle.set_prefix_model(None);
    let plain = bundle.session("Telegram", 0, Vec::new());
    assert!(plain.core.prefix_model.is_none());
    bundle.give_back(plain);
    bundle.clean();
}
