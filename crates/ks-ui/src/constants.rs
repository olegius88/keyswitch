//! The numbers the shared window model uses (`constants/settings_defaults.py`, constants/updates.py).
pub const NUMBER_DISPLAY_DECIMAL_PLACES: i32 = 2;
pub const APPLICATION_CAPTURE_DELAY_MS: u32 = 3000;
/// The interval between automatic update checks.
pub const UPDATE_CHECK_INTERVAL_MS: u32 = 6 * 3600 * 1000;
pub const HISTORY_LIMIT_SETTING_MIN: f64 = 10.0;
pub const HISTORY_LIMIT_SETTING_MAX: f64 = 5000.0;
pub const HISTORY_LIMIT_SETTING_STEP: f64 = 10.0;
pub const CONFIDENCE_SETTING_STEP: f64 = 0.1;
pub const PAUSE_DELAY_SETTING_STEP_SECONDS: f64 = 0.1;
/// The first Windows that draws a system backdrop behind a whole window (`DWMWA_SYSTEMBACKDROP_TYPE`, Windows 11 22H2):
/// the version `RtlGetVersion` reports (Windows 11 still reports 10) and its build.
pub const WINDOWS_BACKDROP_MIN_MAJOR: u32 = 10;
pub const WINDOWS_BACKDROP_MIN_BUILD: u32 = 22_621;
/// The colour key of the settings window's layers over Mica, light and dark scheme: one step off the plain colour Mica
/// shows in a window that is not in front (#F3F3F3 and #202020 on Windows 11 build 26200), so that no grey a control
/// paints falls on it by chance.
pub const WINDOWS_MICA_KEY_LIGHT: [u8; 3] = [0xf3, 0xf3, 0xf4];
pub const WINDOWS_MICA_KEY_DARK: [u8; 3] = [0x20, 0x20, 0x21];
/// The same over Acrylic: one step off the plain colour Windows 11 build 26200 shows for it where it draws no effects
/// (#D3D3D3 light, #545454 dark).
pub const WINDOWS_ACRYLIC_KEY_LIGHT: [u8; 3] = [0xd3, 0xd3, 0xd4];
pub const WINDOWS_ACRYLIC_KEY_DARK: [u8; 3] = [0x54, 0x54, 0x55];
/// The default conversion hotkey as the texts of this system name it: a Mac keyboard has no Pause, and the macOS
/// default is Control+Option+K (`ks_config::constants::MACOS_HOTKEY_DEFAULTS`).
pub const CONVERT_HOTKEY_NAME: &str = if cfg!(target_os = "macos") { "Control+Option+K" } else { "Pause" };

// ---- the correction sound
/// The longest a correction sound plays, on every system: a longer file is cut off there, and the next correction cuts
/// off the sound before it.
pub const CORRECTION_SOUND_LONGEST_SECONDS: u64 = 5;
/// The longest file name `PlaySound` of Windows takes: 256 characters with the terminating NUL
/// (https://learn.microsoft.com/en-us/previous-versions/dd743680(v=vs.85)).
pub const WINDOWS_SOUND_PATH_MAX_CHARACTERS: usize = 255;
/// What a settings window shows for an empty `general.sound_file`.
pub const SOUND_DEFAULT_LABEL: &str = "Системный звук";
/// How much of a sound file the Windows check reads to find the RIFF WAVE header and the `fmt ` chunk `PlaySound` needs.
/// `fmt ` comes before `data`, and the chunks that may stand before it (`JUNK`, `bext`) are far shorter.
pub const WINDOWS_SOUND_HEADER_BYTES: u64 = 65_536;
/// The start of a RIFF WAVE file (`RIFF`, its size, `WAVE`), and the id or the size at the head of each chunk after it.
pub const RIFF_WAVE_HEADER_BYTES: usize = 12;
pub const RIFF_FIELD_BYTES: usize = 4;
/// The shortest body of a `fmt ` chunk: `PCMWAVEFORMAT`, 16 bytes.
pub const WAVE_FORMAT_MIN_BYTES: u32 = 16;

/// The value of `appearance.indicator_style` that shows the layout as a flag.
pub const INDICATOR_STYLE_FLAGS: &str = "flags";
/// The flags of the pair's groups (EN/US, RU) where the indicator is text, the menu bar of macOS: the same two as the
/// pictures of the other platforms.
pub const LAYOUT_FLAGS: [(i64, &str); 2] = [(0, "\u{1f1fa}\u{1f1f8}"), (1, "\u{1f1f7}\u{1f1fa}")];

// ---- the one-time hints (`hints`)
/// A hint at the caret waits until no key has been pressed for this long, so that it never appears in the middle of a
/// word.
pub const HINT_TYPING_SETTLE_SECONDS: f64 = 1.0;
/// It waits no longer than this for the typing to stop; then it stays unshown until the next event of its kind.
pub const HINT_SETTLE_WAIT_MAX_SECONDS: f64 = 6.0;
/// Hints are shown no more often than this, and no more of them than this in a calendar day; the cards in the settings
/// window, which only show while the user looks at the window, are not counted.
pub const HINT_QUIET_SECONDS: f64 = 600.0;
pub const HINTS_PER_DAY_MAX: i64 = 3;
/// A hint nobody closes goes after this long: at the caret, and near the tray icon.
pub const HINT_CARET_TIMEOUT_SECONDS: f64 = 12.0;
pub const HINT_TRAY_TIMEOUT_SECONDS: f64 = 20.0;
/// The longest text of a hint, with the shipped hotkeys put in: two or three lines of a card `HINT_CARD_WIDTH_PIXELS`
/// wide.
pub const HINT_TEXT_MAX_CHARACTERS: usize = 160;
pub const HINT_CARD_WIDTH_PIXELS: i32 = 460;
/// The first hint of a new installation comes this long after the engine started, the news of an update this long after
/// the program did.
pub const HINT_FIRST_START_DELAY_SECONDS: f64 = 5.0;
pub const HINT_WHATS_NEW_DELAY_SECONDS: f64 = 30.0;
/// The hint on the double press of the conversion hotkey is dropped as found out when a rule prompt follows a manual
/// conversion within this long.
pub const HINT_RULE_PROMPT_FOUND_SECONDS: f64 = 2.0;
/// A hint at the caret that could not be placed this many times running is shown near the tray icon instead.
pub const CARET_FALLBACK_AFTER_ATTEMPTS: i64 = 3;
/// The corrections a hint waits for.
pub const AUTOMATIC_CORRECTIONS_FOR_PAUSE_HINT: i64 = 5;
pub const AUTOMATIC_CORRECTIONS_FOR_NOTIFICATIONS_HINT: i64 = 3;
pub const AUTOMATIC_CORRECTIONS_FOR_HISTORY_HINT: i64 = 10;
pub const MANUAL_CONVERSIONS_FOR_SELECTION_HINT: i64 = 3;
/// How often a platform asks the hints what to show while one waits or is on screen.
pub const HINT_TICK_INTERVAL_MS: u32 = 250;
/// `schema_version` of `hints.json` (`ks_config::constants::HINTS_FILE_NAME`).
pub const HINTS_SCHEMA_VERSION: i64 = 1;
/// The first characters of a UTC timestamp (`2026-11-07T10:00:00+00:00`): its date, the day the daily limit counts.
pub const TIMESTAMP_DATE_CHARACTERS: usize = 10;
/// The release that brought the hints themselves, and the one that brought the layout switch key a hint of news is about.
pub const HINTS_INTRODUCED_VERSION: &str = "0.71.0";
pub const LAYOUT_SWITCH_KEY_VERSION: &str = "0.70.0";
/// The release that tells of a word left as typed for a layout picked by hand.
pub const KEPT_BY_CHOICE_VERSION: &str = "0.74.0";
/// The release that gives a new installation the Shift keys, and tells it of them in its first hint.
pub const SHIFT_KEYS_VERSION: &str = "0.75.0";
/// What the notice at the caret says when both Shifts turned the automatic switching off or on (the words of the tray
/// menu's item), and how long it stays.
pub const AUTO_SWITCH_OFF_NOTICE: &str = "Автопереключение выключено";
pub const AUTO_SWITCH_ON_NOTICE: &str = "Автопереключение включено";
pub const AUTO_SWITCH_NOTICE_SECONDS: f64 = 2.0;
/// The release that remembers a word erased and typed again after a change of layout, and says so.
pub const REMEMBERED_WORD_VERSION: &str = "0.75.0";
/// The longest word the notice of a remembered word names whole; a longer one is cut short with an ellipsis.
pub const REMEMBERED_WORD_SHOWN_MAX_CHARACTERS: usize = 24;
/// The longest text of an abbreviation the list of abbreviations shows in its row, its lines joined; a longer one is cut
/// short with an ellipsis.
pub const SNIPPET_PREVIEW_MAX_CHARACTERS: usize = 60;
/// The cards of abbreviations at the caret (`hints::controller`): the text of one begun, which Tab puts in
/// (`general.snippets_ghost`), and one just made of the selected text, with the other names it may have
/// (`hotkeys.selection_snippet`); how long the second stays.
pub const SNIPPET_GHOST_TITLE: &str = "Tab — подставить";
pub const SNIPPET_ADDED_TITLE: &str = "Сокращение добавлено";
pub const SNIPPET_OTHER_NAMES: &str = "Другое имя:";
pub const SNIPPET_ADDED_NOTICE_SECONDS: f64 = 15.0;
/// The range of the «Text size» of Windows (Settings, Accessibility, Text size) as a factor: «The value ranges from 1 to
/// 2.25» (`UISettings.TextScaleFactor`,
/// https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.uisettings.textscalefactor).
pub const TEXT_SCALE_FACTOR_MIN: f64 = 1.0;
pub const TEXT_SCALE_FACTOR_MAX: f64 = 2.25;
/// The least contrast (WCAG 2) of the accent colour of the settings window to the ground it lies on: an own colour as light
/// or as dark as the ground is told from it, and the colours Windows offers stay as they are.
pub const ACCENT_CONTRAST_MIN: f64 = 1.5;
/// The least contrast of the white tick and the white name of the open page to the accent colour they stand on, "at least 3:1"
/// (WCAG 2.2, 1.4.11 Non-text Contrast); on a lighter accent colour they are dark.
pub const ON_ACCENT_CONTRAST_MIN: f64 = 3.0;
/// How strong the accent colour lights the page of the sidebar the pointer is at, as a part of 255.
pub const NAVIGATION_HOVER_OPACITY: u8 = 72;
/// The sizes of its windows KeySwitch offers on Windows (`appearance.window_scale`), in per cent of the size the scale of
/// the screen and the text size of Windows give them; the first is that size itself.
pub const WINDOW_SCALE_PERCENTS: [u32; 6] = [100, 110, 125, 150, 175, 200];

// ---- the mouse pointer kept off the line typed on (`pointer_aside`)
/// How long after a key the text is looked at: by then most programs have drawn the letter and moved the caret.
pub const POINTER_KEY_SETTLE_SECONDS: f64 = 0.05;
/// The pointer is moved only when the hand has let it stand for this long: whoever moves the mouse has it.
pub const POINTER_STILL_SECONDS: f64 = 0.5;
/// How often a field is asked where its caret is while keys are typed: with the pointer near the line, and with it further
/// off than the text comes meanwhile.
pub const POINTER_ASK_NEAR_SECONDS: f64 = 0.2;
pub const POINTER_ASK_FAR_SECONDS: f64 = 1.0;
/// A field that does not say where its caret is, is asked again no sooner than this; no field is left alone for longer.
pub const POINTER_ASK_UNKNOWN_SECONDS: f64 = 1.0;
/// A field slow to answer is left alone for this many times as long as its answer took: a fifth of the time at most goes on
/// asking. The first answer of a program can take a second, and the text goes on under the pointer meanwhile: the rest is
/// no longer than that of a field that does not answer.
pub const POINTER_ASK_REST_FACTOR: f64 = 4.0;
/// The last letters typed are looked at once more within this long: a program that draws late has them by then.
pub const POINTER_LAST_LOOK_SECONDS: f64 = 0.5;
/// What of the line has to be seen, in heights of the line: the last letters typed, and the room of the next ones.
pub const POINTER_SEEN_BEHIND_LINES: f64 = 3.0;
pub const POINTER_SEEN_AHEAD_LINES: f64 = 3.0;
/// Further from the line than this, in heights of the line, the pointer counts as far (`POINTER_ASK_FAR_SECONDS`).
pub const POINTER_FAR_DOWN_LINES: f64 = 3.0;
pub const POINTER_FAR_ACROSS_LINES: f64 = 10.0;
/// Two answers are of one line where their tops are no further apart than this, as a part of its height.
pub const POINTER_SAME_LINE_PART: f64 = 0.5;
/// The room left between the pointer moved and the line, as a part of the height of the line.
pub const POINTER_GAP_LINES: f64 = 0.2;
/// How much taller an arrow may be than the bar shown over text: 19 pixels to 16 on Windows, 23 points to 18 on a Mac. Off
/// the text the one becomes the other.
pub const POINTER_ARROW_TO_BAR: f64 = 1.3;
/// The tallest caret believed, as a part of the height of the screen: a field that gives its own rectangle for the caret's
/// says nothing of where the text is.
pub const POINTER_CARET_MAX_SCREEN_PART: f64 = 0.25;
