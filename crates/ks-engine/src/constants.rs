//! The values the engine uses, each once, as in the Python's `constants` folder.

pub use ks_backend::constants::{HOOK_GAP_MS, INPUT_DELAY_LATE_MS, INPUT_DELAY_SLOW_CALLBACK_MS, INPUT_DELAY_UNSTAMPED_MS, POINTER_KEY_NAME, WHEEL_KEY_NAME};
pub use ks_config::constants::{
    CAPS_LOCK_KEY, CONVERT_LAST_KEYS, DEFAULT_CONVERT_LAST_KEY, DEFAULT_LAYOUT_SWITCH_KEY, EITHER_SHIFT_KEY, LAYOUT_SWITCH_KEYS, SHIFT_KEYS, SINGLE_TAP_KEYS,
};
pub use ks_context::constants::{
    CONTEXT_ACTION_FEATURE_VERSION, CONTEXT_TERM_FREQUENCY_BUCKET_BOUNDS, KEPT_CONTEXT_WORD_MAX_CHARACTERS,
    PLANNED_CONTEXT_WORD_MAX_CHARACTERS, PREFIX_MAX_CHARACTERS,
};

pub const CONFIDENCE_SETTING_MAX: f64 = 10.0;
pub const CONFIDENCE_SETTING_MIN: f64 = 0.5;
pub const DEFAULT_CONFIDENCE_THRESHOLD: f64 = 2.0;
pub const DEFAULT_EARLY_SWITCH_MIN_LENGTH: f64 = 2.0;
pub const DEFAULT_FIELD_CATCH_UP: &str = "300";
pub const FIELD_CATCH_UP_CHOICES: [&str; 5] = ["off", "100", "300", "500", "1000"];
pub const FIELD_CATCH_UP_OFF: &str = "off";
pub const DEFAULT_MINIMUM_WORD_LENGTH: f64 = 3.0;
pub const DEFAULT_PAUSE_DELAY_SECONDS: f64 = 0.7;
pub const EARLY_SWITCH_FALLBACK_MIN_LENGTH: usize = 3;
pub const EARLY_SWITCH_MIN_LENGTH_SETTING_MAX: f64 = 8.0;
pub const EARLY_SWITCH_MIN_LENGTH_SETTING_MIN: f64 = 2.0;
pub const MINIMUM_WORD_LENGTH_SETTING_MAX: f64 = 12.0;
pub const MINIMUM_WORD_LENGTH_SETTING_MIN: f64 = 2.0;
pub const PAUSE_DELAY_SETTING_MAX_SECONDS: f64 = 5.0;
pub const PAUSE_DELAY_SETTING_MIN_SECONDS: f64 = 0.3;
pub const SELECTION_HOTKEYS: [&str; 4] = ["selection_layout", "selection_case", "selection_transliterate", "selection_snippet"];
/// The signs that may stand right after the caret where a quote opens a mention: those that end a phrase or close a
/// bracket (`@name,`). Anything else glued there is the written text the quote opens (`mention_place`).
pub const MENTION_FOLLOWERS: &str = ",.!?:;)]}»…";
/// The most characters of the clipboard read to judge a paste after the `@` shown for a quote (`paste_after_mention`); a
/// clipboard that holds more is no name, and the field tells what it ends with.
pub const MENTION_PASTE_READ_MAX_CHARACTERS: usize = 4096;
pub const DOUBLE_CAPITALS: usize = 2;
/// The shortest word whose capitals `fix_double_capitals` fixes: three letters, where Shift is held too long most often
/// (`КАк`, `ТАк`, `ANd`).
pub const DOUBLE_CAPITALS_MIN_LETTERS: usize = 3;
/// From this many letters the frequency lexicon alone decides that a word is fixed; a shorter one must also be among the
/// words the prose of its language is full of (`DOUBLE_CAPITALS_SHORT_WORD_PROSE_MIN_COUNT`).
pub const DOUBLE_CAPITALS_LEXICON_MIN_LETTERS: usize = 4;
/// How often the prose of its language uses a word of fewer than `DOUBLE_CAPITALS_LEXICON_MIN_LETTERS` letters, at
/// least, for its capitals to be fixed. Three letters are as often an abbreviation with an ending, a unit or a plural of
/// an abbreviation, and the lexicon knows many of them in lowercase. In the Russian word lists of the Leipzig corpora
/// (ten corpora of a million sentences each) every three-letter token of the shape whose fixed form the prose counts
/// reach this often was a slip: 21 of them, from `ЧТо` (`что`, 671 941) to `ВНе` (5 094); those written so on purpose
/// stay below a half of it: `ОСи` for operating systems (`оси`, 1 835), `СШа` (591), units (`МГц` 56, `МВт` 0) and plurals
/// of abbreviations (`IDs` 5, `PCs` 0).
pub const DOUBLE_CAPITALS_SHORT_WORD_PROSE_MIN_COUNT: u64 = 5000;
pub const EARLY_SWITCH_CONFIDENCE: f64 = 15.0;
/// The model's share for a word as typed from which a longer word switched by its first keys is in doubt, and may go back.
pub const EARLY_SWITCH_DOUBT_SHARE: f64 = 0.2;
pub const ENGINE_EVENT_QUEUE_MAX_SIZE: usize = 4096;
pub const JOINED_PART_MIN_LETTERS: usize = 2;
/// The shortest part before a hyphen that is asked about right there though the list of parts holds none such.
pub const UNLISTED_PART_MIN_LETTERS: usize = 3;
/// The hyphens the parts of a word are decided at while it is typed (`part_ends_at`).
pub const PART_HYPHENS: [&str; 3] = ["-", "‐", "‑"];
/// The layouts a part before a hyphen is ended between: typed in the Russian one, an English word.
pub const HEAD_LAYOUT_NAMES: [&str; 2] = ["ru", "us"];
/// The model's action for a part before a hyphen that is right as typed.
pub const HEAD_KEPT_ACTION: &str = "keep";
/// The shortest name no list holds after which one letter is a Russian ending (`topic-и`): one of two or three letters goes on with a
/// letter as often (`xl-s`).
pub const ENDED_NAME_MIN_LETTERS: usize = 4;
/// The point of an arrow, `->`.
pub const ARROW_POINT: &str = ">";
/// Why a part of a joined word is of the language the list of parts names it in (`ks_lang::hyphen_parts`).
pub const LISTED_PART_REASON: &str = "часть составного слова из списка";
/// The layout a head has to be typed in for the parts of a token the model converts whole to be split
/// (`decide_joined_part`): the English one. An English term before a Russian word is common prose, typed with the term's
/// layout (`mongo-cthdbcf` is `mongo-сервиса`, 13.10.2026; `proxy-ghbkj;tybt` is `proxy-приложение`, 09.11.2026). A head
/// typed in the Russian layout that the model keeps when asked alone is mostly a short reading of an English term
/// (`црз-куппук` is `whp-regger` in the owner's typing, 09.11.2026; `мгу` is `vue`), and the whole token was right: there
/// the model's decision on the whole token stands.
pub const JOINED_HEAD_KEPT_GROUP: i64 = 0;
/// The head action logged when the head is not asked because the whole token's decision stands.
pub const JOINED_HEAD_UNASKED_ACTION: &str = "unasked";
/// The `ContextResult::decision_source` of an orthotactic-model conversion (`ContextPolicy::licensed`).
pub const ORTHO_DECISION_SOURCE: &str = "ortho_model";
/// The Russian layout group index in the engine's `[us, ru]` model pair.
pub const RUSSIAN_LAYOUT_GROUP: i64 = 1;
/// The probability of its Latin reading from which a word converted out of the Russian layout stays converted when the next
/// word goes the other way (`stays_converted`): the likelier reading of the two.
pub const LATIN_WORD_STAYS_PROBABILITY: f64 = 0.5;
/// The probability of its typed reading from which a word converted into Russian goes back when the next word goes the other way
/// (`stays_converted`): as sure as the model has to be to convert a word.
pub const RUSSIAN_WORD_LEAVES_PROBABILITY: f64 = 0.99;
/// The same of a word that Russian prose holds less than `KEPT_WORD_PROSE_MIN_COUNT` times and technical text not at all: the likelier reading of the two.
pub const RARE_RUSSIAN_WORD_LEAVES_PROBABILITY: f64 = 0.5;
/// The fewest letters of a word in capitals that stays converted out of the Russian layout on the likelier Latin reading
/// (`stays_converted`): one capital alone is a letter, which its own rules answer.
pub const CAPITALS_STAY_MIN_LETTERS: usize = 2;
/// How many characters the `field_contradiction` event shows after the caret, and beyond the length of the typed word before
/// it: the word and the one or two words around it.
pub const FIELD_CONTRADICTION_SHOWN_CHARACTERS: usize = 16;
/// Why a token typed right after a layout picked by hand stays as typed up to its last joining sign.
pub const MANUAL_LAYOUT_KEPT_REASON: &str = "раскладка выбрана вручную";
/// Why a word the engine turned at its space stays so when its space is typed again.
pub const TURNED_WORD_KEPT_REASON: &str = "слово уже исправлено на своём пробеле";
pub const KEPT_WORD_PROSE_MIN_COUNT: u64 = 500;
/// The fewest letters of a word typed in a layout picked by hand that its keys alone show to be a Russian one (`picked_layout_missed`).
pub const PICKED_LAYOUT_MISSED_MIN_LETTERS: usize = 4;
/// `manual_layout_source` of a layout that came back with the word a correction was undone for.
pub const CORRECTION_UNDONE_SOURCE: &str = "correction_undone";
/// The keys of the Russian words of one letter that stand between two names («и», «в») and that hardly anybody writes there in Latin letters. The
/// other Russian words of one letter stand there seldom, and their keys are names and variables too (`c`, `r`, `e`).
pub const LETTERS_BETWEEN_NAMES: [&str; 2] = ["b", "d"];
/// Of how many letters a token that ends with the key of `ё` is a word whatever its letters are (`word_parts::ends_with_yo`): a shorter one is
/// where texts write it (`её`), not `пё`.
pub const YO_WORD_MIN_LETTERS: usize = 3;
pub const KEPT_WORDS_TAKEN_ALONG: usize = 2;
pub const MAX_REMEMBERED_APPLICATION_CONTEXTS: usize = 32;
pub const NATURAL_SOURCE_BOUNDARY_MIN_CHARACTERS: usize = 4;
/// A token whose end the boundary model could not split is taken as a word and its signs when the other layout spells a
/// known word of at least this many letters. Shorter ones are as often a word and a sign (`vs.` is `мыю`).
pub const WHOLE_TOKEN_WORD_MIN_LETTERS: usize = 4;
pub const NATURAL_SOURCE_BOUNDARY_NGRAM_FLOOR: f64 = -0.25;
/// The keys of the letter `х` as the English layout types them: a bracket opened at the end of a word, which no text has.
pub const OPENING_BRACKETS: [&str; 2] = ["[", "{"];
/// The arrow of code (`node->next`), whose hyphen joins no words.
pub const CODE_ARROW: &str = "->";
/// The signs the keys of `Х` and `Б` type in the English layout: a word in capitals that ends in one of these letters is no
/// word and a sign, which opens something and ends nothing (`АЧХ` is `FX{`, `ГТБ` is `UN<`).
pub const OPENING_SIGNS_OF_CAPITALS: [&str; 2] = ["{", "<"];
pub const PAUSE_TRAILING_MAX_KEYS: usize = 8;
/// The longest run of letters a pause takes for the start of a word still being typed (`word_begun`); the shortest is
/// `PAUSE_WORD_START_LETTERS`, and as many words begin with either: `PAUSE_WORD_START_MIN_WORDS`, or fewer words that
/// the table of prose counts of the language holds `PAUSE_WORD_START_PROSE_MIN_COUNT` times together: `ес` begins 49 of
/// its words, met 675 158 times (`есть`, `если`), and `оши` 62 words met 159 972 times, while `сс` begins 95 met 79 167
/// times and `смы` 32 met 22 128 times.
pub const PAUSE_WORD_START_MAX_LETTERS: usize = 3;
pub const PAUSE_WORD_START_LETTERS: usize = 2;
pub const PAUSE_WORD_START_MIN_WORDS: u32 = 100;
pub const PAUSE_WORD_START_PROSE_MIN_COUNT: u64 = 100_000;
pub const REPLAYED_SIGNS_MIN_STEM_LETTERS: usize = 2;
pub const STRANDED_TERM_MAX_WORDS: usize = 3;
pub const TRUSTED_SHORT_WORD_MAX_LENGTH: usize = 2;
pub const UNSCORED_CORRECTION_CONFIDENCE: f64 = 99.0;
pub const LEGACY_RULE_CONFIRMATIONS_REQUIRED: i64 = 2;
pub const LOGGED_SCORE_DECIMALS: i64 = 6;
pub const PREFIX_MIN_CHARACTERS: usize = 4;
pub const BASIC_MULTILINGUAL_PLANE_MAX_CODEPOINT: u32 = 65535;
pub const ACTION_TIMEOUT_SECONDS: f64 = 2.0;
pub const CONTEXT_WAIT_SETTLE_MIN_SECONDS: f64 = 1.5;
/// How many pauses read the field again for a word whose field, read at its space, showed another text
/// (`engine/unread.rs`). The word still waits for the next word's read after them; a word converted long after it was
/// typed would change under the eyes of a person who has gone on reading.
pub const UNREAD_WORD_PAUSES: usize = 3;
pub const DOUBLE_CONVERT_PRESS_WINDOW_SECONDS: f64 = 0.5;
pub const ENGINE_LOOP_MAX_WAKE_SECONDS: f64 = 0.5;
pub const ENGINE_LOOP_MIN_WAKE_SECONDS: f64 = 0.01;
pub const ENGINE_SWITCH_GRACE_SECONDS: f64 = 1.5;
pub const ENGINE_WORKER_JOIN_TIMEOUT_SECONDS: f64 = 2.0;
/// How soon the engine's worker looks again at a file of the user that could not be read or written, and the longest it
/// waits after many tries that failed.
pub const USER_FILES_RETRY_SECONDS: f64 = 0.25;
pub const USER_FILES_RETRY_MAX_SECONDS: f64 = 8.0;
pub const FIELD_CATCH_UP_RETRY_SECONDS: f64 = 0.025;
pub const HOOK_SILENCE_MS: i64 = 10000;
pub const INPUT_DELAY_REPORT_INTERVAL_SECONDS: f64 = 60.0;
/// The mode of a plan made on the first letters of a word, before the word is over.
pub const EARLY_PLAN_MODE: &str = "early";
/// The mode of the correction of a word at the space or the sign that ended it.
pub const BOUNDARY_PLAN_MODE: &str = "boundary";
/// A line is Russian to the return of its layout (`give_layout_back`) while fewer than so many other words come to every Russian one, the
/// Latin ones and those no lexicon knows: `ставлю docker, nginx и redis на server` is, `He left his КМ in` is not.
pub const OTHER_WORDS_TO_A_RUSSIAN_ONE: usize = 2;
/// The mode of a boundary/action plan that rewrites unconverted late strokes left after an early switch.
pub const LATE_STROKE_COMMIT_MODE: &str = "late_stroke_commit";
/// Why a correction found keys it cannot take along (`EngineCore::late_refusal`): the Shift of the next capital, which it waits for.
pub const SHIFT_REFUSAL: &str = "shift";
/// The mode of a plan that replaces an abbreviation with its text (`engine/snippet.rs`): no correction, nothing to undo.
pub const SNIPPET_PLAN_MODE: &str = "snippet";
/// The key that puts in the text of an abbreviation shown at the caret (`general.snippets_ghost`), as every backend names
/// it; Shift+Tab (`ISO_Left_Tab` on X11, Tab with Shift elsewhere) goes on as it is.
pub const TAB_KEY_NAME: &str = "Tab";
/// What the text shown at the caret has in place of the clipboard's text (`{clipboard}`): the clipboard is read only when
/// the text goes in.
pub const SNIPPET_GHOST_CLIPBOARD: &str = "[буфер обмена]";
/// Why a Tab kept back went no further (`EngineCore::answer_deferred_action`): it put in the text shown at the caret.
pub const SNIPPET_TAB_TAKEN: &str = "snippet_tab";
/// What the notice at the caret says when the selection to add as an abbreviation could not be read.
pub const SNIPPET_UNREAD: &str = "Выделение не прочитано · сокращение не добавлено";
/// What the status line says of a selection with no letter or digit to name an abbreviation by, or whose names are all
/// taken (`snippets::chosen_trigger`).
pub const SNIPPET_UNNAMED: &str = "Сокращение не добавлено: в начале выделения нет букв для имени, или все имена уже заняты";
/// How many times a correction is tried where keys keep reaching the window ahead of it (`BackendError::Overtaken`). The first
/// attempt takes as long as the desktop does to switch the layout, the others a few milliseconds: a person presses one key in
/// that time, and only another program types on and on.
pub const CORRECTION_ATTEMPTS: usize = 3;
/// How long an Enter or Tab the hook keeps back waits behind the letters a correction types again for those letters to
/// come back through the hook, counted from the moment the correction has typed them. On Windows and Wayland they are
/// back by then; on macOS the event tap reports them a moment later. Letters that have not come back by then are not
/// waited for: the key goes on without them.
pub const LATE_KEYS_RETURN_SECONDS: f64 = 0.25;
/// How long a letter that did not come back in that time is still taken for one of those letters when it does come:
/// it stands before the Enter that went on without it, and is no letter of the line after that Enter. Short, because a
/// letter the person types in that time is taken for one of them too, and the word it begins is left as typed.
pub const LATE_KEYS_OWED_SECONDS: f64 = 0.5;
pub const LATE_STROKE_GRACE_SECONDS: f64 = 0.5;
/// How much of the end of a text an Enter was typed after is kept to tell a field that still shows it (`EngineCore::sent_text`).
pub const SENT_TEXT_CHARACTERS: usize = 32;
/// The layout switch key (`detection.layout_switch_key`) switches the layout, and the conversion key
/// (`detection.convert_last_key`) converts, when it comes up at most this long after it went down. Longer, it was held for
/// something else: a click, a selection, a key the person thought better of. The window of a double press of the
/// conversion hotkey (`DOUBLE_CONVERT_PRESS_WINDOW_SECONDS`) is as long: a quick press takes a person well under it.
pub const LAYOUT_TAP_MAX_SECONDS: f64 = 0.5;
/// Two taps of the layout switch key are a double tap (`detection.double_tap_converts`) when the second goes down at most
/// this long after the first did, as two presses of the conversion hotkey are a double press.
pub const LAYOUT_DOUBLE_TAP_SECONDS: f64 = DOUBLE_CONVERT_PRESS_WINDOW_SECONDS;
/// Two clicks of the pointer are one double click when the second goes down at most this long after the first
/// (`SelectionGesture::Clicks`), as two presses of the conversion hotkey are a double press.
pub const MULTI_CLICK_SECONDS: f64 = DOUBLE_CONVERT_PRESS_WINDOW_SECONDS;
/// The keys that select text with Shift held, as the backends name them (X11 names Page Up and Page Down `Prior` and
/// `Next`).
pub const SELECTION_MOVE_KEYS: [&str; 10] = ["Left", "Right", "Up", "Down", "Home", "End", "Page_Up", "Page_Down", "Prior", "Next"];
/// Both Shifts are a chord (`detection.both_shifts_toggle`) when the last of them comes up at most this long after the
/// first went down: the two keys of the chord are a tap of both, as quick as a tap of one.
pub const BOTH_SHIFTS_MAX_SECONDS: f64 = LAYOUT_TAP_MAX_SECONDS;
pub const LEARNING_PROMPT_TIMEOUT_SECONDS: f64 = 8.0;
pub const MANUAL_RELEASE_TIMEOUT_SECONDS: f64 = 3.0;
pub const PAUSE_CORRECTION_AGREEMENT_SECONDS: f64 = 1.5;
pub const STALE_PRESS_SECONDS: f64 = 3.0;
pub const UNDO_AVAILABLE_WINDOW_SECONDS: f64 = 10.0;
/// The most keys the undo hotkey types again after the word it puts back (`undo_across_words`): the signs and the boundary
/// after the word and what was typed since, three or four words. Every one of them is deleted and typed again while the
/// keyboard is held, and on X11, where nothing holds it, typed over whatever comes meanwhile.
pub const UNDO_REACH_MAX_KEYS: usize = 24;
/// The most keys typed after a word that wait with its correction (`unread_keys`), as many as the undo types again after a word: all of
/// them are deleted and typed again with it.
pub const UNREAD_KEYS_MAX: usize = UNDO_REACH_MAX_KEYS;
/// The mode of the plan that writes back the quote shown as `@` (`mention_write_back`).
pub const MENTION_HIDDEN_PLAN_MODE: &str = "mention_hidden";
/// A Backspace this soon after an automatic correction, and the Backspaces right after it, were pressed before the person
/// could read the corrected word: the edit is of the text as they typed it, often the slip just corrected. Erasing a
/// correction found wrong starts later, once the changed word is read. Such a run reaching a typo correction leaves the
/// word to be corrected as any word, not the person's to finish; reaching a change of layout, it remembers nothing of the
/// word typed again there (`note_backspace`).
pub const ERASE_UNSEEN_SECONDS: f64 = 0.6;
/// The signs, besides letters, digits and spaces, the undo hotkey types again after the word it puts back: those an editor
/// leaves as typed when they stand alone. Brackets and quotes are paired by editors, and `--` or `...` turned into a dash
/// or an ellipsis, so text holding them is not known by its keys.
pub const UNDO_REACH_SIGNS: &str = ".,!?:;-";
/// The signs of the Russian layout that stay as typed after an English word typed in it, in a line of Russian text
/// (`russian_signs`): their keys type `&`, `^` and `$` in the English layout, which no English word of such a line ends with.
pub const RUSSIAN_SIGNS_KEPT: [&str; 3] = ["?", ":", ";"];
/// The longest quotation whose first quote is typed again with its last one, where it came out as `@` (`"Power Style"` in Telegram).
pub const QUOTED_PHRASE_MAX_CHARACTERS: usize = 60;
/// The full stop of the Russian layout, the slash of the English one: which of the two was meant shows the key after it.
pub const RUSSIAN_FULL_STOP: &str = ".";
/// The least characters of such a word. `K&R` and `Q&A` are typed by the keys of the English layout, and one letter before
/// the sign does not tell them from a word and its question mark.
pub const RUSSIAN_SIGNS_MIN_WORD_CHARACTERS: usize = 2;
/// A word holding one of these is an address or a path: it may end with a slash of its own.
pub const PATH_SIGNS: [char; 6] = ['/', '\\', ':', '@', '_', '='];
/// The mode of the plan that types signs of the Russian layout again among words left as they stand (`kept_signs`).
pub const KEPT_SIGNS_PLAN_MODE: &str = "kept_signs";
/// The signs that open a quotation or a bracket before a word.
pub const OPENING_SIGNS: [char; 6] = ['"', '\'', '«', '(', '[', '{'];
/// The mode of the plan that types the signs of such a correction as the person typed them (`signs_back`).
pub const SIGNS_BACK_PLAN_MODE: &str = "signs_back";
/// The signs of the Russian layout such a plan types at the space or Enter after a word.
pub const KEPT_SIGNS_AT_A_SPACE: [&str; 2] = ["?", ":"];
/// Those typed again in a line without a Russian letter too.
pub const KEPT_SIGNS_IN_ANY_LINE: [&str; 4] = [":", ";", "\"", "?"];
/// The signs of the Russian layout no Russian word begins with, on the keys of signs an English name does: `$match` and `#include`.
/// The Russian layout of macOS has `%` on the key of the dollar.
pub const SIGNS_BEFORE_A_NAME: [(&str, &str); 3] = [(";", "$"), ("%", "$"), ("№", "#")];
/// The one before the number of an argument: `$1`.
pub const DOLLAR_KEYS: [(&str, &str); 2] = [(";", "$"), ("%", "$")];
/// Arrows, comparisons and brackets whose keys spell no Russian word: `-Ю` stands once in 8.5 million Russian messages and sentences, `=Ю`,
/// `Ю=`, `ХЪ` and `хъ` not at all, and `->`, `=>`, `>=`, `{}` and `[]` 15 thousand times. `{{` is not here: `ХХ` is the twentieth century.
pub const CODE_SIGNS: [&str; 14] = ["->", "=>", "<-", "-->", ">=", "<=", ">>", "<<", "<>", "{}", "[]", "}}", "{%", "%}"];
/// The same after an English token, where the layout was given back with its space: `> 5` and `{ x }` stand after one 601 and 720 times in
/// the messages counted, a colon by itself 540 times, `Ю`, `Х`, `Ъ` and `Ж` by themselves never. `<` and `{{` are not here: `Б` is a
/// mark and a variant, `ХХ` a century.
pub const CODE_SIGNS_AFTER_A_NAME: [&str; 5] = [">", ">>>", "{", "}", ":"];
/// So many full stops, and more, are an ellipsis.
pub const ELLIPSIS_LENGTH: usize = 3;
/// The mode of the plan of a typo correction (`typo_plan`), which Pause, the undo and the count of what follows ask about
/// (`CorrectionPlan::respells`).
pub const TYPO_PLAN_MODE: &str = "typo";
/// The mode of the plan that puts `ё` in a word (`yo_plan`); it is taken back as a typo correction is.
pub const YO_PLAN_MODE: &str = "yo";
/// The mode of the plan that converts a word together with its neighbours (`context_phrase_plan`).
pub const CONTEXT_PHRASE_PLAN_MODE: &str = "context_phrase";
pub const FIELD_READER_RETRY_DELAYS_SECONDS: [f64; 3] = [5.0, 15.0, 60.0];
/// A word typed after the caret was moved in a field that cannot be read is decided by itself from this many letters on
/// (`EngineCore::caret_unknown`). The caret is moved to finish a word more often than to begin one, so what counts is an
/// end of a word typed alone: of 1 000 ends of four and five letters typed in the Russian layout 20 were converted
/// (`егут`, `икуда`), of 1 036 longer ones of both languages none (23.12.2026).
pub const CARET_MOVED_WORD_LETTERS: usize = 6;
/// How a browser shows a space at the end of an editable element.
pub const NO_BREAK_SPACE: char = '\u{a0}';
pub const TYPO_ENGLISH_LOCALE: &str = "en_US";
pub const MILLISECONDS_PER_SECOND: f64 = 1000.0;

/// The other names a key of a hotkey goes by, casefolded: a hotkey of Pause also fires on a key named Break, as in the
/// Python version (`Hotkey::matches`), and a keyboard with either has the key (`Hotkey::problem`).
pub const HOTKEY_KEY_ALIASES: [(&str, &[&str]); 1] = [("pause", &["break"])];
/// The modifier keys by the names every backend gives them, casefolded: none of them is the key of a hotkey
/// (`Hotkey::problem`). The engine lets each key of `MODIFIER_KEYS` go before it looks at the hotkeys, Caps Lock and the
/// AltGr of X11 among them, so the two lists hold the same keys.
pub const HOTKEY_MODIFIER_KEYS: [&str; 12] = [
    "shift_l", "shift_r", "control_l", "control_r", "alt_l", "alt_r", "super_l", "super_r", "meta_l", "meta_r", "iso_level3_shift",
    "caps_lock",
];
/// What the settings window says of a hotkey that can never fire (`HotkeyProblem::message`).
pub const HOTKEY_NO_KEY_MESSAGE: &str =
    "Сочетанию нужна обычная клавиша: одни Ctrl, Alt, Shift и Super не срабатывают. Например, Ctrl+Alt+K";
pub const HOTKEY_SEVERAL_KEYS_MESSAGE: &str =
    "В сочетании может быть только одна обычная клавиша, остальные — Ctrl, Alt, Shift и Super. Например, Ctrl+Alt+K";
/// `HOTKEY_MESSAGE_KEY_PLACE` stands for the key as it was typed.
pub const HOTKEY_UNKNOWN_KEY_MESSAGE: &str =
    "Клавиши «{key}» программа не знает. Буквы и цифры пишутся латиницей, например Ctrl+Alt+K";
pub const HOTKEY_MESSAGE_KEY_PLACE: &str = "{key}";
/// What the settings window says of a key chosen for a lone tap that the other such setting has already
/// (`single_key_conflict`): `HOTKEY_MESSAGE_KEY_PLACE` stands for the key as the list names it, and
/// `SINGLE_KEY_MESSAGE_SETTING_PLACE` for the title of the setting that has it.
pub const SINGLE_KEY_TAKEN_MESSAGE: &str = "{key} уже выбран в настройке «{setting}»: одна клавиша не может делать два дела \
                                            сразу. Выберите другую клавишу или сначала выключите её там";
pub const SINGLE_KEY_MESSAGE_SETTING_PLACE: &str = "{setting}";
