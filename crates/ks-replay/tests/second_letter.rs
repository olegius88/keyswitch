//! The layout is switched at the second letter of a word where next to no word of the typed layout begins so (schema six of the
//! prefix model): `щк` begins no Russian word, and is `or` of `order`. The pair answers whatever becomes of its keys: the next one
//! may go down before the second is up, and the space too. The pair knows nothing of the word: at its end the model is asked about
//! all of it, and it comes out as it would without the switch. So do the first three and four keys of a word (`агт` is `fun`), those of
//! one in capitals and of a name led by a sign.
#![cfg(any(not(debug_assertions), coverage))]

use std::collections::BTreeMap;
use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DETECTION_EARLY_SWITCH, DETECTION_LAYOUT_BACK, DETECTION_RESPECT_MANUAL_LAYOUT};
use ks_context::prefix_model::PrefixModel;
use ks_context::prefix_schema::VersionedPrefixModel;
use ks_context::flat_table::WeightTable;
use ks_replay::harness::{reference_tree, Bundle, Session, KEYS};
use serde::Deserialize;

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;

/// The row of a pair that switches, of one whose words are met in both layouts, and of one that begins words of its own.
const SWITCHES: [f64; 4] = [-20.0, 7.0, 0.0, -20.0];
const WAITS: [f64; 4] = [-20.0, 1.0, 0.0, -20.0];
const STAYS: [f64; 4] = [-20.0, -7.0, 0.0, -20.0];

/// The pairs of the scenes: by the layout they are typed in, as it reads them.
const PAIRS: [(&str, [f64; 4]); 17] = [
    ("pair:1:щк", SWITCHES), ("pair:1:йк", SWITCHES), ("pair:1:пш", WAITS), ("pair:0:hf", SWITCHES), ("pair:1:ьн", SWITCHES), ("pair:0:th", SWITCHES), ("pair:0:yf", SWITCHES), ("pair:0:yt", SWITCHES),
    ("pair:1:цф", SWITCHES), ("pair:1:кф", SWITCHES), ("pair:1:зг", SWITCHES), ("pair:1:чф", SWITCHES), ("pair:1:зк", SWITCHES), ("pair:1:кг", SWITCHES), ("pair:1:шз", SWITCHES), ("pair:1:йп", SWITCHES), ("pair:1:до", STAYS),
];

/// The same for the starts of more keys, those in capitals and those of a name led by a sign.
const STARTS: [(&str, [f64; 4]); 12] = [
    ("pair:1:зрз", SWITCHES), ("pair:1:реез", SWITCHES), ("pair:1:дфи", SWITCHES), ("pair:1:цфо", SWITCHES), ("pair:0:tuj", SWITCHES), ("pair:1:ЗРЗ", SWITCHES), ("pair:1:ФЗШ", SWITCHES),
    ("pair:1:юпш", SWITCHES), ("pair:1:этщ", SWITCHES), ("pair:1:ине", SWITCHES), ("pair:1:цуи", SWITCHES), ("pair:1:срф", SWITCHES),
];

/// The weights of an artifact, by the names of its features.
#[derive(Deserialize)]
struct Artifact {
    weights: BTreeMap<String, [f64; 4]>,
}

/// The installed weights from the third letter on, and the pairs of the scenes at the second, with `more` rows.
fn model(more: &[(&str, [f64; 4])]) -> Arc<VersionedPrefixModel> {
    let path = reference_tree().join("resources/models/prefix_policy_v1.json");
    let Artifact { weights: mut rows } = ks_text::json::loads(std::fs::read(path).expect("the installed model")).expect("a model with weights");
    rows.retain(|name, _| !name.starts_with("pair:"));
    rows.extend(PAIRS.iter().chain(more).map(|(name, row)| ((*name).to_owned(), *row)));
    let weights = WeightTable::from_entries(rows.iter().map(|(name, row)| (name.as_str(), *row)));
    let thresholds = [[0.99, 0.99], [0.994, 0.9985], [0.994, 0.9985]];
    Arc::new(VersionedPrefixModel {
        model: PrefixModel { weights, version: "prefix-v6-000000000000".to_owned(), conversion_threshold: 0.9985 },
        feature_version: 6,
        thresholds: Some([0.994, 0.9985]),
        lexicon: Some(ks_lang::early_switch::PrefixLexicon::Held),
        minimum_characters: Some(2),
        length_thresholds: Some(thresholds),
    })
}

fn bundle() -> Bundle {
    let mut bundle = Bundle::load(None);
    bundle.set_prefix_model(Some(model(&[])));
    bundle
}

fn with_starts() -> Bundle {
    let mut bundle = Bundle::load(None);
    bundle.set_prefix_model(Some(model(&STARTS)));
    bundle
}

/// The key that types `letter` in either layout, the comma in the Russian one, or the key of this name.
fn event(session: &Session, letter: &str, pressed: bool) -> KeyEvent {
    let group = session.backend.group();
    let layout = usize::try_from(group).expect("a layout of the two");
    let typing = |shift: bool| KEYS.iter().find(|key| key.shift == shift && key.characters.iter().any(|character| character.to_string() == letter));
    let comma = || KEYS.iter().find(|key| letter == "," && key.characters[1] == ',');
    let Some(key) = comma().or_else(|| typing(false)).or_else(|| typing(true)) else {
        return KeyEvent { pressed, key_name: letter.to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() };
    };
    let strings = key.strings();
    let state = if key.shift { SHIFT_MASK } else { 0 };
    KeyEvent { pressed, keycode: key.keycode, key_name: key.characters[0].to_string(), character: strings[layout].clone(), characters: strings, group, state, ..KeyEvent::default() }
}

/// Keys going down and up in turn: `+щ` presses, `-щ` lets go, `щ` does both.
fn play(session: &mut Session, keys: &[&str]) -> (String, i32) {
    for key in keys {
        for (sign, pressed) in [("+", true), ("-", false)] {
            let letter = match key.strip_prefix(sign) {
                Some(letter) => letter,
                None if key.starts_with(['+', '-']) => continue,
                None => key,
            };
            session.advance(0.04);
            let event = event(session, letter, pressed);
            session.backend.type_key(&event);
            session.handle(event);
        }
        session.idle(0.02);
    }
    (session.backend.text().iter().collect(), session.backend.group())
}

/// A session where the English layout the program turned on for a word stays on after it, as it does after a word such as `visual` and
/// with the setting that gives the Russian one back turned off.
fn left_on(bundle: &mut Bundle, application: &str, group: i32) -> Session {
    let session = bundle.session(application, group, Vec::new());
    session.core.settings.write(DETECTION_LAYOUT_BACK, false, false).expect("in memory");
    session
}

/// What stands in the field after the keys, and the layout: typed after `before`, in the layout given.
fn typed(bundle: &mut Bundle, before: &str, group: i32, keys: &[&str]) -> (String, i32) {
    let mut session = left_on(bundle, "chat", group);
    for letter in before.chars() {
        play(&mut session, &[letter.to_string().as_str()]);
    }
    let result = play(&mut session, keys);
    bundle.give_back(session);
    result
}

/// The message as Enter sends it, held back until the word before it is settled.
fn sent(session: &mut Session) -> String {
    let group = session.backend.group();
    let enter = KeyEvent { pressed: true, deferred: true, key_name: "Return".to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.idle(0.2);
    session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
    session.backend.stop_watching_enter().expect("the Enter went on")
}

fn shown(text: &str, group: i32) -> (String, i32) {
    (text.to_owned(), group)
}

#[test]
fn a_pair_no_word_begins_with_is_switched_at_its_second_letter() {
    let mut bundle = bundle();
    assert_eq!(typed(&mut bundle, "", RUSSIAN, &["щ"]), shown("щ", RUSSIAN));
    assert_eq!(typed(&mut bundle, "", RUSSIAN, &["щ", "к"]), shown("or", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["щ", "к"]), shown("вот or", ENGLISH));
    // A pair met in both layouts waits for the third letter, and so do one that begins Russian words and one with no row at all.
    for (keys, text) in [(["п", "ш"], "вот пш"), (["д", "о"], "вот до"), (["м", "а"], "вот ма")] {
        assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &keys), shown(text, RUSSIAN));
    }
    // Nor is a pair asked about where nothing says that a word begins there: in a field that is not read, the keys may go on with one.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
    assert_eq!(play(&mut session, &["щ", "к"]), shown("щк", RUSSIAN));
    assert_eq!(play(&mut session, &[" ", "щ", "к"]).1, ENGLISH);
    bundle.give_back(session);
    // The same from the other layout.
    assert_eq!(typed(&mut bundle, "", ENGLISH, &["y", "f"]), shown("на", RUSSIAN));
    // A capital begins the same pair.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    assert_eq!(session.core.prefix_model.as_ref().and_then(|model| model.pair_converts("Щк", 1)), Some(true));
    assert_eq!(session.core.prefix_model.as_ref().and_then(|model| model.pair_converts("щкв", 1)), None);
    // Switched off, nothing is asked before the word ends.
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    assert_eq!(play(&mut session, &["щ", "к"]), shown("щк", RUSSIAN));
    bundle.give_back(session);
}

#[test]
fn the_pair_holds_when_the_next_key_comes_before_its_second_is_up() {
    let mut bundle = bundle();
    // The third letter: a model in doubt about three leaves it to the pair.
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["щ", "+к", "+в", "-к", "-в"]), shown("вот ord", ENGLISH));
    // And one that keeps the word as typed does not: `the`.
    assert_eq!(typed(&mut bundle, "", ENGLISH, &["t", "+h", "+e", "-h", "-e"]), shown("the", ENGLISH));
    // The space: the word is over, and goes with the switch it waited for.
    assert_eq!(typed(&mut bundle, "вход по ", RUSSIAN, &["й", "+к", "+ ", "-к", "- "]), shown("вход по qr ", ENGLISH));
    // Whatever the model makes of it, where no text writes the keys as they are.
    assert_eq!(typed(&mut bundle, "вход по ", RUSSIAN, &["й", "+п", "+ ", "-п", "- "]), shown("вход по qg ", ENGLISH));
    // One the model converts at its end goes as any such word does.
    assert_eq!(typed(&mut bundle, "проверь ", RUSSIAN, &["ш", "+з", "+ ", "-з", "- "]), shown("проверь ip ", ENGLISH));
    // The next word too, typed while the key of the last one is still down: the switch was not planned for it.
    assert_eq!(typed(&mut bundle, "open my ", ENGLISH, &["h", "+f", " ", "a", "t", " ", "-f"]), shown("open my hf at ", ENGLISH));
}

#[test]
fn a_word_of_the_pair_alone_is_asked_about_at_its_end() {
    let mut bundle = bundle();
    for keys in [&["h", "f", " "][..], &["h", "+f", "+ ", "-f", "- "]] {
        assert_eq!(typed(&mut bundle, "open my ", ENGLISH, keys), shown("open my hf ", ENGLISH), "{keys:?}");
    }
    // Two letters that are no word as typed stay switched, whatever the model makes of them.
    assert_eq!(typed(&mut bundle, "вход по ", RUSSIAN, &["й", "к", " "]), shown("вход по qr ", ENGLISH));
    // The signs after the word are no part of it: a full stop of the Russian layout is a slash where the switch left the keys.
    for (keys, text) in [(&["й", "к", "/"][..], "вход по qr."), (&["ь", "н", "ы", "й", "д", "/"], "вход по mysql.")] {
        let mut session = left_on(&mut bundle, "chat", RUSSIAN);
        for letter in "вход по ".chars() {
            play(&mut session, &[letter.to_string().as_str()]);
        }
        play(&mut session, keys);
        assert_eq!(sent(&mut session), text);
        bundle.give_back(session);
    }
}

#[test]
fn a_russian_word_that_begins_with_such_a_pair_comes_back_at_its_end() {
    let mut bundle = bundle();
    // What reads as no word in the other layout, one whose last key is a sign there among them (`ra[`).
    assert_eq!(typed(&mut bundle, "отчет по ", RUSSIAN, &["ц", "ф", "о"]), shown("отчет по waj", ENGLISH));
    assert_eq!(typed(&mut bundle, "отчет по ", RUSSIAN, &["ц", "ф", "о", " "]), shown("отчет по цфо ", RUSSIAN));
    assert_eq!(typed(&mut bundle, "наше ", RUSSIAN, &["к", "ф", "х", " "]), shown("наше кфх ", RUSSIAN));
    // One whose other reading holds a sign (`or[z`), and one no text it counts writes.
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["щ", "к", "х", "я", " "]), shown("вот щкхя ", RUSSIAN));
    assert_eq!(typed(&mut bundle, "учится в ", RUSSIAN, &["ц", "ф", "у", " "]), shown("учится в цфу ", RUSSIAN));
    // A word of either language (`pub`) which the model does not convert.
    assert_eq!(typed(&mut bundle, "не видно ни ", RUSSIAN, &["з", "г", "и", " "]), shown("не видно ни зги ", RUSSIAN));
    // Before the message is sent as well.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    for letter in "отчет по цфо".chars() {
        play(&mut session, &[letter.to_string().as_str()]);
    }
    assert_eq!(sent(&mut session), "отчет по цфо");
    bundle.give_back(session);
}

#[test]
fn a_word_the_switch_was_right_about_stays() {
    let mut bundle = bundle();
    let letters = |word: &str| word.chars().map(|letter| letter.to_string()).collect::<Vec<_>>();
    // One the model would have switched at a later letter as well; two that only read as Latin letters do, the second begun by its
    // pair alone; one with a digit inside; and a Russian word of the lexicon after an English one, which the model alone leaves.
    for (before, group, keys, text) in [
        ("поставь ", RUSSIAN, "зкщоусе ", "поставь project "), ("поставь ", RUSSIAN, "кгыеоы ", "поставь rustjs "), ("поставь ", RUSSIAN, "щкпаы ", "поставь orgfs "), ("поставь ", RUSSIAN, "щк7яйч ", "поставь or7zqx "),
        ("open ", ENGLISH, "ytn ", "open нет "), ("router.update ", ENGLISH, "ytn ", "router.update нет "),
    ] {
        let keys = letters(keys);
        assert_eq!(typed(&mut bundle, before, group, &keys.iter().map(String::as_str).collect::<Vec<_>>()), shown(text, 1 - group), "{text}");
    }
    // So does one the user has a rule for.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    session.core.learning.add_rule(ks_config::learning::LearnedRule::new("йк", 1, 0)).expect("a rule");
    for letter in "вход по йк ".chars() {
        play(&mut session, &[letter.to_string().as_str()]);
    }
    assert_eq!(session.backend.text().iter().collect::<String>(), "вход по qr ");
    session.core.learning.clear().expect("the rules cleared");
    bundle.give_back(session);
}

#[test]
fn two_letters_in_doubt_stand_till_the_next_word() {
    let mut bundle = bundle();
    // The next word, typed on in the layout the pair left, comes back into Russian, and the abbreviation with it.
    let words = ["ч", "ф", " ", "з", "а", "в", "т", "р", "а", " "];
    assert_eq!(typed(&mut bundle, "вчера был ", RUSSIAN, &words[..3]), shown("вчера был xa ", ENGLISH));
    assert_eq!(typed(&mut bundle, "вчера был ", RUSSIAN, &words), shown("вчера был чф завтра ", RUSSIAN));
    // So does a word the model converted at its end, as one of its own conversions: `yt` is `не` till the sentence goes on.
    let words = ["y", "t", " ", "a", "n", "d", " "];
    assert_eq!(typed(&mut bundle, "open ", ENGLISH, &words[..3]), shown("open не ", RUSSIAN));
    assert_eq!(typed(&mut bundle, "open ", ENGLISH, &words), shown("open yt and ", ENGLISH));
    // The key of the comma of the English layout, `б` in the Russian one, says which layout was meant.
    assert_eq!(typed(&mut bundle, "поменяй ", RUSSIAN, &["з", "к", "б", " "]), shown("поменяй pr, ", ENGLISH));
}

#[test]
fn a_backspace_leaves_the_layout_and_the_word_typed_again_as_it_was() {
    let mut bundle = bundle();
    // Whoever erases into the pair goes on in the layout that is shown.
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["щ", "к", "BackSpace"]), shown("вот o", ENGLISH));
    // Seen, erased and typed again in the layout of the first time, the two letters are what the person means.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    assert_eq!(play(&mut session, &["щ", "к"]), shown("or", ENGLISH));
    session.idle(1.0);
    play(&mut session, &["BackSpace", "BackSpace"]);
    session.select_layout(RUSSIAN);
    assert_eq!(play(&mut session, &["щ", "к"]), shown("щк", RUSSIAN));
    bundle.give_back(session);
}

#[test]
fn after_a_word_just_converted_the_pair_waits_for_its_end() {
    // `на` typed in the layout `git` left goes on as before the pairs: the question whether `git` stands is asked beside a word
    // that converts at its own end.
    let mut bundle = bundle();
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["п", "ш", "е", " "]), shown("вот git ", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["п", "ш", "е", " ", "y", "f"]), shown("вот git yf", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["п", "ш", "е", " ", "y", "f", " "]), shown("вот git на ", RUSSIAN));
    // Nor does it wait in a word typed in the layout the first one came from, where a layout picked by hand protects none.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    session.core.settings.write(DETECTION_RESPECT_MANUAL_LAYOUT, false, false).expect("in memory");
    play(&mut session, &["в", "о", "т", " ", "п", "ш", "е", " "]);
    session.select_layout(RUSSIAN);
    assert_eq!(play(&mut session, &["щ", "к"]), shown("вот git or", ENGLISH));
    bundle.give_back(session);
    // A word no next one can take back holds no pair.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    play(&mut session, &["в", "о", "т", " ", "п", "ш", "е", " "]);
    let word = session.core.provisional.as_mut().expect("a word open for the next one");
    word.plan = word.plan.replaced_with(|plan| plan.revisit = None);
    assert_eq!(play(&mut session, &["y", "f"]), shown("вот git на", RUSSIAN));
    bundle.give_back(session);
}

#[test]
fn a_start_of_three_or_four_keys_switches_as_a_pair_does() {
    let mut bundle = with_starts();
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["з", "р"]), shown("вот зр", RUSSIAN));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["з", "р", "з"]), shown("вот php", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["р", "е", "е"]), shown("вот рее", RUSSIAN));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["р", "е", "е", "з"]), shown("вот http", ENGLISH));
    // Without their rows the fitted weights wait at the same keys.
    let mut fitted = self::bundle();
    assert_eq!(typed(&mut fitted, "вот ", RUSSIAN, &["з", "р", "з"]), shown("вот зрз", RUSSIAN));
    fitted.clean();
    // Where nothing says that a word begins there, the keys may go on with one.
    for (keys, text, group) in [(&["з", "р", "з"][..], "зрз", RUSSIAN), (&["в", "о", "т", " ", "з", "р", "з"], "вот php", ENGLISH)] {
        let mut session = left_on(&mut bundle, "chat", RUSSIAN);
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        assert_eq!(play(&mut session, keys), shown(text, group));
        bundle.give_back(session);
    }
    // The next key may go down before the last of them is up, and the space that ends the word too.
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["д", "ф", "+и", "+у", "-и", "-у"]), shown("вот labe", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["з", "р", "+з", "+ ", "-з", "- "]), shown("вот php ", ENGLISH));
    bundle.clean();
}

#[test]
fn a_word_of_its_start_alone_is_asked_about_at_its_end() {
    let mut bundle = with_starts();
    // An abbreviation Russian text writes goes back at its end.
    assert_eq!(typed(&mut bundle, "отчет по ", RUSSIAN, &["ц", "ф", "о", " "]), shown("отчет по цфо ", RUSSIAN));
    // A name whose keys no text writes stays, a full stop of the Russian layout after it or not.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    for letter in "языка типа ".chars() {
        play(&mut session, &[letter.to_string().as_str()]);
    }
    play(&mut session, &["з", "р", "з", "/"]);
    assert_eq!(sent(&mut session), "языка типа php.");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_long_name_in_no_list_stays_where_the_model_hardly_doubts() {
    let mut bundle = with_starts();
    let letters = |word: &str| word.chars().map(|letter| letter.to_string()).collect::<Vec<_>>();
    for (before, keys, text) in [
        ("спроси у ", "срфепзе ", "спроси у chatgpt "),
        // Nor does the Russian word behind it take it back.
        ("спроси у ", "срфепзе про погоду ", "спроси у chatgpt про погоду "),
        // A Russian word as long, in no list either, goes back: the model keeps it.
        ("наш ", "цфошник ", "наш цфошник "),
    ] {
        let keys = letters(keys);
        assert_eq!(typed(&mut bundle, before, RUSSIAN, &keys.iter().map(String::as_str).collect::<Vec<_>>()).0, text);
    }
    bundle.clean();
}

#[test]
fn a_start_waits_after_a_word_just_converted() {
    let mut bundle = with_starts();
    // A name no text writes comes out in the other letters at its space, and goes back with the next word, which is Russian as well: the
    // keys of `его` leave that to the end of the word.
    let mut session = left_on(&mut bundle, "chat", RUSSIAN);
    for key in "гупшуп tuj ".chars() {
        play(&mut session, &[key.to_string().as_str()]);
    }
    assert_eq!(play(&mut session, &[]).0, "гупшуп его ");
    bundle.give_back(session);
    assert_eq!(typed(&mut bundle, "", ENGLISH, &["t", "u", "j"]), shown("его", RUSSIAN));
    bundle.clean();
}

#[test]
fn capitals_have_starts_of_their_own() {
    let mut bundle = with_starts();
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["Ф", "З"]), shown("вот ФЗ", RUSSIAN));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["Ф", "З", "Ш"]), shown("вот API", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["З", "Р", "З"]), shown("вот PHP", ENGLISH));
    // `цф` begins a row in small letters alone: the abbreviation stays.
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["Ц", "Ф", "О"]), shown("вот ЦФО", RUSSIAN));
    // Nor is the guard of code let go of where the typed letters are English ones.
    assert_eq!(typed(&mut bundle, "see ", ENGLISH, &["Y", "F"]), shown("see YF", ENGLISH));
    bundle.clean();
}

#[test]
fn a_name_led_by_a_sign_is_switched_with_the_sign() {
    let mut bundle = with_starts();
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["ю", "п"]), shown("вот юп", RUSSIAN));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["ю", "п", "ш"]), shown("вот .gi", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["ю", "п", "+ш", "+е", "-ш", "-е"]), shown("вот .git", ENGLISH));
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["э", "т", "щ"]), shown("вот 'no", ENGLISH));
    // The double quote is left to the end of the word, which closes it.
    assert_eq!(typed(&mut bundle, "вот ", RUSSIAN, &["Э", "т", "щ"]), shown("вот Этщ", RUSSIAN));
    bundle.clean();
}

/// The comma of the Russian layout is a question mark where a start put the English one on, and comes back with the next word: after a
/// bracket too, whose key is a Russian letter and which is split off the word it closes, and after a last part asked by itself.
#[test]
fn a_comma_after_a_bracket_or_a_part_comes_back_with_the_next_word() {
    let mut bundle = with_starts();
    for (keys, text) in [("инеу[], потом ", "верни byte[], потом "), ("цуи/client, потом ", "верни web/client, потом ")] {
        let mut session = left_on(&mut bundle, "chat", RUSSIAN);
        for key in format!("верни {keys}").chars() {
            play(&mut session, &[key.to_string().as_str()]);
        }
        session.idle(1.0);
        assert_eq!(play(&mut session, &[]).0, text);
        bundle.give_back(session);
    }
    bundle.clean();
}
