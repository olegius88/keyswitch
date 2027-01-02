//! Values used by the modules of this crate, each once, as in the Python's `constants` folder (the file each group
//! comes from is named on top of it).

use crate::settings_file::{HistoryLimit, setting_keys};
use crate::snippets::DatePart;

// ---- constants/units.py
pub const BYTES_PER_KIBIBYTE: u64 = 1024;
pub const BYTES_PER_MEBIBYTE: u64 = BYTES_PER_KIBIBYTE * BYTES_PER_KIBIBYTE;

// ---- constants/file_formats.py
/// Indentation of the settings and learning files the application keeps for the user.
pub const USER_DATA_JSON_INDENT: usize = 2;
/// Decimal places a correction's confidence keeps in the history file.
pub const HISTORY_CONFIDENCE_DECIMALS: i64 = 2;
/// `schema_version` of the learning file: 3 keeps a list of rules from the rule window; 2 and older
/// kept counters of manual conversions and forbidden directions, converted on first load.
pub const LEARNING_STORE_SCHEMA_VERSION: i64 = 3;
/// Name suffix of the copy an older learning file is kept as before it is converted.
pub const LEARNING_STORE_BACKUP_SUFFIX: &str = ".v2-backup";
/// A settings or learning file that could not be read is moved aside under its name, this suffix
/// and the local time in `UNREADABLE_FILE_TIME_FORMAT`, so the defaults saved next do not replace it.
pub const UNREADABLE_FILE_SUFFIX: &str = ".unreadable-";
pub const UNREADABLE_FILE_TIME_FORMAT: &str = "%Y%m%d-%H%M%S";
/// The confirmation threshold a learning file of schema 2 was used with unless the settings said
/// otherwise (the removed `detection.learning_confirmations` defaulted to it): a counter that reached
/// it acted as a rule and is carried over as one.
pub const LEGACY_RULE_CONFIRMATIONS_REQUIRED: i64 = 2;
/// The files the application keeps for the user: the settings in `config_dir()`, the rest in `data_dir()`.
pub const SETTINGS_FILE_NAME: &str = "config.json";
pub const HISTORY_FILE_NAME: &str = "history.jsonl";
pub const LEARNING_FILE_NAME: &str = "learning.json";
/// The abbreviations of the text expander and the text each expands into (`snippets::SnippetStore`).
pub const SNIPPETS_FILE_NAME: &str = "snippets.json";
pub const SNIPPETS_STORE_SCHEMA_VERSION: i64 = 1;
/// The file is written under this suffix first and then put in place of the old one, so that a write cut short leaves
/// the old file whole.
pub const SNIPPETS_WRITE_SUFFIX: &str = ".saving";
/// The longest text an abbreviation expands into, the content of the clipboard included, in characters.
pub const SNIPPET_MAX_CHARACTERS: usize = 4096;
/// The longest abbreviation, in characters. The engine keeps one character more of what was typed since the last space
/// (`EngineCore::snippet_keys`), to see what stands before the longest one.
pub const SNIPPET_TRIGGER_MAX_CHARACTERS: usize = 64;
/// The signs that may stand before an abbreviation that starts with a letter or a digit: opening brackets and quotes,
/// typed where a word begins (`("addr`). Any other sign there joins it to the word before (`ip_addr`, `my-addr`), and so
/// does one of these with a letter right before it (`don't`).
pub const SNIPPET_OPENING_SIGNS: [char; 9] = ['(', '[', '{', '"', '\'', '«', '„', '“', '‘'];
/// The placeholders of an expansion, each by its English and Russian name (`snippets::render_snippet`).
pub const SNIPPET_DATE_NAMES: [&str; 2] = ["date", "дата"];
pub const SNIPPET_TIME_NAMES: [&str; 2] = ["time", "время"];
pub const SNIPPET_DATETIME_NAMES: [&str; 2] = ["datetime", "датавремя"];
pub const SNIPPET_CLIPBOARD_NAMES: [&str; 2] = ["clipboard", "буфер"];
/// What `{date}`, `{time}` and `{datetime}` stand for, in the letters of `{date:…}` (`SNIPPET_DATE_FIELDS`).
pub const SNIPPET_DATE_FORMAT: &str = "DD.MM.YYYY";
pub const SNIPPET_TIME_FORMAT: &str = "HH:mm";
pub const SNIPPET_DATETIME_FORMAT: &str = "DD.MM.YYYY HH:mm";
/// The letters `{date:…}` replaces, the longest first, each with the part of the moment it stands for and the number of
/// digits it is written in.
pub const SNIPPET_DATE_FIELDS: [(&str, DatePart, usize); 7] = [
    ("YYYY", DatePart::Year, 4),
    ("YY", DatePart::ShortYear, 2),
    ("MM", DatePart::Month, 2),
    ("DD", DatePart::Day, 2),
    ("HH", DatePart::Hour, 2),
    ("mm", DatePart::Minute, 2),
    ("ss", DatePart::Second, 2),
];
/// The two-digit year of `YY` is the year modulo this.
pub const SNIPPET_SHORT_YEAR_MODULUS: i32 = 100;
/// The fewest characters of an abbreviation typed before its text is shown at the caret (`general.snippets_ghost`): one
/// letter starts too many words for the text of an abbreviation to stand by each of them.
pub const SNIPPET_GHOST_MIN_CHARACTERS: usize = 2;
/// The name of an abbreviation made of the selected text (`hotkeys.selection_snippet`) is its first letters and digits, at
/// least this many and at most that many (`snippets::proposed_triggers`).
pub const SNIPPET_NAME_MIN_CHARACTERS: usize = 2;
pub const SNIPPET_NAME_MAX_CHARACTERS: usize = 5;
pub const PERSONAL_WORDS_FILE_NAME: &str = "personal-words.json";
/// What the one-time hints remember (`ks_ui::hints`): the version that ran last and the hints already shown. It is
/// not a setting, so a reset of the settings shows none of them again.
pub const HINTS_FILE_NAME: &str = "hints.json";

// ---- constants/log_files.py
/// Decimal places kept when a probability, score or confidence is logged.
pub const LOGGED_SCORE_DECIMALS: i64 = 6;
/// Rotation budgets: (bytes per file, backup files), excluding the active file.
pub const DEFAULT_LOG_ROTATION: (u64, u64) = (BYTES_PER_MEBIBYTE, 2);
/// The diagnostics mode keeps more and larger files because a busy hour of typing fills megabytes.
pub const TECHNICAL_LOG_ROTATION: (u64, u64) = (5 * BYTES_PER_MEBIBYTE, 5);
/// Words that look like a password go into the log as stars (`log_privacy)`: a token of at least this many characters,
/// edge signs aside, that mixes letters and digits, the word right after one of these words in either layout, and the word
/// typed where the field asks for one: its last line has one of these words in it and ends with `LOG_PROMPT_END`. The
/// last few such words are remembered for the records that name them again (a correction, an edit).
pub const LOG_SECRET_MIN_CHARACTERS: usize = 8;
pub const LOG_SECRET_REMEMBERED_WORDS: usize = 16;
pub const LOG_SECRET_MARKERS: [&str; 8] =
    ["пароль", "пароля", "паролю", "паролем", "пароле", "password", "passwd", "passphrase"];
pub const LOG_PROMPT_END: char = ':';
/// What a field shows for each letter of a password typed into it.
pub const LOG_PROMPT_STARS: [char; 3] = ['*', '•', '●'];
/// The digits of a word with letters go into the log as zeros when it has this many of them, as those of a number do.
pub const LOG_HIDDEN_DIGITS: usize = 3;
/// What a technical record holds besides typed text, which the masking leaves as it is: the event's name, versions,
/// checksums, the application's name, the text of an error, the value of a setting and the states of the models and the
/// field reader.
pub const LOG_STRUCTURE_KEYS: [&str; 12] = [
    "event", "schema", "application", "backend", "build_platform", "intent_model", "context_model_status",
    "language_models", "field_reader_details", "field_reader_status", "error", "value",
];
pub const LOG_STRUCTURE_KEY_SUFFIXES: [&str; 5] = ["version", "sha256", "checksum", "_id", "path"];
/// The record's own word and its readings, masked when the word is a password by what stands before it.
pub const LOG_WORD_KEYS: [&str; 6] = ["original", "replacement", "literal_head", "alternatives", "word", "typed"];
/// The record of a finished word: after one that was a marker every record is of the password, until the next such record.
pub const LOG_WORD_EVALUATION_EVENT: &str = "word_evaluation";
/// The record of a word let go before it was finished.
pub const LOG_WORD_DISCARDED_EVENT: &str = "word_discarded";
/// The record of a word's first letters.
pub const LOG_EARLY_SWITCH_EVENT: &str = "early_switch_evaluation";

// ---- constants/text.py
/// The engine backs up simple single-key text edits; anything above the Basic Multilingual Plane is
/// composed text a backspace cannot safely undo alone.
pub const BASIC_MULTILINGUAL_PLANE_MAX_CODEPOINT: u32 = 0xFFFF;
/// A string setting value longer than this is shortened (with "...") before it is logged.
pub const LOGGED_SETTING_VALUE_MAX_CHARACTERS: usize = 80;
/// The longest selection a selection hotkey changes (layout, case, transliteration). The replacement is typed key by
/// key, so the bound keeps one press of the hotkey within a moment of typing, and it bounds the read too: UI
/// Automation, AT-SPI and the clipboard hand over no more than one character past it.
pub const SELECTION_COMMAND_MAX_CHARACTERS: usize = 1000;
/// A word counts as typed with Caps Lock on (`пРИВЕТ`: small first letter, capitals after it) only with at least this
/// many capitals after the first letter: shorter words of that shape are names written that way (`iOS`, `eSIM`), and
/// the case command takes them through its plain cycle.
pub const CAPS_LOCK_WORD_MIN_CAPITALS: usize = 4;

// ---- constants/typo.py
/// The personal dictionary (`personal_words.py)`: a word left as typed this many times is the user's own and never
/// corrected again; one whose correction the user took back is theirs at once.
pub const PERSONAL_WORD_MIN_COUNT: i64 = 2;
/// Most of the user's own words kept, and most words counted on their way there; past either, the entry used longest
/// ago goes. The file stays well under a mebibyte.
pub const PERSONAL_WORDS_MAX: usize = 20_000;
pub const PERSONAL_WORD_COUNTS_MAX: usize = 5_000;
/// A word is stored as the first hexadecimal digits of the SHA-256 of a per-installation salt and the word: 64 bits,
/// so two words of a full dictionary share a hash with odds below one in ten billion.
pub const PERSONAL_WORD_HASH_HEX_CHARACTERS: usize = 16;
/// Random bytes of the salt, drawn once per installation and kept in the same file.
pub const PERSONAL_WORD_SALT_BYTES: usize = 16;
pub const PERSONAL_WORDS_SCHEMA_VERSION: i64 = 1;

// ---- constants/detection.py
/// Most strokes the engine keeps for one word.
pub const MAX_WORD_STROKES: usize = 256;

// ---- constants/keyboard.py
/// Short label of each language layout group.
pub const LAYOUT_LABELS: [(i64, &str); 2] = [(0, "EN"), (1, "RU")];
/// Readable name of each language layout group.
pub const LAYOUT_NAMES: [(i64, &str); 2] = [(0, "английский (EN)"), (1, "русский (RU)")];

// ---- constants/settings_defaults.py
/// Default of `detection.minimum_length`; every fallback to the setting uses it.
pub const DEFAULT_MINIMUM_WORD_LENGTH: i64 = 3;
/// Default of detection.confidence; every fallback to the setting uses it.
pub const DEFAULT_CONFIDENCE_THRESHOLD: f64 = 2.0;
/// Default of `detection.pause_delay_seconds`; every fallback to the setting uses it. A word typed in the
/// wrong layout whose first letters the early switch cannot yet decide is converted after this pause, and
/// the user watching it waited the whole pause in the middle of the word: 1.5 s until schema 8.
pub const DEFAULT_PAUSE_DELAY_SECONDS: f64 = 0.7;
/// The pause delay schema 7 and older seeded the settings file with; such a file adopts the new default once.
pub const PREVIOUS_DEFAULT_PAUSE_DELAY_SECONDS: f64 = 1.5;
/// `detection.field_catch_up`: how long a correction may wait for an editor that shows a word a moment after its keys
/// (a browser or an Electron editor on Windows reports its text late), in milliseconds, or "off". A correction is made
/// only once the field shows the very word typed; one that never does is left as typed, as before the setting.
pub const FIELD_CATCH_UP_OFF: &str = "off";
pub const DEFAULT_FIELD_CATCH_UP: &str = "300";
/// Default of `detection.early_switch_min_length`; every fallback to the setting uses it.
pub const DEFAULT_EARLY_SWITCH_MIN_LENGTH: i64 = 2;
/// The minimum early-switch length schema 8 and older seeded the settings file with; such a file adopts the new default once.
pub const PREVIOUS_DEFAULT_EARLY_SWITCH_MIN_LENGTH: i64 = 4;
/// Default of history.limit; every fallback to the setting uses it.
pub const DEFAULT_HISTORY_LIMIT: i64 = 200;
/// Settings files written by schema 6 carry `early_switch: false` as the seeded default of
/// the releases that kept the early switch off; loading them adopts the new default once.
pub const EARLY_SWITCH_DEFAULT_SCHEMA_VERSION: i64 = 7;
/// Settings files written by schema 7 or older carry the old pause delay as its seeded default; loading
/// them adopts the shorter one once.
pub const PAUSE_DELAY_DEFAULT_SCHEMA_VERSION: i64 = 8;
/// Settings files written by schema 9 or older carry `early_switch_min_length: 4` as its seeded default; loading
/// them adopts `2` once so a model that supports 2–3-letter prefixes runs immediately on existing installs.
pub const EARLY_SWITCH_MIN_LENGTH_DEFAULT_SCHEMA_VERSION: i64 = 10;
/// The hotkeys that act on the selected text, by their names under `hotkeys`. A settings file written before they
/// existed gains them from the defaults when it is merged over them (`config::deep_merge`), so they need no schema
/// step of their own.
pub const HOTKEY_SELECTION_LAYOUT: &str = "selection_layout";
pub const HOTKEY_SELECTION_CASE: &str = "selection_case";
pub const HOTKEY_SELECTION_TRANSLITERATE: &str = "selection_transliterate";
/// The hotkey that keeps the selected text as a new abbreviation (`snippets::proposed_triggers` names it). None by
/// default: a key that went to the program until now is not taken from it by an update.
pub const HOTKEY_SELECTION_SNIPPET: &str = "selection_snippet";
pub const DEFAULT_SELECTION_SNIPPET_HOTKEY: &str = "";
/// `general.snippets_instant`: an abbreviation is replaced as soon as its last character is typed, with no space, sign,
/// Enter or Tab after it, unless the keys typed may still become a longer abbreviation or a word of a dictionary. Off by
/// default, so that an update changes nothing.
pub const DEFAULT_SNIPPETS_INSTANT: bool = false;
/// `general.snippets_ghost`: the beginning of an abbreviation typed shows its text at the caret, and Tab puts the text in.
/// Off by default, so that Tab does nothing new after an update.
pub const DEFAULT_SNIPPETS_GHOST: bool = false;
/// `detection.layout_switch_key`: the modifier that switches the layout when it is pressed and released alone, named as
/// every backend names it, or empty for none. None is the default, so that nobody who updates finds a lone Shift
/// switching the layout. Alt is not offered (a lone Alt opens the menu bar of a Windows program), and Caps Lock only where
/// the key can be kept from the system (`CAPS_LOCK_KEY`).
pub const DEFAULT_LAYOUT_SWITCH_KEY: &str = "";
/// `detection.layout_switch_key` naming either Shift: the left one and the right one each switch the layout.
pub const EITHER_SHIFT_KEY: &str = "Shift";
/// The two keys `EITHER_SHIFT_KEY` stands for.
pub const SHIFT_KEYS: [&str; 2] = ["Shift_L", "Shift_R"];
/// The keys a lone tap of which can be chosen: the two Shifts and the two Ctrls, named as every backend names them.
pub const SINGLE_TAP_KEYS: [&str; 4] = [SHIFT_KEYS[0], SHIFT_KEYS[1], "Control_L", "Control_R"];
/// `detection.layout_switch_key` naming Caps Lock. Pressed without Ctrl, Alt, Shift and Win it is kept from the system, which
/// would turn capitals on with it, so it works only where the backend can keep it (`InputBackend::keeps_caps_lock`:
/// Windows); elsewhere the value means no key. Shift+Caps Lock still turns capitals on and off.
pub const CAPS_LOCK_KEY: &str = "Caps_Lock";
pub const LAYOUT_SWITCH_KEYS: [&str; 6] =
    [EITHER_SHIFT_KEY, SINGLE_TAP_KEYS[0], SINGLE_TAP_KEYS[1], SINGLE_TAP_KEYS[2], SINGLE_TAP_KEYS[3], CAPS_LOCK_KEY];
/// `detection.convert_last_key`: the modifier that does what the conversion hotkey (`hotkeys.convert_last`) does when it is
/// pressed and released alone, from the four keys of `SINGLE_TAP_KEYS`, or empty for none, the default. One key is never
/// both: the settings windows refuse it, and the engine leaves a file that names one key twice (or a Shift where the layout
/// switch key is either Shift) to the layout switch key.
pub const DEFAULT_CONVERT_LAST_KEY: &str = "";
pub const CONVERT_LAST_KEYS: [&str; 4] = SINGLE_TAP_KEYS;
/// `detection.english_key` and `detection.russian_key`: the modifier that turns the English layout on, and the one that
/// turns the Russian layout on, when it is pressed and released alone, from the four keys of `SINGLE_TAP_KEYS`, or empty for
/// none, the default, so that an update changes nothing. A key is chosen in one setting of a lone tap at most, as the
/// conversion key is: a file that names one key twice leaves it to the first of the layout switch key, the conversion key,
/// the English key and the Russian key that names it.
pub const DEFAULT_ENGLISH_KEY: &str = "";
pub const DEFAULT_RUSSIAN_KEY: &str = "";
/// `detection.double_tap_converts`: two taps of the layout switch key in quick succession do what the conversion hotkey
/// does, or what the selection hotkey of the layout does when text is selected; the layout the first tap switched is taken
/// back first. Off by default, so that an update changes nothing; a new installation turns it on
/// (`NEW_INSTALLATION_SETTINGS`).
pub const DEFAULT_DOUBLE_TAP_CONVERTS: bool = false;
/// `detection.both_shifts_toggle`: both Shifts pressed together and released with no other key turn the automatic
/// switching off or on, as the hotkey `hotkeys.toggle` does, unless the system itself does something with that chord. Off
/// by default; a new installation turns it on.
pub const DEFAULT_BOTH_SHIFTS_TOGGLE: bool = false;
/// `general.hints`: the one-time hints about what the program can do (`ks_ui::hints`). A settings file written before
/// it existed gains it from the defaults, as the selection hotkeys do.
pub const HINTS_SETTING: &str = "general.hints";
/// `general.pointer_aside`: while the user types, the mouse pointer that covers the line typed on is moved off it, up where
/// the screen has room (`ks_ui::pointer_aside`). On by default: it acts only where the text typed would stand under the
/// pointer, never against the hand that moves the mouse, and never on the text itself.
pub const DEFAULT_POINTER_ASIDE: bool = true;
/// What a new installation of KeySwitch sets over the shipped defaults, on its first start
/// (`installation::give_new_installation_keys`): a lone tap of either Shift switches the layout, two taps convert the
/// word, both Shifts pause. The defaults themselves stay as they were, so that an update, with or without a settings
/// file, changes nothing; and the values are written into the new installation's settings file, so that a later change of
/// the defaults does not move them either.
pub const NEW_INSTALLATION_LAYOUT_SWITCH_KEY: &str = EITHER_SHIFT_KEY;
pub const NEW_INSTALLATION_DOUBLE_TAP_CONVERTS: bool = true;
pub const NEW_INSTALLATION_BOTH_SHIFTS_TOGGLE: bool = true;
/// `applications.remote_key_interval_ms`: the pause after each key of a correction typed into a window of a remote-control
/// or virtual-machine client on Windows (`ks_win::constants::REMOTE_INPUT_APPLICATIONS`), in milliseconds; 0 types it in
/// one burst, as every other window gets it. No settings window shows it. A correction typed in one call reached a Linux
/// desktop controlled through TeamViewer with letters lost and a later one repeated. 15 ms keeps a twelve-letter word
/// with its boundary (26 keys) under 0.4 s, and it is about one tick of the default system timer: a shorter pause was
/// no pause to count on before the high-resolution timer `thread::sleep` uses since Windows 10 1803.
pub const DEFAULT_REMOTE_KEY_INTERVAL_MS: i64 = 15;
/// `appearance.backdrop`, the background of the Windows settings window: the program's own opaque colours, or a material
/// Windows 11 draws behind the window (Mica, or Acrylic, which the window calls glass).
pub const APPEARANCE_BACKDROP_SOLID: &str = "solid";
pub const APPEARANCE_BACKDROP_MICA: &str = "mica";
pub const APPEARANCE_BACKDROP_ACRYLIC: &str = "acrylic";
/// `appearance.accent`, the accent colour of the Windows settings window: KeySwitch's own blue, the accent colour chosen in
/// Windows, or any other colour, stored as `#rrggbb`.
pub const APPEARANCE_ACCENT_KEYSWITCH: &str = "keyswitch";
pub const APPEARANCE_ACCENT_WINDOWS: &str = "windows";
/// Default of `appearance.window_scale`: how large the windows of KeySwitch are shown on Windows, in per cent of the size
/// the scale of the screen and the text size of Windows give them. The text a drop-down list stores, not a number, as
/// `detection.field_catch_up` is; the settings window has the list of them.
pub const DEFAULT_WINDOW_SCALE_PERCENT: &str = "100";
/// Settings the Python program never had. Each default leaves the engine as the Python's was in what the traces of the
/// Python's engine type (`detection.remember_retyped` acts only on a word converted, erased and typed again as first
/// typed, which none of them does; `applications.remote_key_interval_ms` is read by the Windows backend alone, and
/// `general.sound_file` by the desktop programs that play the correction sound and by their settings windows, never by
/// the engine; the engine never reads `appearance.backdrop`, `appearance.accent` and `appearance.window_scale`, the look of
/// the windows, nor `general.pointer_aside`, which the desktop programs act on), so those traces hold none of these keys and name the defaults without them
/// (`settings_diagnostics::defaults_sha256`).
pub const SETTINGS_SINCE_PYTHON: [&str; 20] = [
    DETECTION_LAYOUT_SWITCH_KEY.path(),
    DETECTION_CONVERT_LAST_KEY.path(),
    DETECTION_ENGLISH_KEY.path(),
    DETECTION_RUSSIAN_KEY.path(),
    DETECTION_DOUBLE_TAP_CONVERTS.path(),
    DETECTION_BOTH_SHIFTS_TOGGLE.path(),
    HINTS_SETTING,
    GENERAL_SNIPPETS.path(),
    GENERAL_SNIPPETS_INSTANT.path(),
    GENERAL_SNIPPETS_GHOST.path(),
    HOTKEYS_SELECTION_SNIPPET.path(),
    DETECTION_REMEMBER_RETYPED.path(),
    APPLICATIONS_REMOTE_KEY_INTERVAL_MS.path(),
    GENERAL_SOUND_FILE.path(),
    APPEARANCE_BACKDROP.path(),
    DETECTION_RESTORE_YO.path(),
    APPEARANCE_WINDOW_SCALE.path(),
    APPEARANCE_ACCENT.path(),
    GENERAL_POINTER_ASIDE.path(),
    DETECTION_LAYOUT_BACK.path(),
];
/// Their defaults are the ones Punto Switcher has for the same commands, so a user coming from it finds them where
/// the hands expect; none of them is taken by another hotkey here.
pub const DEFAULT_SELECTION_LAYOUT_HOTKEY: &str = "Shift+Pause";
pub const DEFAULT_SELECTION_CASE_HOTKEY: &str = "Alt+Pause";
pub const DEFAULT_SELECTION_TRANSLITERATE_HOTKEY: &str = "Alt+Scroll_Lock";
/// `hotkeys.convert_last`, the manual conversion and its double press that offers a rule: Pause.
pub const HOTKEY_CONVERT_LAST: &str = "convert_last";
pub const DEFAULT_CONVERT_LAST_HOTKEY: &str = "Pause";
/// A Mac keyboard has neither Pause nor Scroll Lock, and the macOS backend names no such key. There the conversion and
/// the selection hotkeys default to Control+Option with a letter, the modifiers of the shipped toggle and undo hotkeys.
/// `config::default_settings` puts them in place of the others on macOS.
pub const MACOS_HOTKEY_DEFAULTS: [(&str, &str); 4] = [
    (HOTKEY_CONVERT_LAST, "Ctrl+Alt+K"),
    (HOTKEY_SELECTION_LAYOUT, "Ctrl+Alt+L"),
    (HOTKEY_SELECTION_CASE, "Ctrl+Alt+U"),
    (HOTKEY_SELECTION_TRANSLITERATE, "Ctrl+Alt+T"),
];
/// The macOS defaults are schema 9: there the conversion hotkey became Control+Option+K, and a file of an older schema
/// that holds Pause, the seeded default, takes it once. The other systems keep Pause and stay at schema 8.
pub const MACOS_CONVERT_HOTKEY_SCHEMA_VERSION: i64 = 9;

/// Every setting of the program, one per line, in the order of `DEFAULT_SETTINGS`: the constant that names it, its variant
/// of `SettingChange`, the type its value has, and its dotted path. A setting added to `DEFAULT_SETTINGS` gets its line here
/// and nothing else: the test of the table in `settings_file` fails until both are there.
macro_rules! for_each_setting {
    ($with:ident) => {
        $with! {
            SCHEMA_VERSION, SchemaVersion, i64, "schema_version";
            ENABLED, Enabled, bool, "enabled";
            GENERAL_START_HIDDEN, GeneralStartHidden, bool, "general.start_hidden";
            GENERAL_CLOSE_TO_TRAY, GeneralCloseToTray, bool, "general.close_to_tray";
            GENERAL_AUTOSTART, GeneralAutostart, bool, "general.autostart";
            GENERAL_NOTIFICATIONS, GeneralNotifications, bool, "general.notifications";
            GENERAL_SOUND, GeneralSound, bool, "general.sound";
            GENERAL_SOUND_FILE, GeneralSoundFile, String, "general.sound_file";
            GENERAL_KEEP_HISTORY, GeneralKeepHistory, bool, "general.keep_history";
            GENERAL_HINTS, GeneralHints, bool, "general.hints";
            GENERAL_POINTER_ASIDE, GeneralPointerAside, bool, "general.pointer_aside";
            GENERAL_SNIPPETS, GeneralSnippets, bool, "general.snippets";
            GENERAL_SNIPPETS_INSTANT, GeneralSnippetsInstant, bool, "general.snippets_instant";
            GENERAL_SNIPPETS_GHOST, GeneralSnippetsGhost, bool, "general.snippets_ghost";
            DETECTION_LAYOUTS, DetectionLayouts, Vec<String>, "detection.layouts";
            DETECTION_LANGUAGE_MODELS, DetectionLanguageModels, Vec<String>, "detection.language_models";
            DETECTION_MINIMUM_LENGTH, DetectionMinimumLength, i64, "detection.minimum_length";
            DETECTION_CONFIDENCE, DetectionConfidence, f64, "detection.confidence";
            DETECTION_CORRECT_ON_PAUSE, DetectionCorrectOnPause, bool, "detection.correct_on_pause";
            DETECTION_PAUSE_DELAY_SECONDS, DetectionPauseDelaySeconds, f64, "detection.pause_delay_seconds";
            DETECTION_EARLY_SWITCH, DetectionEarlySwitch, bool, "detection.early_switch";
            DETECTION_EARLY_SWITCH_MIN_LENGTH, DetectionEarlySwitchMinLength, i64, "detection.early_switch_min_length";
            DETECTION_CORRECT_ON_SPACE, DetectionCorrectOnSpace, bool, "detection.correct_on_space";
            DETECTION_CORRECT_ON_ENTER, DetectionCorrectOnEnter, bool, "detection.correct_on_enter";
            DETECTION_CORRECT_ON_TAB, DetectionCorrectOnTab, bool, "detection.correct_on_tab";
            DETECTION_CORRECT_ON_PUNCTUATION, DetectionCorrectOnPunctuation, bool, "detection.correct_on_punctuation";
            DETECTION_RESPECT_MANUAL_LAYOUT, DetectionRespectManualLayout, bool, "detection.respect_manual_layout";
            DETECTION_LAYOUT_SWITCH_KEY, DetectionLayoutSwitchKey, String, "detection.layout_switch_key";
            DETECTION_CONVERT_LAST_KEY, DetectionConvertLastKey, String, "detection.convert_last_key";
            DETECTION_ENGLISH_KEY, DetectionEnglishKey, String, "detection.english_key";
            DETECTION_RUSSIAN_KEY, DetectionRussianKey, String, "detection.russian_key";
            DETECTION_DOUBLE_TAP_CONVERTS, DetectionDoubleTapConverts, bool, "detection.double_tap_converts";
            DETECTION_BOTH_SHIFTS_TOGGLE, DetectionBothShiftsToggle, bool, "detection.both_shifts_toggle";
            DETECTION_LAYOUT_BACK, DetectionLayoutBack, bool, "detection.layout_back";
            DETECTION_FIX_DOUBLE_CAPITALS, DetectionFixDoubleCapitals, bool, "detection.fix_double_capitals";
            DETECTION_AGGRESSIVE, DetectionAggressive, bool, "detection.aggressive";
            DETECTION_CONTEXT_AWARE, DetectionContextAware, bool, "detection.context_aware";
            DETECTION_CONTEXT_POLICY, DetectionContextPolicy, String, "detection.context_policy";
            DETECTION_CONTEXT_READ_FIELD, DetectionContextReadField, bool, "detection.context_read_field";
            DETECTION_HOLD_AFTER_CARET_MOVE, DetectionHoldAfterCaretMove, bool, "detection.hold_after_caret_move";
            DETECTION_FIELD_CATCH_UP, DetectionFieldCatchUp, String, "detection.field_catch_up";
            DETECTION_PROTECT_CODE, DetectionProtectCode, bool, "detection.protect_code";
            DETECTION_INTENT_MODEL_ENABLED, DetectionIntentModelEnabled, bool, "detection.intent_model_enabled";
            DETECTION_CORRECT_TYPOS, DetectionCorrectTypos, bool, "detection.correct_typos";
            DETECTION_CORRECT_TYPOS_ENGLISH, DetectionCorrectTyposEnglish, bool, "detection.correct_typos_english";
            DETECTION_RESTORE_YO, DetectionRestoreYo, bool, "detection.restore_yo";
            DETECTION_LEARNING, DetectionLearning, bool, "detection.learning";
            DETECTION_REMEMBER_RETYPED, DetectionRememberRetyped, bool, "detection.remember_retyped";
            DETECTION_INJECTED_INPUT, DetectionInjectedInput, bool, "detection.injected_input";
            HOTKEYS_TOGGLE, HotkeysToggle, String, "hotkeys.toggle";
            HOTKEYS_CONVERT_LAST, HotkeysConvertLast, String, "hotkeys.convert_last";
            HOTKEYS_UNDO, HotkeysUndo, String, "hotkeys.undo";
            HOTKEYS_SELECTION_LAYOUT, HotkeysSelectionLayout, String, "hotkeys.selection_layout";
            HOTKEYS_SELECTION_CASE, HotkeysSelectionCase, String, "hotkeys.selection_case";
            HOTKEYS_SELECTION_TRANSLITERATE, HotkeysSelectionTransliterate, String, "hotkeys.selection_transliterate";
            HOTKEYS_SELECTION_SNIPPET, HotkeysSelectionSnippet, String, "hotkeys.selection_snippet";
            APPLICATIONS_TELEGRAM_QUOTE_MENTION, ApplicationsTelegramQuoteMention, bool, "applications.telegram_quote_mention";
            APPLICATIONS_REMOTE_KEY_INTERVAL_MS, ApplicationsRemoteKeyIntervalMs, i64, "applications.remote_key_interval_ms";
            EXCLUSIONS_APPLICATIONS, ExclusionsApplications, Vec<String>, "exclusions.applications";
            EXCLUSIONS_WORDS, ExclusionsWords, Vec<String>, "exclusions.words";
            APPEARANCE_THEME, AppearanceTheme, String, "appearance.theme";
            APPEARANCE_BACKDROP, AppearanceBackdrop, String, "appearance.backdrop";
            APPEARANCE_ACCENT, AppearanceAccent, String, "appearance.accent";
            APPEARANCE_WINDOW_SCALE, AppearanceWindowScale, String, "appearance.window_scale";
            APPEARANCE_SHOW_INDICATOR, AppearanceShowIndicator, bool, "appearance.show_indicator";
            APPEARANCE_INDICATOR_STYLE, AppearanceIndicatorStyle, String, "appearance.indicator_style";
            UPDATES_CHECK_AUTOMATICALLY, UpdatesCheckAutomatically, bool, "updates.check_automatically";
            UPDATES_INSTALL_AUTOMATICALLY, UpdatesInstallAutomatically, bool, "updates.install_automatically";
            DIAGNOSTICS_TECHNICAL_LOGGING, DiagnosticsTechnicalLogging, bool, "diagnostics.technical_logging";
            HISTORY_LIMIT, HistoryLimit, HistoryLimit, "history.limit";
        }
    };
}
pub(crate) use for_each_setting;
for_each_setting!(setting_keys);

pub use shipped::DEFAULT_SETTINGS;

mod shipped {
#![expect(clippy::disallowed_types, clippy::disallowed_macros, clippy::disallowed_methods, reason = "the shipped settings are the literal JSON of the file they seed")]
use super::{
    APPEARANCE_ACCENT_KEYSWITCH,
    DEFAULT_BOTH_SHIFTS_TOGGLE, DEFAULT_DOUBLE_TAP_CONVERTS, DEFAULT_CONFIDENCE_THRESHOLD, DEFAULT_CONVERT_LAST_HOTKEY, DEFAULT_CONVERT_LAST_KEY, DEFAULT_EARLY_SWITCH_MIN_LENGTH, DEFAULT_FIELD_CATCH_UP, DEFAULT_HISTORY_LIMIT,
    DEFAULT_ENGLISH_KEY, DEFAULT_LAYOUT_SWITCH_KEY, DEFAULT_MINIMUM_WORD_LENGTH, DEFAULT_PAUSE_DELAY_SECONDS, DEFAULT_POINTER_ASIDE, DEFAULT_REMOTE_KEY_INTERVAL_MS, DEFAULT_RUSSIAN_KEY,
    DEFAULT_SELECTION_CASE_HOTKEY,
    DEFAULT_SELECTION_LAYOUT_HOTKEY, DEFAULT_SELECTION_SNIPPET_HOTKEY, DEFAULT_SELECTION_TRANSLITERATE_HOTKEY, DEFAULT_SNIPPETS_GHOST, DEFAULT_SNIPPETS_INSTANT,
    DEFAULT_WINDOW_SCALE_PERCENT, EARLY_SWITCH_MIN_LENGTH_DEFAULT_SCHEMA_VERSION, HOTKEY_CONVERT_LAST, HOTKEY_SELECTION_CASE, HOTKEY_SELECTION_LAYOUT, HOTKEY_SELECTION_SNIPPET,
    HOTKEY_SELECTION_TRANSLITERATE,
};
use serde_json::{json, Map, Value};
use std::sync::LazyLock;

/// The shipped settings; the persisted file is seeded from it and merged over it. Key order is the file's order.
pub static DEFAULT_SETTINGS: LazyLock<Map<String, Value>> = LazyLock::new(|| {
    let value = json!({
        "schema_version": EARLY_SWITCH_MIN_LENGTH_DEFAULT_SCHEMA_VERSION,
        "enabled": true,
        "general": {
            "start_hidden": true,
            "close_to_tray": true,
            "autostart": true,
            "notifications": true,
            "sound": false,
            "sound_file": "",
            "keep_history": true,
            // The one-time hints at the caret, the tray icon and in the settings window (HINTS_SETTING).
            "hints": true,
            // The mouse pointer moved off the line typed on (DEFAULT_POINTER_ASIDE).
            "pointer_aside": DEFAULT_POINTER_ASIDE,
            // Text expander: configured abbreviations expand into single- or multi-line templates.
            "snippets": true,
            // An abbreviation replaced as soon as it is typed whole, without a space after it (DEFAULT_SNIPPETS_INSTANT).
            "snippets_instant": DEFAULT_SNIPPETS_INSTANT,
            // The text of an abbreviation shown at the caret while it is typed, put in with Tab (DEFAULT_SNIPPETS_GHOST).
            "snippets_ghost": DEFAULT_SNIPPETS_GHOST,
        },
        "detection": {
            "layouts": ["us", "ru"],
            "language_models": ["en_US", "ru_RU"],
            "minimum_length": DEFAULT_MINIMUM_WORD_LENGTH,
            "confidence": DEFAULT_CONFIDENCE_THRESHOLD,
            "correct_on_pause": true,
            "pause_delay_seconds": DEFAULT_PAUSE_DELAY_SECONDS,
            // On by default since the context-v3 + prefix-v2 pair passed its sealed test in this mode
            // with no corruption of correctly typed text; one switch away in the settings.
            "early_switch": true,
            "early_switch_min_length": DEFAULT_EARLY_SWITCH_MIN_LENGTH,
            "correct_on_space": true,
            "correct_on_enter": true,
            "correct_on_tab": true,
            "correct_on_punctuation": true,
            "respect_manual_layout": true,
            "layout_switch_key": DEFAULT_LAYOUT_SWITCH_KEY,
            "convert_last_key": DEFAULT_CONVERT_LAST_KEY,
            "english_key": DEFAULT_ENGLISH_KEY,
            "russian_key": DEFAULT_RUSSIAN_KEY,
            "double_tap_converts": DEFAULT_DOUBLE_TAP_CONVERTS,
            "both_shifts_toggle": DEFAULT_BOTH_SHIFTS_TOGGLE,
            // The Russian layout comes back at the space after an English word the program put right in a Russian line (engine
            // `give_layout_back`).
            "layout_back": true,
            // A word kept in its layout and typed with two capitals at its start (`ПРивет`, `HEllo`) gets
            // its second letter lowercase when the lexicon knows the word so written (engine fix_double_capitals).
            "fix_double_capitals": true,
            "aggressive": true,
            "context_aware": true,
            "context_policy": "assist",
            "context_read_field": true,
            "hold_after_caret_move": true,
            "field_catch_up": DEFAULT_FIELD_CATCH_UP,
            "protect_code": true,
            "intent_model_enabled": true,
            // Typo correction at a word's boundary (typo_correction): one slip in a word nothing knows, undone when
            // one frequent word is far more likely than any other.
            "correct_typos": true,
            // English words are corrected too only when the user asks for it: in technical text and code an unknown
            // English word is more often an identifier than a slip (constants.typo.TYPO_ENGLISH_LOCALE).
            "correct_typos_english": false,
            // A Russian word written with ё alone gets it at its boundary (`ks_lang::yo`). Off: many write without ё on
            // purpose.
            "restore_yo": false,
            // Switching rules from the rule window act, and a double press of the conversion hotkey offers one.
            "learning": true,
            // A word the program converted by itself, erased with Backspace and typed again as it was first typed, in the
            // layout it was typed in, becomes a "keep" rule of the user's (engine `settle_erased_layout`).
            "remember_retyped": true,
            // Keys other programs inject (remote control, macros, on-screen keyboards) count as typing on this
            // keyboard. Off: the machine where they are typed has its own switcher, and waiting for their key-ups
            // held Enter back.
            "injected_input": false,
        },
        "hotkeys": {
            "toggle": "Ctrl+Alt+P",
            HOTKEY_CONVERT_LAST: DEFAULT_CONVERT_LAST_HOTKEY,
            "undo": "Ctrl+Alt+Z",
            HOTKEY_SELECTION_LAYOUT: DEFAULT_SELECTION_LAYOUT_HOTKEY,
            HOTKEY_SELECTION_CASE: DEFAULT_SELECTION_CASE_HOTKEY,
            HOTKEY_SELECTION_TRANSLITERATE: DEFAULT_SELECTION_TRANSLITERATE_HOTKEY,
            HOTKEY_SELECTION_SNIPPET: DEFAULT_SELECTION_SNIPPET_HOTKEY,
        },
        "applications": {
            // Per-application input conventions; see app_quirks.
            "telegram_quote_mention": true,
            // The pause after each key of a correction typed into a remote-control window (DEFAULT_REMOTE_KEY_INTERVAL_MS).
            "remote_key_interval_ms": DEFAULT_REMOTE_KEY_INTERVAL_MS,
        },
        "exclusions": {
            "applications": ["keepassxc", "1password", "bitwarden"],
            "words": [],
        },
        "appearance": {
            "theme": "system",
            "backdrop": "solid",
            "accent": APPEARANCE_ACCENT_KEYSWITCH,
            "window_scale": DEFAULT_WINDOW_SCALE_PERCENT,
            "show_indicator": true,
            "indicator_style": "letters",
        },
        "updates": {
            "check_automatically": true,
            "install_automatically": true,
        },
        "diagnostics": {
            "technical_logging": false,
        },
        "history": {"limit": DEFAULT_HISTORY_LIMIT},
    });
    value.as_object().cloned().expect("the defaults are a literal object above")
});
}
