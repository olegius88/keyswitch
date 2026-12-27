//! The parts of a word joined by a hyphen are decided as they are typed: the one before the hyphen at the hyphen, the one after it
//! from its first letters. What the person sees after every key counts, not the finished line alone: whoever sees wrong letters stops
//! to erase them and never comes to the space that would put them right.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::config::SettingsStore;
use ks_config::constants::{DETECTION_CONTEXT_AWARE, DETECTION_CONTEXT_POLICY, DETECTION_CONTEXT_READ_FIELD, DETECTION_EARLY_SWITCH, DETECTION_LAYOUT_BACK, DETECTION_LEARNING, EXCLUSIONS_APPLICATIONS, EXCLUSIONS_WORDS};
use ks_config::learning::{LearnedRule, RuleAction};
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;

/// The key that types `english` in the US layout, as the layout that is on reads it.
fn event(session: &Session, english: char, pressed: bool) -> KeyEvent {
    let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
    let group = session.backend.group();
    let strings = key.strings();
    let character = strings[usize::try_from(group).expect("a layout of the two")].clone();
    KeyEvent { pressed, keycode: key.keycode, key_name: english.to_string(), character, characters: strings, group, state: if key.shift { SHIFT_MASK } else { 0 }, ..KeyEvent::default() }
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

fn as_shipped(_: &SettingsStore) {}

/// The text after every key of `english`, typed from the layout `group` in a field read by the program.
fn screens(bundle: &mut Bundle, group: i32, english: &str, configure: fn(&SettingsStore)) -> Vec<String> {
    let mut session = bundle.session("firefox", group, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    configure(&session.core.settings);
    let seen = english.chars().map(|key| {
        let event = event(&session, key, true);
        session.tap(event);
        shown(&session)
    }).collect();
    bundle.give_back(session);
    seen
}

fn typed(bundle: &mut Bundle, group: i32, english: &str) -> String {
    screens(bundle, group, english, as_shipped).pop().expect("a key")
}

#[test]
fn a_russian_word_after_an_english_part_is_right_from_its_first_letter() {
    let mut bundle = Bundle::load(None);
    for (keys, meant) in [("qr-htfkbpfwbb gjpdjkz.n ", "qr-реализации позволяют "), ("api-rk.x ", "api-ключ "), ("php-crhbgn ", "php-скрипт "), ("PHP-rjl ", "PHP-код "), ("IP-flhtc ", "IP-адрес ")] {
        let seen = screens(&mut bundle, RUSSIAN, keys, as_shipped);
        let hyphen = meant.find('-').expect("a hyphen");
        // At the hyphen the part before it is right, and from there on every letter is as meant.
        for (place, screen) in seen.iter().enumerate().skip(hyphen) {
            let wanted: String = meant.chars().take(place + 1).collect();
            assert_eq!(*screen, wanted, "{keys} after key {}", place + 1);
        }
    }
    bundle.clean();
}

#[test]
fn an_ending_after_an_english_part_is_russian() {
    let mut bundle = Bundle::load(None);
    for (keys, meant) in [("callback-jd ", "callback-ов "), ("div-jv ", "div-ом "), ("html-rb ", "html-ки "), ("foobar-jv ", "foobar-ом ")] {
        assert_eq!(typed(&mut bundle, RUSSIAN, keys), meant);
    }
    // After an English word the layout is the program's choice, not the person's.
    assert_eq!(typed(&mut bundle, RUSSIAN, "cnfdbv SQL Server-f nen "), "ставим SQL Server-а тут ");
    // The Russian layout is on again after `SQL`, and the ending is Russian whatever the name.
    assert_eq!(typed(&mut bundle, RUSSIAN, "cnfdbv SQL zork-f "), "ставим SQL zork-а ");
    // Where the English one stays, a name the list does not hold tells nothing.
    let left_on = |settings: &SettingsStore| settings.write(DETECTION_LAYOUT_BACK, false, false).expect("in memory");
    assert_eq!(screens(&mut bundle, RUSSIAN, "cnfdbv SQL zork-f ", left_on).pop().expect("a key"), "ставим SQL zork-f ");
    // Typed on in the English layout the person chose for the part before: two letters no English part is written with. One letter
    // tells nothing there.
    assert_eq!(typed(&mut bundle, ENGLISH, "callback-jd "), "callback-ов ");
    assert_eq!(typed(&mut bundle, ENGLISH, "xl-s "), "xl-s ");
    bundle.clean();
}

#[test]
fn an_english_name_of_several_parts_stays_one() {
    let mut bundle = Bundle::load(None);
    for name in ["wi-fi ", "Wi-Fi ", "front-end ", "ng-repeat ", "justify-content ", "docker-compose ", "webpack-dev-server ", "ru-RU "] {
        assert_eq!(typed(&mut bundle, RUSSIAN, name), name);
        assert_eq!(typed(&mut bundle, ENGLISH, name), name);
    }
    bundle.clean();
}

#[test]
fn the_arrow_after_an_english_part_is_one() {
    let mut bundle = Bundle::load(None);
    assert_eq!(typed(&mut bundle, RUSSIAN, "this->name "), "this->name ");
    assert_eq!(typed(&mut bundle, RUSSIAN, "this-> "), "this-> ");
    bundle.clean();
}

#[test]
fn russian_words_joined_by_a_hyphen_stay_as_they_are() {
    let mut bundle = Bundle::load(None);
    for (keys, meant) in [("xnj-nj ", "что-то "), ("gj-heccrb ", "по-русски "), ("bp-pf ", "из-за "), ("rfrjq-yb,elm ", "какой-нибудь "), ("dt,-cfqn ", "веб-сайт ")] {
        let seen = screens(&mut bundle, RUSSIAN, keys, as_shipped);
        for (place, screen) in seen.iter().enumerate() {
            let wanted: String = meant.chars().take(place + 1).collect();
            assert_eq!(*screen, wanted, "{keys} after key {}", place + 1);
        }
        // Typed in the English layout they are put right, whatever stands before them.
        assert_eq!(typed(&mut bundle, ENGLISH, keys), meant);
        assert_eq!(typed(&mut bundle, ENGLISH, &format!("build {keys}")), format!("build {meant}"));
        // After an English word the program left the English layout on.
        assert_eq!(typed(&mut bundle, RUSSIAN, &format!("ghj PHP {keys}")), format!("про PHP {meant}"));
    }
    bundle.clean();
}

/// Two letters the list does not hold are told by the whole of their word: `ин-т` is an institute, and `by` a common English word.
#[test]
fn a_part_of_two_letters_the_list_does_not_hold_waits_for_the_end_of_its_word() {
    let mut bundle = Bundle::load(None);
    for (keys, meant) in [("by-n ", "ин-т "), ("ye;ty fb-fccbcntyn ", "нужен аи-ассистент ")] {
        assert_eq!(typed(&mut bundle, RUSSIAN, keys), meant);
    }
    bundle.clean();
}

#[test]
fn what_the_user_asked_for_goes_before_the_list_of_parts() {
    let mut bundle = Bundle::load(None);
    // An excluded word stays, and with the early switch off a part waits for the end of its word.
    let excluded: fn(&SettingsStore) = |settings| settings.write(EXCLUSIONS_WORDS, vec!["зрз".to_owned()], false).expect("in memory");
    assert_eq!(screens(&mut bundle, RUSSIAN, "php-rjl ", excluded).pop().expect("a key"), "зрз-код ");
    let late: fn(&SettingsStore) = |settings| settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    assert_eq!(screens(&mut bundle, RUSSIAN, "api-", late).pop().expect("a key"), "фзш-");
    // So does a part after the hyphen, in either layout.
    let parts: fn(&SettingsStore) = |settings| settings.write(EXCLUSIONS_WORDS, vec!["оы".to_owned(), "jd".to_owned()], false).expect("in memory");
    assert_eq!(screens(&mut bundle, RUSSIAN, "api-js ", parts).pop().expect("a key"), "api-оы ");
    assert_eq!(screens(&mut bundle, ENGLISH, "callback-jd ", parts).pop().expect("a key"), "callback-jd ");
    // So does a word a rule keeps, while the rules are on.
    for (on, left) in [(true, "зрз-код "), (false, "php-код ")] {
        let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
        session.core.settings.write(DETECTION_LEARNING, on, false).expect("in memory");
        session.core.learning.add_rule(LearnedRule { action: RuleAction::Keep, ..LearnedRule::new("зрз", 1, 0) }).expect("a rule");
        for key in "php-rjl ".chars() {
            let event = event(&session, key, true);
            session.tap(event);
        }
        assert_eq!(shown(&session), left);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The text typed in Telegram from the Russian layout, where the quote key is `@` of the English one.
fn telegram(bundle: &mut Bundle, english: &str) -> String {
    let mut session = bundle.session("Telegram", RUSSIAN, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    for key in english.chars() {
        let event = event(&session, key, true);
        session.tap(event);
    }
    let text = shown(&session);
    bundle.give_back(session);
    text
}

#[test]
fn a_quote_before_a_part_is_no_mention() {
    let mut bundle = Bundle::load(None);
    // No name of Telegram holds a hyphen. The first letters of `qr` take the quote along as `@`, and the hyphen brings it back.
    for (keys, meant) in [("@PHP-rjl@ ", "\"PHP-код\" "), ("@qr-", "\"qr-"), ("@qr-rjl@ ", "\"qr-код\" "), ("ghj @callback-jd@ ", "про \"callback-ов\" "), ("@wi-fi@ ", "\"wi-fi\" ")] {
        assert_eq!(telegram(&mut bundle, keys), meant, "{keys}");
    }
    // The quote stands before the first part, not before the one put right after it.
    assert_eq!(telegram(&mut bundle, "@Rjulf-addr "), "\"Когда-addr ");
    // A name stays a mention.
    assert_eq!(telegram(&mut bundle, "@john "), "@john ");
    bundle.clean();
}

#[test]
fn a_word_between_two_keys_of_the_quote_is_a_quotation() {
    let mut bundle = Bundle::load(None);
    for (keys, meant) in [("@docker@ ", "\"docker\" "), ("@docker!@ ", "\"docker!\" "), ("@docker@? gjnjv ", "\"docker\", потом "), ("crfxfq docker @swarm@ ", "скачай docker \"swarm\" ")] {
        assert_eq!(telegram(&mut bundle, keys), meant, "{keys}");
    }
    // Another sign after the word leaves the mention one.
    assert_eq!(telegram(&mut bundle, "ghbdtn @docker^ "), "привет @docker: ");
    // Whoever types in the English layout means `@`.
    assert_eq!(typed(&mut bundle, ENGLISH, "@docker@ "), "@docker@ ");
    bundle.clean();
}

#[test]
fn a_part_the_model_keeps_with_the_one_before_it_stays() {
    let mut bundle = Bundle::load(None);
    // Capitals are no Russian word by their letters alone, so the two parts are asked about as one, and the answer is no.
    assert_eq!(typed(&mut bundle, RUSSIAN, "cnfdbv php-DJ "), "ставим php-ВО ");
    // The sign typed after a part leaves it to the end of the word: a pause puts nothing right there.
    let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    for key in "api-rk.x!".chars() {
        let event = event(&session, key, true);
        session.tap(event);
    }
    session.idle(1.0);
    assert_eq!(shown(&session), "api-ключ!");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn where_the_program_corrects_nothing_early_a_part_waits_for_the_end_of_its_word() {
    let mut bundle = Bundle::load(None);
    let ways: [fn(&mut Session); 3] = [
        |session| session.core.settings.write(DETECTION_CONTEXT_AWARE, false, false).expect("in memory"),
        |session| session.core.settings.write(DETECTION_CONTEXT_POLICY, "off".to_owned(), false).expect("in memory"),
        |session| session.core.context_policy.model = None,
    ];
    for way in ways {
        let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
        way(&mut session);
        for key in "git-".chars() {
            let event = event(&session, key, true);
            session.tap(event);
        }
        assert_eq!(shown(&session), "пше-");
        session.tap(event(&session, ' ', true));
        bundle.give_back(session);
    }
    // A layout of a language the program does not know, and one language alone.
    for (group, left) in [(RUSSIAN, "зрз-"), (ENGLISH, "php-")] {
        let mut session = bundle.session("firefox", group, Vec::new());
        let models = session.core.models.clone();
        session.core.models.truncate(1);
        for key in "php-".chars() {
            let event = event(&session, key, true);
            session.tap(event);
        }
        assert_eq!(shown(&session), left);
        session.core.models = models;
        bundle.give_back(session);
    }
    // An excluded program is left alone, the arrow after a part as well.
    for (group, keys, left) in [(RUSSIAN, "php-rjl this-> ", "зрз-код ершы-Ю "), (ENGLISH, "callback-jd ", "callback-jd ")] {
        let excluded: fn(&SettingsStore) = |settings| settings.write(EXCLUSIONS_APPLICATIONS, vec!["firefox".to_owned()], false).expect("in memory");
        assert_eq!(screens(&mut bundle, group, keys, excluded).pop().expect("a key"), left);
    }
    bundle.clean();
}

#[test]
fn a_password_field_is_left_alone() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.backend.set_sensitive(true);
    for key in "php-rjl qr-rjl ".chars() {
        let event = event(&session, key, true);
        session.tap(event);
    }
    assert_eq!(shown(&session), "зрз-код йк-код ");
    assert!(session.backend.corrections().is_empty());
    bundle.give_back(session);
    // One the program hears of at the hyphen: the part stays as it stands there, and so does the layout.
    for (part, left, group) in [("git", "пше-", RUSSIAN), ("qr", "qr-", ENGLISH)] {
        let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        for key in part.chars() {
            let event = event(&session, key, true);
            session.tap(event);
        }
        session.backend.set_sensitive(true);
        session.tap(event(&session, '-', true));
        assert_eq!((shown(&session), session.backend.group()), (left.to_owned(), group));
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The text and the layout after the undo hotkey, pressed once `english` was typed from the Russian layout.
fn undone(bundle: &mut Bundle, english: &str) -> (String, i32) {
    let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    for key in english.chars() {
        let event = event(&session, key, true);
        session.tap(event);
    }
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    let left = (shown(&session), session.backend.group());
    bundle.give_back(session);
    left
}

#[test]
fn undo_puts_the_part_back_as_it_was_typed() {
    let mut bundle = Bundle::load(None);
    for (keys, back) in [
        // Right at the hyphen, a word later and in the middle of the part after it: the rest stays as it stands.
        ("api-", "фзш-"),
        ("api-rk.x ", "фзш-ключ "),
        ("api-rk.", "фзш-клю"),
        // Its first letters put the part right while it was typed.
        ("qr-", "йк-"),
        ("qr-rjl ", "йк-код "),
        // An English part follows this one more often, and the Russian one went back to its layout by its first letters.
        ("docker-j,hfp ", "вщслук-образ "),
    ] {
        assert_eq!(undone(&mut bundle, keys), (back.to_owned(), RUSSIAN), "{keys}");
    }
    bundle.clean();
}

#[test]
fn letters_pressed_before_the_hyphen_comes_up_are_typed_after_it() {
    let mut bundle = Bundle::load(None);
    for (first, rest, meant) in [("php-", "rjl ", "php-код "), ("wi-", "fi ", "wi-fi "), ("div-", "jv ", "div-ом ")] {
        let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        for key in first.chars().take(first.len() - 1) {
            let event = event(&session, key, true);
            session.tap(event);
        }
        let mut rest = rest.chars();
        let next = rest.next().expect("a letter");
        for (key, pressed) in [('-', true), (next, true), ('-', false), (next, false)] {
            let event = event(&session, key, pressed);
            session.backend.type_key(&event);
            session.handle(event);
        }
        for key in rest {
            let event = event(&session, key, true);
            session.tap(event);
        }
        assert_eq!(shown(&session), meant);
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn a_part_typed_on_in_the_english_layout_is_put_right_alone() {
    let mut bundle = Bundle::load(None);
    // The sign after the part goes with it, a pause is enough to put the part right, and Pause takes back the part alone.
    assert_eq!(typed(&mut bundle, ENGLISH, "mongo-cthdbcf/ "), "mongo-сервиса. ");
    let mut session = bundle.session("firefox", ENGLISH, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    for key in "mongo-cthdbcf".chars() {
        let event = event(&session, key, true);
        session.tap(event);
    }
    assert_eq!(shown(&session), "mongo-cthdbcf");
    session.idle(1.0);
    assert_eq!(shown(&session), "mongo-сервиса");
    // Pressed at once, Pause agrees with the correction made at a pause.
    session.idle(5.0);
    session.core.schedule_manual_conversion(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(shown(&session), "mongo-cthdbcf");
    bundle.give_back(session);
    bundle.clean();
}
