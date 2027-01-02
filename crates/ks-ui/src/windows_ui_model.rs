//! What the settings window shows and how it reads and writes a setting, apart from any toolkit (the Python's
//! `windows_ui_model.py`, `desktop_theme.py` and the parts of `desktop_ui.py` that are not drawing). It compiles and is
//! tested on every platform; `settings_window` draws it.

use ks_cast::To as _;
use std::collections::BTreeMap;
use std::fmt;
use std::io::Read as _;
use std::sync::{Mutex, PoisonError};

use ks_config::app_quirks::MENTION_HEADS;
use ks_config::constants::{
    APPEARANCE_ACCENT, APPEARANCE_ACCENT_KEYSWITCH, APPEARANCE_ACCENT_WINDOWS, APPEARANCE_BACKDROP, APPEARANCE_BACKDROP_ACRYLIC, APPEARANCE_BACKDROP_MICA, APPEARANCE_BACKDROP_SOLID, APPEARANCE_THEME, APPEARANCE_WINDOW_SCALE, CAPS_LOCK_KEY, DETECTION_BOTH_SHIFTS_TOGGLE,
    DETECTION_CONVERT_LAST_KEY, DETECTION_DOUBLE_TAP_CONVERTS, DETECTION_ENGLISH_KEY, DETECTION_INJECTED_INPUT, DETECTION_LAYOUT_BACK, DETECTION_LAYOUT_SWITCH_KEY, DETECTION_REMEMBER_RETYPED, DETECTION_RESTORE_YO, DETECTION_RUSSIAN_KEY, GENERAL_POINTER_ASIDE, GENERAL_SNIPPETS, GENERAL_SNIPPETS_GHOST, GENERAL_SNIPPETS_INSTANT, GENERAL_SOUND_FILE, HINTS_SETTING,
    HOTKEYS_CONVERT_LAST, HOTKEYS_SELECTION_CASE, HOTKEYS_SELECTION_LAYOUT, HOTKEYS_SELECTION_SNIPPET, HOTKEYS_SELECTION_TRANSLITERATE, HOTKEYS_TOGGLE, HOTKEYS_UNDO,
};
use ks_config::config::SettingsStore;
use ks_config::settings_file::Key;
use ks_config::history::HistoryEntry;
use ks_config::learning::LearnedRule;
use ks_config::logsetup::LogStatus;
use ks_config::snippets::{Snippet, normalize_newlines};
use ks_context::typo_correction::{
    CORRECT_TYPOS_DESCRIPTION, CORRECT_TYPOS_ENGLISH_DESCRIPTION, CORRECT_TYPOS_ENGLISH_TITLE, CORRECT_TYPOS_TITLE,
};
use ks_engine::constants::{
    CONFIDENCE_SETTING_MAX, CONFIDENCE_SETTING_MIN, EARLY_SWITCH_MIN_LENGTH_SETTING_MAX, EARLY_SWITCH_MIN_LENGTH_SETTING_MIN,
    FIELD_CATCH_UP_CHOICES, MINIMUM_WORD_LENGTH_SETTING_MAX, MINIMUM_WORD_LENGTH_SETTING_MIN, PAUSE_DELAY_SETTING_MAX_SECONDS,
    PAUSE_DELAY_SETTING_MIN_SECONDS, PREFIX_MIN_CHARACTERS, SELECTION_HOTKEYS, UNDO_AVAILABLE_WINDOW_SECONDS,
};
use ks_engine::engine::{
    CONVERT_LAST_KEY_LABELS, CONVERT_LAST_KEY_TITLE, ENGLISH_KEY_TITLE, EngineSnapshot, Hotkey, HotkeyProblem,
    LANGUAGE_KEY_DESCRIPTION, LANGUAGE_KEY_LABELS, LAYOUT_SWITCH_KEY_DESCRIPTION, LAYOUT_SWITCH_KEY_LABELS, LAYOUT_SWITCH_KEY_TITLE, RUSSIAN_KEY_TITLE,
};
use ks_engine::rule_editor::{action_text, condition_text, other_layout_text};
use ks_text::pystr;
use ks_text::russian_text::{HOURS, SECONDS, quantity};
use serde_json::{Map, Value, json};

use crate::tray_model::AUTO_SWITCH_LABEL;
use crate::constants::{
    ACCENT_CONTRAST_MIN, NAVIGATION_HOVER_OPACITY, ON_ACCENT_CONTRAST_MIN,
    CONFIDENCE_SETTING_STEP, CONVERT_HOTKEY_NAME, CORRECTION_SOUND_LONGEST_SECONDS, HISTORY_LIMIT_SETTING_MAX, HISTORY_LIMIT_SETTING_MIN,
    HISTORY_LIMIT_SETTING_STEP, NUMBER_DISPLAY_DECIMAL_PLACES, PAUSE_DELAY_SETTING_STEP_SECONDS, RIFF_FIELD_BYTES, RIFF_WAVE_HEADER_BYTES,
    SNIPPET_PREVIEW_MAX_CHARACTERS, SOUND_DEFAULT_LABEL, TEXT_SCALE_FACTOR_MAX, TEXT_SCALE_FACTOR_MIN, UPDATE_CHECK_INTERVAL_MS, WAVE_FORMAT_MIN_BYTES, WINDOWS_ACRYLIC_KEY_DARK,
    WINDOWS_ACRYLIC_KEY_LIGHT, WINDOWS_BACKDROP_MIN_BUILD, WINDOWS_BACKDROP_MIN_MAJOR, WINDOWS_MICA_KEY_DARK, WINDOWS_MICA_KEY_LIGHT,
    WINDOWS_SOUND_HEADER_BYTES, WINDOWS_SOUND_PATH_MAX_CHARACTERS, WINDOW_SCALE_PERCENTS,
};

/// The titles of the pages the hints name (`hints`); the GTK window's pages have the same titles, and the macOS window
/// calls the system page by its own one.
pub const AUTOCORRECTION_PAGE_TITLE: &str = "Автокоррекция";
pub const HOTKEYS_PAGE_TITLE: &str = "Горячие клавиши";
/// The title of the setting that takes the keys of other programs for typing (`trouble`).
pub const INJECTED_INPUT_TITLE: &str = "Ввод от других программ";
pub const SYSTEM_PAGE_TITLE: &str = "Внешний вид и система";
pub const MAC_SYSTEM_PAGE_TITLE: &str = "Внешний вид";

/// `PAGE_NAMES`: the pages in the order of the navigation.
pub const PAGE_NAMES: [(&str, &str); 10] = [
    ("overview", "Обзор"),
    ("autocorrection", AUTOCORRECTION_PAGE_TITLE),
    ("layouts", "Раскладки"),
    ("hotkeys", HOTKEYS_PAGE_TITLE),
    ("exclusions", "Исключения"),
    ("appearance", SYSTEM_PAGE_TITLE),
    ("history", "История"),
    ("updates", "Обновления"),
    ("maintenance", "Обслуживание"),
    ("about", "О программе"),
];

/// A word, not a pictogram: Segoe UI is documented to cover Cyrillic, while the revert arrows live in Segoe UI Symbol.
pub const RESET_BUTTON_LABEL: &str = "Сброс";
pub const RESET_BUTTON_HINT: &str = "Вернуть значение по умолчанию";

/// The titles every settings window gives the hotkeys that are no command for the selection, by their names under
/// `hotkeys`; `SELECTION_HOTKEY_TITLES` has the others.
pub const HOTKEY_TITLES: [(&str, &str); 3] =
    [("toggle", "Включить или приостановить"), ("convert_last", "Преобразовать последнее слово"), ("undo", "Отменить исправление")];
pub const SELECTION_HOTKEY_TITLES: [(&str, &str); 4] = [
    ("selection_layout", "Сменить раскладку выделенного текста"),
    ("selection_case", "Сменить регистр выделенного текста"),
    ("selection_transliterate", "Транслитерировать выделенный текст"),
    ("selection_snippet", "Добавить выделенный текст в сокращения"),
];
pub const SELECTION_HOTKEY_DESCRIPTIONS: [(&str, &str); 4] = [
    (
        "selection_layout",
        "Выделенный текст, набранный не в той раскладке, перепечатывается в другой (ghbdtn → привет). Раскладка \
         переключается на неё. В выделении из двух алфавитов перепечатываются слова того, которого меньше \
         (привет vbh → привет мир). Можно задать то же сочетание, что и для преобразования последнего слова: оно \
         будет переводить последнее слово, а если слова нет, — выделенный текст",
    ),
    (
        "selection_case",
        "По кругу: строчные → ПРОПИСНЫЕ → Каждое Слово С Прописной → строчные. Текст, набранный с включённым \
         Caps Lock (пРИВЕТ), исправляется сразу",
    ),
    (
        "selection_transliterate",
        "Кириллица латиницей по таблице ICAO Doc 9303 (Щука → Shchuka) и латиница кириллицей \
         (Privet → Привет). Мягкий знак эта таблица не передаёт",
    ),
    (
        "selection_snippet",
        "Выделенный текст становится сокращением, текст в поле не меняется. Имя сокращения — первые буквы текста \
         (Пожалуйста → пож); у курсора можно выбрать имя короче или длиннее или отменить добавление",
    ),
];
/// What every settings window says of `hotkeys.convert_last`.
pub const CONVERT_LAST_HOTKEY_DESCRIPTION: &str =
    "Меняет раскладку последнего слова, даже если KeySwitch решил его не трогать. Если слова нет, а вы выделили текст \
     мышью или клавишами, меняет раскладку выделенного текста; если нет и выделения, переключает раскладку. Выделение \
     берётся, только если программа сама сообщает о нём; где не сообщает (например, Chrome, Firefox и программы на \
     Electron в macOS), выделенный текст переводит сочетание «Сменить раскладку выделенного текста». Двойное нажатие \
     предлагает правило переключения для этого слова";
/// The titles of the settings the hints name, in every settings window.
pub const EARLY_SWITCH_TITLE: &str = "Ранняя смена раскладки";
pub const SNIPPETS_INSTANT_TITLE: &str = "Раскрывать без пробела";
pub const SNIPPETS_GHOST_TITLE: &str = "Показывать текст сокращения у курсора";
/// The settings under this prefix are the hotkeys.
pub const HOTKEY_SETTINGS_PREFIX: &str = "hotkeys.";
pub const HINTS_SETTING_TITLE: &str = "Показывать подсказки о возможностях";
pub const HINTS_SETTING_DESCRIPTION: &str =
    "Короткие пояснения у курсора и у значка: что умеет программа и что нового в выпуске. Каждое показывается один раз";
/// What every settings window says of `general.pointer_aside`; on Wayland the GTK window says that it is not to be had.
pub const POINTER_ASIDE_TITLE: &str = "Убирать указатель мыши со строки набора";
pub const POINTER_ASIDE_DESCRIPTION: &str =
    "Когда текст доходит до указателя мыши, указатель поднимается над строкой и не закрывает буквы";
const POINTER_ASIDE_WAYLAND_DESCRIPTION: &str = "Недоступно в сеансе Wayland: он не сообщает программам, где стоит указатель мыши";
/// What the Windows window adds to the description of `detection.layout_switch_key`, whose list has Caps Lock there.
const CAPS_LOCK_SWITCH_DESCRIPTION: &str = "Caps Lock, в отличие от них, переключает раскладку сразу, как нажат, и не \
                                            включает заглавные буквы: их включает и выключает Shift+Caps Lock. Пока \
                                            KeySwitch на паузе, Caps Lock работает как обычно";
/// What every settings window says of `detection.double_tap_converts` and `detection.both_shifts_toggle`, on the hotkeys
/// page right after the layout switch key.
pub const DOUBLE_TAP_CONVERTS_TITLE: &str = "Двойное нажатие переводит слово";
pub const BOTH_SHIFTS_TOGGLE_TITLE: &str = "Оба Shift выключают автопереключение";
/// What the GTK window says of `detection.both_shifts_toggle` where the keyboard settings of the system give both Shifts
/// to something of their own: `BOTH_SHIFTS_TAKEN_PLACE` stands for what they do there.
pub const BOTH_SHIFTS_TAKEN_MESSAGE: &str =
    "Недоступно: в настройках клавиатуры системы оба Shift вместе {what}. KeySwitch оставляет это сочетание системе";
pub const BOTH_SHIFTS_TAKEN_PLACE: &str = "{what}";

/// The description of `general.pointer_aside` in the GTK window.
#[must_use]
pub fn pointer_aside_description(wayland: bool) -> &'static str {
    if wayland { POINTER_ASIDE_WAYLAND_DESCRIPTION } else { POINTER_ASIDE_DESCRIPTION }
}

/// The description of `detection.double_tap_converts`.
#[must_use]
pub fn double_tap_converts_description() -> String {
    format!(
        "Два быстрых нажатия клавиши смены раскладки переводят последнее слово, а только что исправленное возвращают. \
         Клавишу задаёт настройка «{LAYOUT_SWITCH_KEY_TITLE}». Это то же, что «Преобразовать последнее слово» \
         ({CONVERT_HOTKEY_NAME}). Если слова нет, а текст выделен, — то же, что «{}». Раскладка, переключённая первым нажатием, при этом возвращается",
        SELECTION_HOTKEY_TITLES[0].1
    )
}

/// The description of `detection.both_shifts_toggle`.
#[must_use]
pub fn both_shifts_toggle_description() -> String {
    format!(
        "Левый и правый Shift, нажатые вместе, выключают или включают автоматическое переключение. Это то же, что пункт \
         «{AUTO_SWITCH_LABEL}» в меню значка; других клавиш вместе с ними не нажимают, а у курсора появляется короткая \
         подсказка. Если система сама что-то делает \
         по обоим Shift, KeySwitch это сочетание не трогает"
    )
}

/// What a settings window says under `detection.both_shifts_toggle`: what the setting does, or, where the system answers
/// both Shifts itself (`taken` says how), why it is not offered.
#[must_use]
pub fn both_shifts_toggle_subtitle(taken: Option<&str>) -> String {
    taken.map_or_else(both_shifts_toggle_description, |what| BOTH_SHIFTS_TAKEN_MESSAGE.replace(BOTH_SHIFTS_TAKEN_PLACE, what))
}

/// What both settings windows say of `detection.field_catch_up`.
pub const FIELD_CATCH_UP_TITLE: &str = "Ждать отстающее поле";
pub const FIELD_CATCH_UP_DESCRIPTION: &str = "Браузеры и редакторы на Electron показывают набранное с задержкой. Сколько ждать, \
                                              пока поле покажет слово, прежде чем отказаться от его исправления";
/// What every settings window says of `detection.layout_back`.
pub const LAYOUT_BACK_TITLE: &str = "Возвращать русскую раскладку после английского слова";
pub const LAYOUT_BACK_DESCRIPTION: &str = "Когда программа сама включила английскую раскладку для слова в русской фразе (поставь docker на сервер), \
                                           после пробела снова включается русская. После слов, за которыми часто идёт ещё одно английское \
                                           (Visual Studio, Google Chrome), остаётся английская. Раскладку, выбранную вручную, программа не меняет";
/// What every settings window says of `detection.restore_yo`, under the correction of typos.
pub const RESTORE_YO_TITLE: &str = "Расставлять ё";
pub const RESTORE_YO_DESCRIPTION: &str = "Заменять е на ё там, где слово пишется только так: еще → ещё, самолет → самолёт. \
                                          Слова с двумя написаниями (все и всё, чем и чём) не меняются";
/// What every settings window says of `detection.remember_retyped`, beside the list of rules.
pub const REMEMBER_RETYPED_TITLE: &str = "Запоминать слово, набранное заново после исправления";
pub const REMEMBER_RETYPED_DESCRIPTION: &str = "Слово, которое KeySwitch перевёл, а вы стёрли и набрали снова так же, становится правилом \
                                                «Не переводить». Раскладка при этом должна быть та же. У курсора появляется сообщение \
                                                с кнопкой «Отменить», которая убирает это правило";
pub const FIELD_CATCH_UP_LABELS: [(&str, &str); 5] =
    [("off", "Не ждать"), ("100", "0,1 с"), ("300", "0,3 с"), ("500", "0,5 с"), ("1000", "1 с")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    Bool,
    Choice,
    Int,
    Float,
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingSpec {
    pub path: String,
    pub title: String,
    pub description: String,
    pub kind: ControlKind,
    pub choices: Vec<(String, String)>,
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
}

impl SettingSpec {
    /// The lines of the list of a choice.
    #[must_use]
    pub fn labels(&self) -> Vec<String> {
        self.choices.iter().map(|(_, label)| label.clone()).collect()
    }
}

/// `SETTING_SPEC_DEFAULT_MAXIMUM`.
const SETTING_SPEC_DEFAULT_MAXIMUM: f64 = 100.0;

fn spec(path: &str, title: &str, description: &str, kind: ControlKind) -> SettingSpec {
    SettingSpec {
        path: path.to_owned(),
        title: title.to_owned(),
        description: description.to_owned(),
        kind,
        choices: Vec::new(),
        minimum: 0.0,
        maximum: SETTING_SPEC_DEFAULT_MAXIMUM,
        step: 1.0,
    }
}

fn number(mut base: SettingSpec, minimum: f64, maximum: f64, step: f64) -> SettingSpec {
    base.minimum = minimum;
    base.maximum = maximum;
    base.step = step;
    base
}

fn choice(mut base: SettingSpec, choices: &[(&str, &str)]) -> SettingSpec {
    base.choices = choices.iter().map(|(key, label)| ((*key).to_owned(), (*label).to_owned())).collect();
    base
}

use ControlKind::{Bool, Choice, Float, Int, Text};

#[must_use]
pub fn autocorrection_settings() -> Vec<SettingSpec> {
    vec![
        spec(
            "enabled",
            "Автоматически исправлять раскладку",
            "Отключает автоматические замены; ручные горячие клавиши остаются доступны.",
            Bool,
        ),
        number(
            spec(
                "detection.minimum_length",
                "Минимальная длина слова",
                "Минимум для базового детектора; явные правила, короткие исключения и контекстный помощник могут разрешить замену раньше.",
                Int,
            ),
            MINIMUM_WORD_LENGTH_SETTING_MIN,
            MINIMUM_WORD_LENGTH_SETTING_MAX,
            1.0,
        ),
        number(
            spec(
                "detection.confidence",
                "Порог уверенности",
                "Больше — строже резервные эвристики. Пороги обученных моделей не меняются.",
                Float,
            ),
            CONFIDENCE_SETTING_MIN,
            CONFIDENCE_SETTING_MAX,
            CONFIDENCE_SETTING_STEP,
        ),
        spec(DETECTION_LAYOUT_BACK.path(), LAYOUT_BACK_TITLE, &format!("{LAYOUT_BACK_DESCRIPTION}."), Bool),
        spec(
            "detection.fix_double_capitals",
            "Исправлять ДВе заглавные",
            "Слово с двумя заглавными в начале становится обычным: ПРивет → Привет, ТАк! → Так!, HEllo → Hello. \
             Меняются слова, которые знает словарь их раскладки, а из трёх букв — только самые частые; \
             переведённые из другой раскладки тоже. Аббревиатуры, единицы (МВт, GHz), слова из одних \
             заглавных и слова из исключений не меняются. Отменяется горячей клавишей «Отменить исправление».",
            Bool,
        ),
        spec(
            "detection.context_aware",
            "Учитывать контекст",
            "Фраза и приложение помогают моделям выбрать действие; без контекста работает базовое распознавание. Контекст хранится только в памяти.",
            Bool,
        ),
        choice(
            spec(
                "detection.context_policy",
                "Контекстный ИИ-помощник",
                "Отдельные локальные модели для слов и их начал. В режиме «Только наблюдать» их решения не применяются, а базовая автокоррекция работает.",
                Choice,
            ),
            &[("assist", "Исправлять и предлагать"), ("shadow", "Только наблюдать"), ("off", "Выключен")],
        ),
        spec(
            "detection.context_read_field",
            "Читать контекст активного поля",
            "Читать текст рядом с курсором локально через доступность ОС. Распознанные защищённые поля исключаются; не все приложения сообщают о них.",
            Bool,
        ),
        {
            let labels: Vec<(&str, &str)> = FIELD_CATCH_UP_CHOICES
                .iter()
                .filter_map(|key| FIELD_CATCH_UP_LABELS.iter().find(|(name, _)| name == key).copied())
                .collect();
            choice(
                spec("detection.field_catch_up", FIELD_CATCH_UP_TITLE, &format!("{FIELD_CATCH_UP_DESCRIPTION}."), Choice),
                &labels,
            )
        },
        spec(
            "detection.hold_after_caret_move",
            "Не исправлять короткое слово сразу после перемещения курсора",
            &format!(
                "После стрелок, Home и Page Up короткое слово само не переключается, а ждёт следующего. Эти \
                 клавиши уводят курсор туда, где программа не видела набора, а чаще всего внутрь уже написанного, \
                 чтобы дописать или поправить слово. Слово короче шести букв переключается вместе с ним, если то \
                 набрано не в той раскладке; {CONVERT_HOTKEY_NAME} переключит его вручную. Более длинное \
                 слово решается сразу. Если чтение контекста активного поля работает, текст перед курсором \
                 известен и правило не применяется."
            ),
            Bool,
        ),
        spec(
            "detection.protect_code",
            "Защищать код, URL и сокращения",
            "Оставлять технические токены и адреса без автокоррекции.",
            Bool,
        ),
        spec("detection.correct_typos", CORRECT_TYPOS_TITLE, &format!("{CORRECT_TYPOS_DESCRIPTION}."), Bool),
        spec(
            "detection.correct_typos_english",
            CORRECT_TYPOS_ENGLISH_TITLE,
            &format!("{CORRECT_TYPOS_ENGLISH_DESCRIPTION}."),
            Bool,
        ),
        spec(DETECTION_RESTORE_YO.path(), RESTORE_YO_TITLE, &format!("{RESTORE_YO_DESCRIPTION}."), Bool),
        spec(
            "detection.intent_model_enabled",
            "Базовая модель слов (KSLM)",
            "При отключении работают резервные эвристики. Контекстные модели слов и префиксов настраиваются отдельно.",
            Bool,
        ),
        spec(
            "detection.aggressive",
            "Расширенное распознавание",
            "Когда ни один словарь не знает слово, решает символьная модель. С этой настройкой её планка ниже: больше незнакомых слов переводится, а слово никогда не превращается в строку с пунктуацией (проверяется отдельно). Включено по умолчанию.",
            Bool,
        ),
        spec(
            "detection.early_switch",
            EARLY_SWITCH_TITLE,
            "Менять раскладку уже по первым буквам, не дожидаясь конца слова. Включено по умолчанию: пара моделей context-v3 + prefix-v2 прошла запечатанную проверку в этом режиме без порчи правильно набранного текста. В assist с учётом контекста — обученная модель префиксов; без контекста или в off/shadow — словарный алгоритм.",
            Bool,
        ),
        number(
            spec(
                "detection.early_switch_min_length",
                "Символов до ранней смены",
                &format!(
                    "Минимум букв для проверки ({}–{}). Словарный режим без модели начинает с 3, \
                     предыдущие модели (v2–v4) — с {PREFIX_MIN_CHARACTERS}. Модель ждёт при сомнении.",
                    EARLY_SWITCH_MIN_LENGTH_SETTING_MIN.to::<i64>(),
                    EARLY_SWITCH_MIN_LENGTH_SETTING_MAX.to::<i64>()
                ),
                Int,
            ),
            EARLY_SWITCH_MIN_LENGTH_SETTING_MIN,
            EARLY_SWITCH_MIN_LENGTH_SETTING_MAX,
            1.0,
        ),
        spec(
            "detection.learning",
            "Правила переключения",
            &format!(
                "Включает правила из списка на странице «Обслуживание». Двойное нажатие клавиши ручного \
                 преобразования ({CONVERT_HOTKEY_NAME}) предлагает правило для последнего слова. Правило \
                 появляется только по кнопке OK в окне правила."
            ),
            Bool,
        ),
        spec(
            "detection.injected_input",
            INJECTED_INPUT_TITLE,
            "Считать набором нажатия, которые присылают другие программы. Это удалённый доступ \
             (TeamViewer, AnyDesk), макросы, экранная клавиатура. Выключено по умолчанию: такой \
             ввод уже проверен на компьютере, где его набирают, а ожидание его отпусканий \
             задерживало Enter.",
            Bool,
        ),
    ]
}

/// `autocorrection_settings` for the macOS window: without the one about the input of other programs, which the macOS
/// backend never marks as such (`KeyEvent::foreign`), so that the engine counts all of it whatever the setting says.
#[must_use]
pub fn mac_autocorrection_settings() -> Vec<SettingSpec> {
    let mut specs = autocorrection_settings();
    specs.retain(|spec| spec.path != DETECTION_INJECTED_INPUT.path());
    specs
}

/// Shown on the layouts page only, under «Ручное переключение».
#[must_use]
pub fn manual_switch_settings() -> Vec<SettingSpec> {
    vec![spec(
        "detection.respect_manual_layout",
        "Учитывать ручную смену языка",
        "Не исправлять первое слово после выбранной пользователем раскладки. Исключение — частое русское слово в английской раскладке: gjxtve станет «почему».",
        Bool,
    )]
}

#[must_use]
pub fn trigger_settings() -> Vec<SettingSpec> {
    vec![
        spec("detection.correct_on_pause", "Пауза в наборе", "Проверять текущее слово после паузы без ввода.", Bool),
        number(
            spec(
                "detection.pause_delay_seconds",
                "Пауза, секунд",
                "Сколько ждать без ввода, прежде чем проверить незавершённое слово.",
                Float,
            ),
            PAUSE_DELAY_SETTING_MIN_SECONDS,
            PAUSE_DELAY_SETTING_MAX_SECONDS,
            PAUSE_DELAY_SETTING_STEP_SECONDS,
        ),
        spec("detection.correct_on_space", "Пробел", "Проверять слово перед пробелом.", Bool),
        spec(
            "detection.correct_on_enter",
            "Перед Enter",
            "Сначала исправить слово, затем передать Enter приложению один раз, вместе с Ctrl, Shift или Cmd, если он нажат с ними. Alt+Enter не перехватывается.",
            Bool,
        ),
        spec(
            "detection.correct_on_tab",
            "Перед Tab",
            "Сначала исправить слово, затем перейти к следующему полю. Shift+Tab не перехватывается.",
            Bool,
        ),
        spec(
            "detection.correct_on_punctuation",
            "Знаки препинания",
            "Проверять слово перед точкой, запятой и другими разделителями.",
            Bool,
        ),
    ]
}

#[must_use]
pub fn hotkey_settings() -> Vec<SettingSpec> {
    let mut specs = vec![
        choice(
            spec("detection.layout_switch_key", LAYOUT_SWITCH_KEY_TITLE, &format!("{LAYOUT_SWITCH_KEY_DESCRIPTION}."), Choice),
            &LAYOUT_SWITCH_KEY_LABELS,
        ),
        spec(DETECTION_DOUBLE_TAP_CONVERTS.path(), DOUBLE_TAP_CONVERTS_TITLE, &format!("{}.", double_tap_converts_description()), Bool),
        spec(DETECTION_BOTH_SHIFTS_TOGGLE.path(), BOTH_SHIFTS_TOGGLE_TITLE, &format!("{}.", both_shifts_toggle_description()), Bool),
        choice(spec(DETECTION_ENGLISH_KEY.path(), ENGLISH_KEY_TITLE, &format!("{LANGUAGE_KEY_DESCRIPTION}."), Choice), &LANGUAGE_KEY_LABELS),
        choice(spec(DETECTION_RUSSIAN_KEY.path(), RUSSIAN_KEY_TITLE, &format!("{LANGUAGE_KEY_DESCRIPTION}."), Choice), &LANGUAGE_KEY_LABELS),
        spec("hotkeys.toggle", hotkey_title("hotkeys.toggle"), "Глобальная пауза автоматического переключения.", Text),
        spec(
            HOTKEYS_CONVERT_LAST.path(),
            hotkey_title(HOTKEYS_CONVERT_LAST.path()),
            &format!("{CONVERT_LAST_HOTKEY_DESCRIPTION}."),
            Text,
        ),
        choice(
            spec(DETECTION_CONVERT_LAST_KEY.path(), CONVERT_LAST_KEY_TITLE, &format!("{CONVERT_LAST_KEY_TEXT}."), Choice),
            &CONVERT_LAST_KEY_LABELS,
        ),
        spec(
            "hotkeys.undo",
            hotkey_title("hotkeys.undo"),
            &format!(
                "Вернуть последнее исправление: слово станет таким, каким его набрали. Работает и после пробелов, \
                 набранных за исправленным словом; после любой другой клавиши отменять уже нечего. Доступно \
                 {} после исправления.",
                quantity(UNDO_AVAILABLE_WINDOW_SECONDS, SECONDS)
            ),
            Text,
        ),
    ];
    for name in SELECTION_HOTKEYS {
        let find = |table: &[(&'static str, &'static str)]| table.iter().find(|(key, _)| *key == name).map_or("", |(_, text)| *text);
        specs.push(spec(
            &format!("hotkeys.{name}"),
            find(&SELECTION_HOTKEY_TITLES),
            &format!("{}.", find(&SELECTION_HOTKEY_DESCRIPTIONS)),
            Text,
        ));
    }
    specs
}

/// The hotkeys page as the Windows window shows it: the layout switch key may be Caps Lock there and on no other system
/// (`InputBackend::keeps_caps_lock`).
#[must_use]
pub fn windows_hotkey_settings() -> Vec<SettingSpec> {
    let mut specs = hotkey_settings();
    for spec in specs.iter_mut().filter(|spec| spec.path == DETECTION_LAYOUT_SWITCH_KEY.path()) {
        spec.choices.push((CAPS_LOCK_KEY.to_owned(), "Caps Lock".to_owned()));
        spec.description = format!("{} {CAPS_LOCK_SWITCH_DESCRIPTION}.", spec.description);
    }
    specs
}

#[must_use]
pub fn system_settings() -> Vec<SettingSpec> {
    vec![
        spec("general.autostart", "Запускать вместе с Windows", "Стартовать после входа пользователя в систему.", Bool),
        spec(
            "general.start_hidden",
            "Не открывать окно при запуске с Windows",
            "Окно покажется, только если открыть программу самому, щелчком.",
            Bool,
        ),
        spec(
            "general.close_to_tray",
            "Закрывать окно в трей",
            "Кнопка закрытия скрывает окно, а движок продолжает работать.",
            Bool,
        ),
        spec(
            "appearance.show_indicator",
            "Показывать индикатор в области уведомлений",
            "Иконка показывает текущую раскладку и открывает меню KeySwitch.",
            Bool,
        ),
        choice(
            spec("appearance.indicator_style", "Вид индикатора", "Двухбуквенное обозначение или флаг страны.", Choice),
            &[("letters", "EN / RU"), ("flags", "Флаги стран")],
        ),
        choice(
            spec("appearance.theme", "Тема окна", "Системная, светлая или тёмная цветовая схема.", Choice),
            &[("system", "Системная"), ("light", "Светлая"), ("dark", "Тёмная")],
        ),
        spec("general.notifications", "Уведомления об исправлениях", "Показывать исходное и исправленное слово.", Bool),
        spec("general.sound", "Звук исправления", "Воспроизводить звуковой сигнал после замены.", Bool),
        spec(GENERAL_SOUND_FILE.path(), "Звуковой файл", &sound_file_description(false), Text),
        spec(GENERAL_POINTER_ASIDE.path(), POINTER_ASIDE_TITLE, &format!("{POINTER_ASIDE_DESCRIPTION}."), Bool),
        spec(HINTS_SETTING, HINTS_SETTING_TITLE, &format!("{HINTS_SETTING_DESCRIPTION}."), Bool),
        spec("general.keep_history", "Сохранять историю", "Записывать локально только пары исправленных слов.", Bool),
        number(
            spec("history.limit", "Размер истории", "Максимальное число локально сохранённых исправлений.", Int),
            HISTORY_LIMIT_SETTING_MIN,
            HISTORY_LIMIT_SETTING_MAX,
            HISTORY_LIMIT_SETTING_STEP,
        ),
    ]
}

/// The background of the Windows settings window (`appearance.backdrop`) as the window draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowBackdrop {
    /// The program's own opaque colours, as before the setting existed.
    Solid,
    Mica,
    /// Acrylic, which the window calls glass.
    Acrylic,
}

/// What the system says of the things a backdrop depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackdropSystem {
    /// The version and build `RtlGetVersion` reports.
    pub major: u32,
    pub build: u32,
    /// `EnableTransparency` of the user's personalisation: 0 while the transparency effects are off, None when Windows
    /// keeps no such value or it cannot be read.
    pub transparency: Option<i64>,
    /// A contrast theme is on (`SPI_GETHIGHCONTRAST`).
    pub high_contrast: bool,
}

/// Windows draws a system backdrop behind a whole window from Windows 11 22H2 on; an older Windows has no use for the
/// setting, and the window does not show it there.
#[must_use]
pub fn backdrop_supported(major: u32, build: u32) -> bool {
    (major, build) >= (WINDOWS_BACKDROP_MIN_MAJOR, WINDOWS_BACKDROP_MIN_BUILD)
}

/// The background the window gets: the one chosen where Windows draws it, and the program's own opaque colours where it
/// does not, while the transparency effects are off, and in a contrast theme, where Windows itself shows the colour of
/// the user's theme in place of the material.
#[must_use]
pub fn window_backdrop(setting: &str, system: BackdropSystem) -> WindowBackdrop {
    if !backdrop_supported(system.major, system.build) || system.transparency == Some(0) || system.high_contrast {
        return WindowBackdrop::Solid;
    }
    match setting {
        APPEARANCE_BACKDROP_MICA => WindowBackdrop::Mica,
        APPEARANCE_BACKDROP_ACRYLIC => WindowBackdrop::Acrylic,
        _ => WindowBackdrop::Solid,
    }
}

/// What the window has asked of DWM for its system backdrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DwmBackdrop {
    /// Nothing yet: the window has what every window has, the default material and a client area of its own.
    Untouched,
    /// Back to that default after a material: `DWMSBT_AUTO`, the frame no longer extended into the client area.
    Default,
    /// Mica (`DWMSBT_MAINWINDOW`) or Acrylic (`DWMSBT_TRANSIENTWINDOW`) behind the whole window, the frame extended over
    /// the client area.
    Mica,
    Acrylic,
}

/// What to ask of DWM for the window to show `wanted` after it last asked for `applied`, or None when nothing changes: a
/// window that has never had a material is left as it is, so the solid background calls DWM no more than before.
#[must_use]
pub fn dwm_backdrop_request(wanted: WindowBackdrop, applied: DwmBackdrop) -> Option<DwmBackdrop> {
    let target = match (wanted, applied) {
        (WindowBackdrop::Solid, DwmBackdrop::Untouched) => return None,
        (WindowBackdrop::Solid, _) => DwmBackdrop::Default,
        (WindowBackdrop::Mica, _) => DwmBackdrop::Mica,
        (WindowBackdrop::Acrylic, _) => DwmBackdrop::Acrylic,
    };
    (target != applied).then_some(target)
}

/// Whether a new look, the scheme (dark or not) and the background, makes the settings window build its controls
/// again: `shown` is what the window has, None before it has any, and `when_changed` false asks for it even when nothing
/// changed, as a reset of all settings does. Every change of the background counts: the pages are other windows over a
/// material than over the solid colour, and each material has its own colour key (`backdrop_key`).
#[must_use]
pub fn look_rebuilds(shown: Option<(bool, WindowBackdrop)>, wanted: (bool, WindowBackdrop), when_changed: bool) -> bool {
    !when_changed || shown != Some(wanted)
}

/// A message that tells the settings window it is shown or hidden. ShowWindow sends `WM_SHOWWINDOW` before the window
/// appears or goes, but not when the same call also takes it out of being maximized or minimized: `SW_RESTORE` of a
/// window closed to the tray while maximized shows it with no `WM_SHOWWINDOW` at all (Windows 11 build 26200).
/// `WM_WINDOWPOSCHANGED` with `SWP_SHOWWINDOW` or `SWP_HIDEWINDOW` comes after every showing and hiding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowMessage {
    /// `WM_SHOWWINDOW` of a ShowWindow call: true when the window is about to be shown, false when about to be hidden.
    ShowWindow(bool),
    /// `WM_WINDOWPOSCHANGED` that showed the window (true) or hid it (false).
    PositionChanged(bool),
}

impl ShowMessage {
    /// Whether the window is shown, not hidden.
    #[must_use]
    pub fn shown(self) -> bool {
        match self {
            ShowMessage::ShowWindow(shown) | ShowMessage::PositionChanged(shown) => shown,
        }
    }
}

/// Whether a setting is one of the look of the settings window, its scheme, its background or its size: a change of it may
/// make the controls again, so the window leaves the old ones alone until it knows.
#[must_use]
pub fn changes_look(path: &str) -> bool {
    path == APPEARANCE_THEME.path() || path == APPEARANCE_BACKDROP.path() || path == APPEARANCE_WINDOW_SCALE.path()
}

/// Whether `point` lies in one of `rects`, each `(left, top, right, bottom)` with the right and bottom edges outside, as
/// a Windows rectangle has them.
#[must_use]
pub fn inside_any(rects: &[(i32, i32, i32, i32)], point: (i32, i32)) -> bool {
    let (x, y) = point;
    rects.iter().any(|&(left, top, right, bottom)| (left..right).contains(&x) && (top..bottom).contains(&y))
}

/// The colour the parts of the window over the material are painted in, the key Windows makes transparent in them. It
/// is next to the plain colour Windows shows for the material in the scheme, so the soft edges of text drawn on it,
/// which mix the text's colour with this one, blend into the material and leave no dark or light rim. The solid
/// background has no layers and no key; it gets Mica's.
#[must_use]
pub fn backdrop_key(dark: bool, backdrop: WindowBackdrop) -> Rgb {
    let [red, green, blue] = match (backdrop, dark) {
        (WindowBackdrop::Acrylic, false) => WINDOWS_ACRYLIC_KEY_LIGHT,
        (WindowBackdrop::Acrylic, true) => WINDOWS_ACRYLIC_KEY_DARK,
        (WindowBackdrop::Solid | WindowBackdrop::Mica, false) => WINDOWS_MICA_KEY_LIGHT,
        (WindowBackdrop::Solid | WindowBackdrop::Mica, true) => WINDOWS_MICA_KEY_DARK,
    };
    Rgb(red, green, blue)
}

/// The fills of a page over a material: its cards, and the faces of the buttons and the fields. They are painted in a layer
/// of their own under the text of the page, and a layer has one opacity for all of it, so these are the colours the layer
/// is painted in; what is seen is each of them mixed with the material behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glass {
    /// The part of 255 the layer hides of the material.
    pub opacity: u8,
    pub card: Rgb,
    pub card_line: Rgb,
    pub button: Rgb,
    pub button_hover: Rgb,
    /// Of a button held down, and of one that cannot be pressed.
    pub button_pressed: Rgb,
    pub button_line: Rgb,
    pub field: Rgb,
    pub field_line: Rgb,
    /// The lesser text (`Palette::muted`) and the name of a setting changed from its default (`Palette::accent`), made
    /// stronger where a card leaves too little contrast to them.
    pub muted: Rgb,
    pub accent_text: Rgb,
    /// The thumb of a scroll bar, which runs in no strip of its own.
    pub thumb: Rgb,
}

/// The colours of the settings window for its scheme, its background and its accent colour, and its fills over a material.
/// An own colour is told from what it lies on, the sidebar or a page, its text is no harder to read than that of KeySwitch's
/// own colour, and what stands on it is white or dark, whichever is seen on it. KeySwitch's own is as it was picked by hand.
#[must_use]
pub fn colours(dark: bool, backdrop: WindowBackdrop, accent: Rgb) -> (Palette, Glass) {
    let (own, fills) = (palette(dark), glass(dark, backdrop));
    if accent == ACCENT {
        return (own, fills);
    }
    let material = backdrop_key(dark, backdrop);
    let (sidebar, page) = if backdrop == WindowBackdrop::Solid { (own.sidebar, own.content) } else { (material, fills.card.mixed(material, fills.opacity.to::<i32>(), 255)) };
    let (open, face) = (accent.told_from(sidebar, ACCENT_CONTRAST_MIN), accent.told_from(page, ACCENT_CONTRAST_MIN));
    let palette = Palette {
        accent: face,
        accent_text: accent.told_from(page, ACCENT.contrast(own.content)),
        on_accent: face.text_on(),
        open,
        on_open: open.text_on(),
        navigation_hover: open.mixed(own.sidebar, NAVIGATION_HOVER_OPACITY.to::<i32>(), 255),
        ..own
    };
    (palette, Glass { accent_text: accent.told_from(page, fills.accent_text.contrast(page)), ..fills })
}

/// The fills over a material. Over Mica, which is nearly plain, a card is a little lighter than the material, by about as
/// much as the cards of Windows are (`CardBackgroundFillColorDefault` of WinUI, a white of 5 % in the dark scheme and of
/// 70 % in the light one). Over Acrylic in the dark scheme it is darker instead: that material can be bright, and the text
/// on the card is white. The solid background has no such layer; it gets the fills of Mica.
#[must_use]
pub fn glass(dark: bool, backdrop: WindowBackdrop) -> Glass {
    match (backdrop, dark) {
        (WindowBackdrop::Solid | WindowBackdrop::Mica, true) => Glass {
            opacity: 36,
            card: Rgb(0x71, 0x71, 0x71),
            card_line: Rgb(0x90, 0x90, 0x90),
            button: Rgb(0xca, 0xca, 0xca),
            button_hover: Rgb(0xec, 0xec, 0xec),
            button_pressed: Rgb(0x9c, 0x9c, 0x9c),
            button_line: Rgb(0xff, 0xff, 0xff),
            field: Rgb(0x08, 0x08, 0x08),
            field_line: Rgb(0xb8, 0xb8, 0xb8),
            muted: palette(true).muted,
            accent_text: Rgb(0x8f, 0xab, 0xff),
            thumb: Rgb(0x8c, 0x8f, 0x96),
        },
        (WindowBackdrop::Acrylic, true) => Glass {
            opacity: 97,
            card: Rgb(0x16, 0x16, 0x19),
            card_line: Rgb(0x60, 0x60, 0x66),
            button: Rgb(0x52, 0x52, 0x58),
            button_hover: Rgb(0x68, 0x68, 0x70),
            button_pressed: Rgb(0x36, 0x36, 0x3a),
            button_line: Rgb(0x78, 0x78, 0x80),
            field: Rgb(0x00, 0x00, 0x00),
            field_line: Rgb(0x6c, 0x6c, 0x74),
            muted: Rgb(0xd2, 0xd6, 0xde),
            accent_text: Rgb(0xa9, 0xbf, 0xff),
            thumb: Rgb(0xb4, 0xb8, 0xc0),
        },
        (WindowBackdrop::Solid | WindowBackdrop::Mica, false) => Glass {
            opacity: 179,
            card: Rgb(0xff, 0xff, 0xff),
            card_line: Rgb(0xe2, 0xe4, 0xe8),
            button: Rgb(0xf1, 0xf2, 0xf5),
            button_hover: Rgb(0xe8, 0xea, 0xee),
            button_pressed: Rgb(0xde, 0xe1, 0xe6),
            button_line: Rgb(0xcc, 0xd0, 0xd8),
            field: Rgb(0xff, 0xff, 0xff),
            field_line: Rgb(0xbe, 0xc3, 0xcd),
            muted: Rgb(0x5c, 0x66, 0x7a),
            accent_text: Rgb(0x2f, 0x5b, 0xe6),
            thumb: Rgb(0x8a, 0x90, 0x9c),
        },
        (WindowBackdrop::Acrylic, false) => Glass {
            opacity: 179,
            card: Rgb(0xff, 0xff, 0xff),
            card_line: Rgb(0xff, 0xff, 0xff),
            button: Rgb(0xec, 0xee, 0xf2),
            button_hover: Rgb(0xe0, 0xe3, 0xe9),
            button_pressed: Rgb(0xd4, 0xd8, 0xe0),
            button_line: Rgb(0xc4, 0xc9, 0xd3),
            field: Rgb(0xff, 0xff, 0xff),
            field_line: Rgb(0xb4, 0xba, 0xc6),
            muted: Rgb(0x46, 0x4e, 0x60),
            accent_text: Rgb(0x24, 0x4b, 0xcc),
            thumb: Rgb(0x6c, 0x73, 0x82),
        },
    }
}

/// How many of the points in the pixel `(x, y)`, counted from the corner of a rectangle, a corner rounded by `radius`
/// leaves inside, of `CORNER_POINTS`: the share of the rectangle's colour in that pixel. GDI rounds corners in steps.
#[must_use]
pub fn corner_cover(radius: i32, x: i32, y: i32) -> i32 {
    // Four points across and four down, in eighths of a pixel: the odd ones.
    let reach = radius * 8;
    let away = |pixel: i32, point: i32| (reach - (pixel * 8 + point)).max(0);
    let inside = |&(across, down): &(i32, i32)| away(x, across).pow(2) + away(y, down).pow(2) <= reach.pow(2);
    let points = [1, 3, 5, 7].iter().flat_map(|&across| [1, 3, 5, 7].map(|down| (across, down)));
    points.filter(inside).count().low::<i32>()
}

/// The points of a pixel `corner_cover` counts.
pub const CORNER_POINTS: i32 = 16;

/// How tall one text stands, by the widths it was measured at. Given more room it never takes more lines: where it is as tall at two widths, it is
/// as tall at every width between them.
#[derive(Debug, Default)]
pub struct Heights(BTreeMap<i32, i32>);

impl Heights {
    /// How far past the widths known so far the next one is measured: a window being stretched goes on the same way.
    const AHEAD: i32 = 64;

    fn known(&self, width: i32) -> Option<i32> {
        let (_, narrower) = self.0.range(..=width).next_back()?;
        let (_, wider) = self.0.range(width..).next()?;
        (narrower == wider).then_some(*narrower)
    }

    /// Its height at `width`; `measure` tells it at a width it is given.
    pub fn at(&mut self, width: i32, measure: impl Fn(i32) -> i32) -> i32 {
        if let (Some((&least, _)), Some((&most, _))) = (self.0.first_key_value(), self.0.last_key_value())
            && !(least..=most).contains(&width)
        {
            let ahead = if width > most { width + Self::AHEAD } else { (width - Self::AHEAD).max(1) };
            self.0.insert(ahead, measure(ahead));
        }
        self.known(width).unwrap_or_else(|| {
            let height = measure(width);
            self.0.insert(width, height);
            height
        })
    }
}

/// What a scroll bar tells of: how long the whole is, how much of it is in view, and where that begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub whole: i32,
    pub seen: i32,
    pub from: i32,
}

impl Span {
    /// Where the thumb of a bar `height` pixels tall begins, and its length, at least `least`; none when all is in view.
    #[must_use]
    pub fn thumb(self, height: i32, least: i32) -> Option<(i32, i32)> {
        if self.seen <= 0 || self.whole <= self.seen || height <= least {
            return None;
        }
        let length = (i64::from(height) * i64::from(self.seen) / i64::from(self.whole)).low::<i32>().max(least);
        let from = i64::from(self.from.clamp(0, self.whole - self.seen));
        Some(((i64::from(height - length) * from / i64::from(self.whole - self.seen)).low::<i32>(), length))
    }

    /// Where the part in view begins with the thumb pulled `by` pixels from where it stands: a thumb that is only held leaves
    /// it where it was.
    #[must_use]
    pub fn pulled(self, height: i32, least: i32, by: i32) -> i32 {
        let Some((_, length)) = self.thumb(height, least) else { return self.from };
        let (room, hidden) = (i64::from(height - length), i64::from(self.whole - self.seen));
        let moved = i64::from(by) * hidden;
        (i64::from(self.from) + (moved + moved.signum() * (room / 2)) / room).clamp(0, hidden).low::<i32>()
    }
}

/// What the description of `general.sound_file` says: Windows plays WAV files alone (`PlaySound`), macOS whatever its
/// `NSSound` reads.
fn sound_file_description(windows: bool) -> String {
    let what = if windows { "Файл WAV для сигнала исправления (другие форматы Windows не играет)" } else { "Звуковой файл для сигнала исправления" };
    format!(
        "{what}; пустое поле — системный звук. Длинный файл обрывается через {}.",
        quantity(CORRECTION_SOUND_LONGEST_SECONDS.to::<f64>(), SECONDS)
    )
}

/// The page of the system settings as the Windows window shows it: the sound file is a WAV there, the background of the
/// window comes under the scheme on a Windows that can draw a material (`backdrop_supported`), and the accent colour, kept as
/// `accent`, and the size of the windows under both.
#[must_use]
pub fn windows_system_settings(major: u32, build: u32, accent: &str) -> Vec<SettingSpec> {
    let mut specs = system_settings();
    for spec in specs.iter_mut().filter(|spec| spec.path == GENERAL_SOUND_FILE.path()) {
        spec.description = sound_file_description(true);
    }
    let position = specs.iter().position(|spec| spec.path == APPEARANCE_THEME.path()).map_or(specs.len(), |index| index + 1);
    specs.insert(position, windows_scale_setting());
    specs.insert(position, windows_accent_setting(accent));
    if backdrop_supported(major, build) {
        specs.insert(position, windows_backdrop_setting());
    }
    specs
}

/// The Windows-only backdrop choice inserted after `appearance.theme` on Windows settings pages.
#[must_use]
pub fn windows_backdrop_setting() -> SettingSpec {
    choice(
        spec(
            APPEARANCE_BACKDROP.path(),
            "Фон окна",
            "Сплошной фон, Mica (непрозрачный фон в тон обоев) или стекло (Acrylic). Когда окно не в фокусе, при выключенных эффектах прозрачности и в режиме высокой контрастности фон сплошной.",
            Choice,
        ),
        &[(APPEARANCE_BACKDROP_SOLID, "Сплошной"), (APPEARANCE_BACKDROP_MICA, "Mica"), (APPEARANCE_BACKDROP_ACRYLIC, "Стекло (Acrylic)")],
    )
}

/// The accent colour of the settings window, `stored` as it is kept: a colour of the user's own is a choice of the list only
/// while it is the one chosen, and a button under the row picks it.
#[must_use]
pub fn windows_accent_setting(stored: &str) -> SettingSpec {
    let mut accent = choice(
        spec(
            APPEARANCE_ACCENT.path(),
            "Цвет акцента",
            "Цвет открытой страницы, флажков и изменённых настроек в этом окне. Синий KeySwitch, цвет акцента из настроек Windows или свой.",
            Choice,
        ),
        &[(APPEARANCE_ACCENT_KEYSWITCH, "Синий KeySwitch"), (APPEARANCE_ACCENT_WINDOWS, "Как в Windows")],
    );
    if Rgb::from_hex(stored).is_some() {
        accent.choices.push((stored.to_owned(), format!("Свой ({})", stored.to_uppercase())));
    }
    accent
}

/// The size of the program's windows, a row of the Windows settings page alone: on Linux and macOS the system draws the
/// windows and has a scale of its own for them.
#[must_use]
pub fn windows_scale_setting() -> SettingSpec {
    let mut size = spec(
        APPEARANCE_WINDOW_SCALE.path(),
        "Размер окон",
        "Во сколько раз крупнее показывать окна KeySwitch. Добавляется к масштабу экрана и размеру текста Windows. Крупнее, чем помещается на экране, окна не становятся.",
        Choice,
    );
    size.choices = WINDOW_SCALE_PERCENTS.iter().map(|percent| (percent.to_string(), format!("{percent} %"))).collect();
    size
}

/// Why Windows will not play the sound file at `path` (`PlaySound`), in words for the user; None when nothing stands in
/// the way. `PlaySound` takes a name of at most `WINDOWS_SOUND_PATH_MAX_CHARACTERS` characters and looks for a name
/// that is not a full path in the current folder, the Windows folders and `PATH`
/// (https://learn.microsoft.com/en-us/previous-versions/dd743680(v=vs.85)), so such a name would play some other file or
/// none. `head` gives the start of the file (`sound_file_head`), None when there is none to read. In its asynchronous
/// mode `PlaySound` is not said to fail on a file it cannot play, so a file that is not RIFF WAVE with its `fmt ` chunk
/// is refused here, before it is played.
#[must_use]
pub fn windows_sound_file_problem(path: &str, head: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<String> {
    let mut start = path.chars();
    let drive = start.next().is_some_and(|letter| letter.is_ascii_alphabetic()) && start.next() == Some(':') && start.next().is_some_and(|slash| slash == '\\' || slash == '/');
    if !drive && !path.starts_with("\\\\") {
        return Some(format!("Укажите полный путь к файлу, с диском, например C:\\Звуки\\сигнал.wav. Сейчас указано: {path}"));
    }
    if path.encode_utf16().count() > WINDOWS_SOUND_PATH_MAX_CHARACTERS {
        return Some(format!(
            "Путь к файлу длиннее {WINDOWS_SOUND_PATH_MAX_CHARACTERS} знаков, такой Windows не сыграет. Положите файл в папку с путём короче."
        ));
    }
    let Some(bytes) = head(path) else { return Some(format!("Файл не найден: {path}")) };
    (!is_wave(&bytes)).then(|| format!("Файл не в формате WAV: {path}. Windows играет только файлы WAV."))
}

/// The first `WINDOWS_SOUND_HEADER_BYTES` of the file at `path`; None when it cannot be read (no file there, a folder, no
/// access).
#[must_use]
pub fn sound_file_head(path: &str) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(WINDOWS_SOUND_HEADER_BYTES).read_to_end(&mut head).ok()?;
    Some(head)
}

/// Whether `bytes`, the start of a file, are a RIFF WAVE file whose `fmt ` chunk comes before its `data`, as `PlaySound`
/// reads it. Each chunk is its id, its size and a body of that size padded to an even length.
fn is_wave(bytes: &[u8]) -> bool {
    let Some((header, mut rest)) = bytes.split_first_chunk::<RIFF_WAVE_HEADER_BYTES>() else { return false };
    if !header.starts_with(b"RIFF") || !header.ends_with(b"WAVE") {
        return false;
    }
    while let Some((id, after_id)) = rest.split_first_chunk::<RIFF_FIELD_BYTES>()
        && let Some((size, body)) = after_id.split_first_chunk::<RIFF_FIELD_BYTES>()
    {
        let size = u32::from_le_bytes(*size);
        match id {
            b"fmt " => return size >= WAVE_FORMAT_MIN_BYTES,
            b"data" => return false,
            _ => rest = body.get(size.to::<usize>().saturating_add((size % 2).to::<usize>())..).unwrap_or_default(),
        }
    }
    false
}

/// Whether `general.sound_file` names a file: a blank value is the system's sound.
#[must_use]
pub fn has_sound_file(file: &str) -> bool {
    !file.trim().is_empty()
}

/// What a settings window shows for `general.sound_file`: the file's name, or `SOUND_DEFAULT_LABEL` when none is set.
#[must_use]
pub fn sound_file_label(file: &str) -> String {
    if !has_sound_file(file) {
        return SOUND_DEFAULT_LABEL.to_owned();
    }
    std::path::Path::new(file).file_name().and_then(std::ffi::OsStr::to_str).unwrap_or(file).to_owned()
}

/// What a settings window says when the chosen file did not play: that it is not there, or that it would not play, with
/// `formats`, the files that play best on this system.
#[must_use]
pub fn sound_file_problem(file: &str, exists: bool, formats: &str) -> String {
    let name = sound_file_label(file);
    if exists {
        format!("Файл «{name}» не удалось сыграть, звучит системный звук. {formats}")
    } else {
        format!("Файл «{name}» не найден, звучит системный звук.")
    }
}

#[must_use]
pub fn update_settings() -> Vec<SettingSpec> {
    vec![
        spec(
            "updates.check_automatically",
            "Автоматически проверять обновления",
            &format!(
                "Проверять GitHub Releases после запуска и раз в {}.",
                quantity(UPDATE_CHECK_INTERVAL_MS.to::<f64>() / 1000.0 / 3600.0, HOURS)
            ),
            Bool,
        ),
        spec(
            "updates.install_automatically",
            "Автоматически устанавливать обновления",
            "Скачать проверенный Setup EXE, тихо обновить KeySwitch и перезапустить его.",
            Bool,
        ),
    ]
}

/// What the text of an abbreviation may hold, shown under its field (`ks_config::snippets::render_snippet`). `pastes`: the
/// backend can paste through the clipboard; a Wayland session cannot reach it, and refuses what only a paste puts in.
#[must_use]
pub fn snippet_template_hint(pastes: bool) -> String {
    let lines = if pastes {
        "Новая строка — Enter: текст из нескольких строк вставляется через буфер обмена, и буфер получает прежнее содержимое назад."
    } else {
        "Новая строка — Enter. В сеансе Wayland буфер обмена программе недоступен: текст из нескольких строк, {clipboard} и \
         символы, которых нет в раскладках, здесь не вставляются, сокращение остаётся как набрано."
    };
    format!(
        "В тексте можно написать: {{date}} — сегодняшняя дата (ДД.ММ.ГГГГ), {{date:YYYY-MM-DD}} — дата в своём виде (YYYY, YY, \
         MM, DD, HH, mm, ss), {{time}} — время, {{datetime}} — дата и время, {{clipboard}} — текст из буфера обмена. Русские имена \
         тоже подходят: {{дата}}, {{время}}, {{датавремя}}, {{буфер}}. Фигурные скобки сами по себе — {{{{ и }}}}. {lines}"
    )
}

/// Shown with the list of abbreviations. `tab`: a Tab is kept back until the abbreviation before it is replaced, as an
/// Enter is; X11 keeps the Enter back alone, and a Tab reaches the window first there. `pastes` as
/// for `snippet_template_hint`. `ghost`: the text of an abbreviation begun can be shown at the caret, which a Wayland
/// session cannot do without taking the keyboard from the field (`Shared::set_snippet_ghost_drawn`).
#[must_use]
pub fn snippet_settings(tab: bool, pastes: bool, ghost: bool) -> Vec<SettingSpec> {
    let keys = if tab { "пробела, знака, Enter или Tab" } else { "пробела, знака или Enter" };
    let text = if pastes { "в том числе из нескольких строк, с датой и текстом из буфера обмена" } else { "с датой и временем" };
    let mut specs = vec![
        spec(
            GENERAL_SNIPPETS.path(),
            "Раскрывать сокращения",
            &format!(
                "Набранное сокращение после {keys} заменяется своим текстом, {text}. Сокращение узнаётся и набранное в другой \
                 раскладке (;sig как жышп), но только с теми же заглавными буквами; внутри слова оно не раскрывается."
            ),
            Bool,
        ),
        spec(
            GENERAL_SNIPPETS_INSTANT.path(),
            SNIPPETS_INSTANT_TITLE,
            "Сокращение заменяется сразу после своей последней буквы, без пробела и знака. Если с него начинается другое \
             сокращение или слово из словаря (addr — address), оно ждёт пробела или знака, как обычно.",
            Bool,
        ),
    ];
    if ghost {
        specs.push(spec(
            GENERAL_SNIPPETS_GHOST.path(),
            SNIPPETS_GHOST_TITLE,
            "Когда набранное совпадает с началом сокращения, его текст показывается у курсора, и Tab подставляет его. Пока \
             текста у курсора нет, Tab работает как обычно.",
            Bool,
        ));
    }
    specs
}

/// Shown with the list of switching rules.
#[must_use]
pub fn rule_settings() -> Vec<SettingSpec> {
    vec![spec(DETECTION_REMEMBER_RETYPED.path(), REMEMBER_RETYPED_TITLE, &format!("{REMEMBER_RETYPED_DESCRIPTION}."), Bool)]
}

#[must_use]
pub fn diagnostic_settings() -> Vec<SettingSpec> {
    vec![spec(
        "diagnostics.technical_logging",
        "Записывать технический журнал",
        "Сохранять решения распознавания, оценки и названия приложений. Журнал может содержать введённые слова; в приложениях-исключениях текст скрывается.",
        Bool,
    )]
}

#[must_use]
pub fn application_settings() -> Vec<SettingSpec> {
    MENTION_HEADS.iter().map(|head| spec(head.setting, head.title, head.description, Bool)).collect()
}

// ------------------------------------------------------------------------------------------------ reading settings

/// Python's truth value of a JSON value, as `bool(self.settings.get(path, ...))` reads it.
#[must_use]
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Null => false,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// Python's `str(value)` of a settings value.
#[must_use]
pub fn py_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Null => "None".to_owned(),
        other @ (Value::Number(_) | Value::Array(_) | Value::Object(_)) => other.to_string(),
    }
}

/// The text a control shows for the stored value: a choice shows its label.
pub fn control_text(spec: &SettingSpec, stored: Option<&Value>) -> String {
    let text = stored.map_or_else(String::new, py_str);
    if spec.kind == Choice {
        return spec.choices.iter().find(|(key, _)| *key == text).map_or(text, |(_, label)| label.clone());
    }
    text
}

/// `_save_choice`: the stored value of the label that was picked; an unknown label is stored as it is.
#[must_use]
pub fn choice_value(spec: &SettingSpec, selected: &str) -> String {
    spec.choices.iter().find(|(_, label)| label == selected).map_or_else(|| selected.to_owned(), |(key, _)| key.clone())
}

/// What `_save_number` stores and shows for the text of a number box; None when the text is no number, which restores
/// the stored value.
#[must_use]
pub fn parse_number(spec: &SettingSpec, text: &str) -> Option<(Value, String)> {
    let cleaned = pystr::strip(text).replace(',', ".");
    let mut numeric: f64 = cleaned.parse().ok()?;
    if numeric.is_nan() {
        // max(minimum, min(maximum, nan)) is the maximum in Python.
        numeric = spec.maximum;
    }
    let numeric = spec.minimum.max(numeric.min(spec.maximum));
    if spec.kind == Int {
        let value = numeric.round_ties_even().to::<i64>();
        return Some((json!(value), value.to_string()));
    }
    let scale = 10f64.powi(NUMBER_DISPLAY_DECIMAL_PLACES);
    let value = (numeric * scale).round_ties_even() / scale;
    Some((json!(value), format!("{value:?}")))
}

/// The value one press of a spin arrow gives: the shown number plus `steps` of the setting's step.
#[must_use]
pub fn stepped_text(spec: &SettingSpec, shown: &str, steps: i32) -> String {
    let cleaned = pystr::strip(shown).replace(',', ".");
    let current: f64 = cleaned.parse().unwrap_or(spec.minimum);
    let next = (current + spec.step * f64::from(steps)).clamp(spec.minimum, spec.maximum);
    if spec.kind == Int { format!("{}", next.round_ties_even().to::<i64>()) } else { format!("{:?}", (next * 100.0).round_ties_even() / 100.0) }
}

// ------------------------------------------------------------------------------------------------------ exclusions

/// `_string_list`: the strings of a list setting that are not blank.
pub fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items.iter().map(py_str).filter(|item| !pystr::strip(item).is_empty()).collect(),
        _ => Vec::new(),
    }
}

/// `sorted(items, key=str.casefold)`.
#[must_use]
pub fn sorted_casefold(mut items: Vec<String>) -> Vec<String> {
    items.sort_by_cached_key(|item| pystr::casefold(item));
    items
}

/// `_add_application`: the list with the program added, or None when there is nothing to store.
#[must_use]
pub fn with_application(mut applications: Vec<String>, identifier: &str) -> Option<Vec<String>> {
    let normalized = pystr::casefold(pystr::strip(identifier));
    if normalized.is_empty() || applications.iter().any(|item| pystr::casefold(item) == normalized) {
        return None;
    }
    applications.push(normalized);
    Some(applications)
}

/// `_add_word`: the list with the word added, or None when it is blank or already there.
#[must_use]
pub fn with_word(mut words: Vec<String>, word: &str) -> Option<Vec<String>> {
    let word = pystr::strip(word);
    if word.is_empty() || words.iter().any(|item| pystr::casefold(item) == pystr::casefold(word)) {
        return None;
    }
    words.push(word.to_owned());
    Some(words)
}

/// `_remove_application` and `_remove_word`: the list without the value, compared by case folding.
#[must_use]
pub fn without(items: Vec<String>, value: &str) -> Vec<String> {
    let folded = pystr::casefold(value);
    items.into_iter().filter(|item| pystr::casefold(item) != folded).collect()
}

/// The label of a catalog entry in the combo box: `name — identifier`.
#[must_use]
pub fn catalog_label(name: &str, identifier: &str) -> String {
    format!("{name} — {identifier}")
}

// --------------------------------------------------------------------------------------------- status and listings

/// What the settings window says of a hotkey that can never fire (`ks_engine::engine::Hotkey::problem`) typed for the
/// setting at `path`. A modifier alone typed for the conversion hotkey gets where such a key can be chosen for it.
#[must_use]
pub fn hotkey_problem_text(path: &str, problem: &HotkeyProblem) -> String {
    let message = problem.message();
    if *problem == HotkeyProblem::NoKey && path == HOTKEYS_CONVERT_LAST.path() {
        return format!("{message}. Одиночный левый или правый Ctrl либо Shift для этой команды выбирается в настройке «{CONVERT_LAST_KEY_TITLE}»");
    }
    message
}

/// Whether a setting is a hotkey: its text is checked before it is stored (`ks_engine::engine::Hotkey::problem`).
#[must_use]
pub fn is_hotkey_setting(path: &str) -> bool {
    path.starts_with(HOTKEY_SETTINGS_PREFIX)
}

/// The hotkeys that may have one combination between them. A press converts the last word, and where there is none to
/// convert, the selection; with nothing selected it switches the layout, as the conversion hotkey does with nothing to
/// convert. Two quick taps of the layout switch key choose the same way (`ks_engine`'s `schedule_conversion`).
pub const SHARED_HOTKEYS: [&str; 2] = [HOTKEYS_CONVERT_LAST.path(), HOTKEYS_SELECTION_LAYOUT.path()];

/// Every hotkey a settings window shows, the settings `hotkey_refusal` compares a new combination with.
pub const HOTKEY_KEYS: [Key<String>; 7] = [
    HOTKEYS_TOGGLE,
    HOTKEYS_CONVERT_LAST,
    HOTKEYS_UNDO,
    HOTKEYS_SELECTION_LAYOUT,
    HOTKEYS_SELECTION_CASE,
    HOTKEYS_SELECTION_TRANSLITERATE,
    HOTKEYS_SELECTION_SNIPPET,
];

/// The title every settings window gives the hotkey at `path` (`HOTKEY_TITLES`, `SELECTION_HOTKEY_TITLES`); empty for a
/// path that is no hotkey.
#[must_use]
pub fn hotkey_title(path: &str) -> &'static str {
    let name = path.strip_prefix(HOTKEY_SETTINGS_PREFIX);
    HOTKEY_TITLES.iter().chain(&SELECTION_HOTKEY_TITLES).find(|(key, _)| name == Some(*key)).map_or("", |(_, title)| *title)
}

/// Why the hotkey `value`, typed for the setting at `path`, is not stored; None for one that is. Refused are a hotkey that
/// can never fire (`ks_engine::engine::Hotkey::problem`, which `key_exists` answers as there) and one that another command
/// has already: a press of it ran the command that comes first and never the other, and nothing said so. The commands of
/// `SHARED_HOTKEYS` may share one. A value the setting holds already is not held against the others: it was stored before
/// this check, and refused, it would only be said again each time the field is left.
#[must_use]
pub fn hotkey_refusal(settings: &SettingsStore, path: &str, value: &str, key_exists: impl Fn(&str) -> bool) -> Option<String> {
    if let Some(problem) = Hotkey::problem(value, key_exists) {
        return Some(hotkey_problem_text(path, &problem));
    }
    let value = value.trim();
    let stored = |key: Key<String>| settings.read(key).map(|held| held.trim().to_owned());
    if HOTKEY_KEYS.into_iter().find(|key| key.path() == path).and_then(stored).as_deref() == Some(value) {
        return None;
    }
    let typed = Hotkey::new(value);
    let shared = |other: &str| SHARED_HOTKEYS.contains(&path) && SHARED_HOTKEYS.contains(&other);
    let other = HOTKEY_KEYS
        .into_iter()
        .filter(|other| other.path() != path && !shared(other.path()))
        .find(|other| stored(*other).is_some_and(|held| typed.fires_with(&Hotkey::new(&held))))?;
    Some(format!(
        "«{value}» уже назначено команде «{}»: одно сочетание выполняет одну команду. Одно на двоих можно задать только \
         командам «{}» и «{}». Выберите другое сочетание или сначала смените его там",
        hotkey_title(other.path()),
        hotkey_title(SHARED_HOTKEYS[0]),
        hotkey_title(SHARED_HOTKEYS[1])
    ))
}

/// The title of the settings window on every system: the name of the program and the version running, so that the window,
/// the taskbar and a screenshot of either say which version it is.
#[must_use]
pub fn settings_window_title(version: &str) -> String {
    format!("KeySwitch {version}")
}

/// How many times larger the windows of the program are shown for the stored value of `appearance.window_scale`: a size of
/// the list the settings window offers, or the size they have without the setting for any other value.
#[must_use]
pub fn window_scale_factor(stored: &str) -> f64 {
    WINDOW_SCALE_PERCENTS.into_iter().find(|percent| percent.to_string() == stored).map_or(1.0, |percent| f64::from(percent) / 100.0)
}

/// The DPI the windows of the program lay out and draw at: the monitor's `dpi` grown by the «Text size» of Windows
/// (Settings, Accessibility, Text size) and the size chosen for them in the settings (`window_scale_factor`), whose
/// product `scale` is. The whole window grows with its text, so a control keeps room for the text it holds. A factor
/// outside the documented range of the text size, or none the system gave (NaN), is taken at its nearest edge.
#[must_use]
pub fn text_scaled_dpi(dpi: i32, scale: f64) -> i32 {
    let factor = if scale.is_nan() { TEXT_SCALE_FACTOR_MIN } else { scale.clamp(TEXT_SCALE_FACTOR_MIN, TEXT_SCALE_FACTOR_MAX) };
    (dpi.to::<f64>() * factor).round().to::<i32>()
}

/// `text_scaled_dpi` with the size chosen for the windows in the settings (`window_scale`), which grows them no further than
/// `widest`, the DPI at which the least width designed for the settings window is as wide as the screen. Past it that window
/// came out broken: twice as large on a 1920 x 1080 screen at 150 %, it had fields over their titles, buttons past its edge
/// and no room in the sidebar for the last four pages. The text size of Windows (`text_scale`) grows the windows as it did
/// without the setting.
#[must_use]
pub fn window_scaled_dpi(dpi: i32, text_scale: f64, window_scale: f64, widest: i32) -> i32 {
    text_scaled_dpi(dpi, text_scale * window_scale).min(widest.max(text_scaled_dpi(dpi, text_scale)))
}

/// The last engine snapshot the tray and the status of the settings window were handed. They show whether the engine runs
/// and switches, the layout, the count of corrections and the last action or error, but not the word typed so far, with
/// which the engine updates its snapshot at every key: `changed` lets on only a snapshot that changes what they show, so
/// the main thread is not woken to draw the same for every key typed.
#[derive(Default)]
pub struct ShownStatus(Mutex<Option<EngineSnapshot>>);

impl ShownStatus {
    /// Whether `snapshot` shows anything the last one let on did not; if so, it is the last one let on.
    pub fn changed(&self, snapshot: &EngineSnapshot) -> bool {
        fn shown(one: &EngineSnapshot) -> (bool, bool, i64, i64, &str, &str) {
            (one.running, one.enabled, one.current_group, one.correction_count, &one.last_action, &one.last_error)
        }
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if last.as_ref().is_some_and(|last| shown(last) == shown(snapshot)) {
            return false;
        }
        *last = Some(snapshot.clone());
        true
    }
}

/// The engine's status line (`_apply_snapshot`).
#[must_use]
pub fn status_line(enabled: bool, running: bool) -> &'static str {
    if enabled && running {
        "Автокоррекция включена"
    } else if !enabled {
        "Автокоррекция на паузе"
    } else {
        "Движок остановлен"
    }
}

/// A history row (`_insert_history`): time, was, became, application, confidence.
#[must_use]
pub fn history_row(entry: &HistoryEntry) -> [String; 5] {
    [
        entry.timestamp.clone(),
        entry.original.clone(),
        entry.replacement.clone(),
        entry.application.clone(),
        format!("{:.2}", entry.confidence),
    ]
}

/// A row of the rules list (`_refresh_learning_rules`).
#[must_use]
pub fn rule_row(rule: &LearnedRule) -> [String; 4] {
    [rule.pattern.clone(), other_layout_text(&rule.pattern, rule.source_group), condition_text(rule), action_text(rule)]
}

#[must_use]
pub fn learning_count_text(count: usize) -> String {
    if count > 0 { format!("Правил: {count}") } else { "Правил пока нет".to_owned() }
}

#[must_use]
pub fn snippet_count_text(count: usize) -> String {
    if count > 0 { format!("Сокращений: {count}") } else { "Сокращений пока нет".to_owned() }
}

/// What every settings window says of `detection.convert_last_key`: the words of the engine (`CONVERT_LAST_KEY_DESCRIPTION`) in
/// shorter sentences, the first of which the row shows.
pub const CONVERT_LAST_KEY_TEXT: &str = "Нажатие и отпускание выбранной клавиши без других клавиш делает то же, что «Преобразовать последнее \
    слово». Меняется раскладка последнего слова, а если слова нет, выделенного вами текста; если нет и \
    выделения, переключается раскладка. Двойное нажатие предлагает правило переключения для этого слова. \
    Shift с буквой, щелчок или прокрутка с зажатой клавишей, Ctrl+C и долгое удержание ничего не меняют. \
    Клавишу, которая уже переключает раскладку одной клавишей, выбрать нельзя. Не включайте, если система \
    уже переключает раскладку этой клавишей. С залипанием клавиш не работает. Если включён ввод от других \
    программ, слово преобразует и нажатие с удалённого компьютера";

/// What a settings row shows of its description under the title, and the tooltip with the whole of it when that is more:
/// the first sentence, always to its end. A sentence ends at a stop followed by a space and a capital letter, so «т. е.» and
/// «ICAO Doc 9303» do not end it.
#[must_use]
pub fn description_parts(description: &str) -> (String, Option<String>) {
    let characters: Vec<char> = description.chars().collect();
    let end = characters
        .windows(3)
        .position(|three| matches!(three[0], '.' | '!' | '?') && three[1] == ' ' && three[2].is_uppercase())
        .map_or(characters.len(), |stop| stop + 1);
    let shown: String = characters[..end].iter().collect();
    let whole = (shown != description).then(|| description.to_owned());
    (shown, whole)
}

/// The text of an abbreviation in one row: its lines joined with ↵, cut short at `SNIPPET_PREVIEW_MAX_CHARACTERS`.
#[must_use]
pub fn snippet_preview(replacement: &str) -> String {
    let single = normalize_newlines(replacement).replace('\n', " ↵ ");
    if pystr::len(&single) > SNIPPET_PREVIEW_MAX_CHARACTERS {
        let head: String = single.chars().take(SNIPPET_PREVIEW_MAX_CHARACTERS - 1).collect();
        format!("{head}…")
    } else {
        single
    }
}

/// A row of the snippets list: trigger and single-line preview of its replacement.
#[must_use]
pub fn snippet_row(snippet: &Snippet) -> [String; 2] {
    [snippet.trigger.clone(), snippet_preview(&snippet.replacement)]
}

/// What the editor of abbreviations in the settings window works on, the same on every system: an abbreviation of the
/// list put in it, which «Сохранить» changes (under a new name too), or a new one. «Новое», a save that went through and
/// the edited one leaving the list start a new one. Saving never overwrites another abbreviation of the list: the store
/// refuses that (`SnippetStore::save`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnippetEditor {
    editing: Option<String>,
}

impl SnippetEditor {
    /// `trigger` of the list put in the editor.
    pub fn edit(&mut self, trigger: &str) {
        self.editing = Some(trigger.to_owned());
    }

    /// The abbreviation the user named put in the editor, where the list is no list to pick from (macOS): it, or why not.
    pub fn open<'a>(&mut self, snippets: &'a [Snippet], trigger: &str) -> Result<&'a Snippet, String> {
        let name = trigger.trim();
        let Some(found) = snippets.iter().find(|snippet| snippet.trigger == name) else {
            return Err(if name.is_empty() { "Укажите сокращение из списка".to_owned() } else { format!("Сокращения «{name}» нет в списке") });
        };
        self.edit(&found.trigger);
        Ok(found)
    }

    /// «Новое», or a save that went through: what the editor holds next is a new abbreviation.
    pub fn start_new(&mut self) {
        self.editing = None;
    }

    /// The list as it is now: an abbreviation that left it is edited no longer.
    pub fn list_changed(&mut self, snippets: &[Snippet]) {
        if self.editing.as_ref().is_some_and(|edited| !snippets.iter().any(|snippet| snippet.trigger == *edited)) {
            self.editing = None;
        }
    }

    /// The abbreviation «Сохранить» changes, if any: `previous` of `SnippetStore::save`.
    #[must_use]
    pub fn editing(&self) -> Option<&str> {
        self.editing.as_deref()
    }

    /// What the window shows above the editor.
    #[must_use]
    pub fn status(&self) -> String {
        match &self.editing {
            Some(trigger) => format!("Изменяется «{trigger}»: «Сохранить» заменит его, «Новое» начнёт другое сокращение"),
            None => "Новое сокращение: «Сохранить» добавит его в список".to_owned(),
        }
    }
}

/// `_refresh_log_state`: whether the journal is really being written, and how large. `status` is `log_status()`.
#[must_use]
pub fn log_state_text(status: &LogStatus, path: &str, rotation: &str) -> String {
    let size = status.size;
    let installed = status.installed;
    let state = if !installed {
        "журнал не ведётся: обработчик не установлен".to_owned()
    } else if size < 0 {
        "журнал не ведётся: файл недоступен".to_owned()
    } else if size == 0 {
        "файл пуст: записей ещё нет".to_owned()
    } else {
        format!("записывается, {:.1} КБ", size.to::<f64>() / 1024.0)
    };
    format!("Файл журнала: {path}\nСостояние: {state}\nРотация в режиме диагностики: {rotation}, включение начинает новый файл")
}

#[must_use]
pub fn locations_text(settings: &str, history: &str, rules: &str, log: &str) -> String {
    format!("Настройки: {settings}\nИстория: {history}\nПравила переключения: {rules}\nЖурнал: {log}")
}

#[must_use]
pub fn capture_hint_text() -> String {
    format!(
        "После закрытия подсказки переключитесь на нужное приложение. KeySwitch определит его через {}.",
        quantity(f64::from(crate::constants::APPLICATION_CAPTURE_DELAY_MS) / 1000.0, SECONDS)
    )
}

// ------------------------------------------------------------------------------------------------------ diagnostics

/// What the About page's report is made of.
pub struct DiagnosticsInput {
    pub version: String,
    pub available: bool,
    pub session_type: String,
    pub display: String,
    pub record_version: String,
    pub xtest_version: String,
    pub xkb_version: String,
    pub current_group: i64,
    pub current_layout: String,
    pub intent_model: Value,
    pub context_model: Map<String, Value>,
    pub prefix_model: Map<String, Value>,
    pub autostart: Value,
    pub technical_logging: bool,
    pub technical_log: String,
    pub log: LogStatus,
    pub settings: String,
    pub data: String,
    pub error: String,
    /// What keeps the words from being corrected now (`Trouble::advice`), nothing when nothing does.
    pub trouble: String,
}

/// `_diagnostics`: the report as indented JSON with the Russian text left readable.
#[must_use]
pub fn diagnostics_text(input: &DiagnosticsInput, mode: Value, read_field: Value, last_action: &str, early_switch: Value) -> String {
    let mut context = input.context_model.clone();
    context.insert("mode".into(), mode);
    context.insert("read_field".into(), read_field);
    context.insert("last_action".into(), json!(last_action));
    let mut prefix = input.prefix_model.clone();
    prefix.insert("early_switch".into(), early_switch);
    let payload = json!({
        "keyswitch": input.version,
        "available": input.available,
        "session_type": input.session_type,
        "desktop": input.display,
        "keyboard_hook": input.record_version,
        "injection": input.xtest_version,
        "layouts": input.xkb_version,
        "current_group": input.current_group,
        "current_layout": input.current_layout,
        "intent_model": input.intent_model,
        "context_model": context,
        "prefix_model": prefix,
        "autostart": input.autostart,
        "technical_logging": input.technical_logging,
        "technical_log": input.technical_log,
        "log": input.log,
        "settings": input.settings,
        "data": input.data,
        "error": input.error,
        "not_correcting": input.trouble,
    });
    let options = ks_text::pyjson::JsonOptions {
        ensure_ascii: false,
        indent: Some(ks_text::pyjson::Indent::Spaces(2)),
        ..ks_text::pyjson::JsonOptions::default()
    };
    ks_text::pyjson::json_dumps(&payload, &options)
}

// --------------------------------------------------------------------------------------------------------- updates

/// The update manager as the window uses it (the Python's `UpdateManager`); `ks-updates` implements it.
pub use ks_updates::{UpdateController, UpdateObserver, UpdatePhase, UpdateSnapshot};

/// The controller used until the real one is wired in: it never finds an update.
pub struct NoUpdates {
    pub version: String,
}

impl UpdateController for NoUpdates {
    fn snapshot(&self) -> UpdateSnapshot {
        UpdateSnapshot {
            phase: UpdatePhase::Idle,
            message: "Проверка обновлений недоступна в этой сборке".to_owned(),
            current_version: self.version.clone(),
            available_version: String::new(),
            release_url: String::new(),
            progress: 0,
        }
    }

    fn subscribe(&self, _callback: UpdateObserver) {}

    fn check(&self, _automatic: bool, _install_automatically: bool) -> bool {
        false
    }

    fn install_available(&self) -> bool {
        false
    }

    fn installation_failed(&self, _error: &dyn fmt::Display) {}
}

/// What `_apply_update_snapshot` shows for a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateView {
    pub status: String,
    pub version: String,
    pub progress: String,
    pub check_enabled: bool,
    pub install_enabled: bool,
    pub release_enabled: bool,
}

#[must_use]
pub fn update_view(snapshot: &UpdateSnapshot) -> UpdateView {
    // The manager takes no check while an update installs either: the button would do nothing.
    let busy = matches!(snapshot.phase, UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::Installing);
    UpdateView {
        status: snapshot.message.clone(),
        version: if snapshot.available_version.is_empty() {
            format!("Установлена версия {}", snapshot.current_version)
        } else {
            format!("Доступна версия {}", snapshot.available_version)
        },
        progress: if snapshot.phase == UpdatePhase::Downloading { format!("Загрузка: {}%", snapshot.progress) } else { String::new() },
        check_enabled: !busy,
        // A version that did not go in is there to be tried again.
        install_enabled: !busy && !snapshot.available_version.is_empty(),
        release_enabled: !snapshot.release_url.is_empty(),
    }
}

// ------------------------------------------------------------------------------------------------------------ theme

/// `dark_theme`: the user's choice, or the system's when the choice is left to it; an unknown value reads as the system's.
pub fn dark_theme(theme: &str, system_dark: impl FnOnce() -> bool) -> bool {
    match theme {
        "light" => false,
        "dark" => true,
        _ => system_dark(),
    }
}

/// `dark_from_apps_use_light_theme`: 0 asks apps to be dark; anything else, and no value, is light.
#[must_use]
pub fn dark_from_apps_use_light_theme(value: Option<i64>) -> bool {
    value == Some(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// A Win32 COLORREF.
    #[must_use]
    pub fn colorref(self) -> u32 {
        u32::from(self.0) | u32::from(self.1) << 8 | u32::from(self.2) << 16
    }

    /// `part` of `whole` of this colour, the rest of `other`.
    #[must_use]
    pub fn mixed(self, other: Rgb, part: i32, whole: i32) -> Rgb {
        let mix = |own: u8, other: u8| ((i32::from(own) * part + i32::from(other) * (whole - part)) / whole).low::<u8>();
        Rgb(mix(self.0, other.0), mix(self.1, other.1), mix(self.2, other.2))
    }

    /// The colour of a COLORREF, whose highest byte says nothing of it.
    #[must_use]
    pub fn from_colorref(value: u32) -> Rgb {
        let [red, green, blue, _] = value.to_le_bytes();
        Rgb(red, green, blue)
    }

    /// `#rrggbb`, as a setting keeps a colour.
    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    #[must_use]
    pub fn from_hex(text: &str) -> Option<Rgb> {
        let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()))?;
        let value = u32::from_str_radix(digits, 16).ok()?;
        let [blue, green, red, _] = value.to_le_bytes();
        Some(Rgb(red, green, blue))
    }

    /// How bright the eye takes the colour for, from 0 to 1 (WCAG 2, relative luminance).
    fn light(self) -> f64 {
        let part = |value: u8| {
            let value = value.to::<f64>() / 255.0;
            if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(self.0) + 0.7152 * part(self.1) + 0.0722 * part(self.2)
    }

    /// The contrast of two colours (WCAG 2), from 1 to 21.
    #[must_use]
    pub fn contrast(self, other: Rgb) -> f64 {
        let (one, other) = (self.light(), other.light());
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    /// Text on a ground of this colour: white, or dark where white is not seen.
    #[must_use]
    pub fn text_on(self) -> Rgb {
        let white = Rgb(0xff, 0xff, 0xff);
        if white.contrast(self) >= ON_ACCENT_CONTRAST_MIN { white } else { palette(false).foreground }
    }

    /// This colour with as little of the text of `ground` in it as gives it the contrast `least` to that ground.
    fn told_from(self, ground: Rgb, least: f64) -> Rgb {
        let text = ground.text_on();
        (0..=255).map(|part| text.mixed(self, part, 255)).find(|colour| colour.contrast(ground) >= least).unwrap_or(text)
    }
}

/// KeySwitch's own accent colour, the same on every system.
pub const ACCENT: Rgb = Rgb(0x4f, 0x7c, 0xff);

/// The accent colour for the stored value of `appearance.accent`: the one of Windows (`system`, None when it keeps none), a
/// colour of the user's own, or KeySwitch's, which an unknown value gives too.
#[must_use]
pub fn accent_colour(stored: &str, system: Option<Rgb>) -> Rgb {
    if stored == APPEARANCE_ACCENT_WINDOWS { system } else { Rgb::from_hex(stored) }.unwrap_or(ACCENT)
}

/// The colours `_apply_theme` sets for each of the two schemes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub background: Rgb,
    pub content: Rgb,
    pub sidebar: Rgb,
    pub foreground: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    /// Text in the accent colour, and the ticks on it.
    pub accent_text: Rgb,
    pub on_accent: Rgb,
    /// The face of the page of the sidebar that is open, the accent colour told from the sidebar, and its name on it.
    pub open: Rgb,
    pub on_open: Rgb,
    pub navigation_hover: Rgb,
    pub error: Rgb,
    pub sidebar_text: Rgb,
    pub sidebar_muted: Rgb,
    /// Lines of a section frame and a field's border.
    pub line: Rgb,
    /// The face of an edit box and of a push button.
    pub field: Rgb,
}

#[must_use]
pub fn palette(dark: bool) -> Palette {
    let (background, content, sidebar, foreground, muted, line, field) = if dark {
        (Rgb(0x18, 0x1a, 0x1f), Rgb(0x20, 0x23, 0x2a), Rgb(0x11, 0x13, 0x18), Rgb(0xf4, 0xf6, 0xfb), Rgb(0xae, 0xb5, 0xc4), Rgb(0x3a, 0x3f, 0x4b), Rgb(0x2b, 0x2f, 0x38))
    } else {
        (Rgb(0xf4, 0xf6, 0xf9), Rgb(0xff, 0xff, 0xff), Rgb(0x18, 0x23, 0x3a), Rgb(0x18, 0x20, 0x33), Rgb(0x66, 0x70, 0x85), Rgb(0xd0, 0xd5, 0xdd), Rgb(0xff, 0xff, 0xff))
    };
    Palette {
        dark,
        background,
        content,
        sidebar,
        foreground,
        muted,
        accent: ACCENT,
        accent_text: ACCENT,
        on_accent: Rgb(0xff, 0xff, 0xff),
        open: ACCENT,
        on_open: Rgb(0xff, 0xff, 0xff),
        navigation_hover: ACCENT.mixed(sidebar, NAVIGATION_HOVER_OPACITY.to::<i32>(), 255),
        error: Rgb(0xe5, 0x48, 0x4d),
        sidebar_text: Rgb(0xff, 0xff, 0xff),
        sidebar_muted: Rgb(0xae, 0xbb, 0xd1),
        line,
        field,
    }
}

/// The learning prompt's colours (`WindowsLearningPrompt`), the same in both schemes.
pub const PROMPT_BORDER: Rgb = Rgb(0x76, 0x57, 0xff);
pub const PROMPT_CARD: Rgb = Rgb(0x17, 0x1a, 0x21);
pub const PROMPT_TITLE_COLOR: Rgb = Rgb(0xff, 0xff, 0xff);
pub const PROMPT_WORD_COLOR: Rgb = Rgb(0x9a, 0x84, 0xff);
pub const PROMPT_HINT_COLOR: Rgb = Rgb(0xb7, 0xbd, 0xc9);

/// Where the prompt goes: centred over the caret, above it, kept inside the virtual screen. `screen` is
/// `(x, y, width, height)` of the virtual screen.
#[must_use]
pub fn prompt_position(anchor: (i32, i32), size: (i32, i32), screen: (i32, i32, i32, i32), gap: i32, margin: i32) -> (i32, i32) {
    let (width, height) = size;
    let x = anchor.0 - width / 2;
    let y = anchor.1 - height - gap;
    let (left, top, screen_width, screen_height) = screen;
    // max(low, min(value, high)) as the Python writes it: the lower bound wins when the screen is too small.
    let x = (left + margin).max(x.min(left + screen_width - width - margin));
    let y = (top + margin).max(y.min(top + screen_height - height - margin));
    (x, y)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use ks_config::config::default_settings;

    fn status_of_nothing() -> LogStatus {
        LogStatus { path: "x.log".to_owned(), installed: false, level: "WARNING", size: -1, technical: false }
    }

    /// A window stretched one way, and back, asks for the height of a text at every step: it is told as it would be measured, and is measured
    /// at few of the steps.
    #[test]
    fn a_text_is_measured_at_few_of_the_widths_it_is_asked_for() {
        let lines = |width: i32| 1 + 1000 / width;
        let measured = std::cell::Cell::new(0);
        let measure = |width: i32| {
            measured.set(measured.get() + 1);
            lines(width)
        };
        let mut heights = Heights::default();
        let mut asked = |widths: &mut dyn Iterator<Item = i32>| {
            measured.set(0);
            for width in widths {
                assert_eq!(heights.at(width, measure), lines(width), "{width}");
            }
            measured.get()
        };
        assert!(asked(&mut (400..900).step_by(7)) <= 30);
        assert!(asked(&mut (200..900).rev().step_by(7)) <= 60);
        assert_eq!(asked(&mut (400..900).step_by(7)), 0);
        assert_eq!(Heights::default().at(1, |_| 5), 5);
    }

    #[test]
    fn the_sound_file_says_what_plays_and_for_how_long() {
        let everywhere = find(&system_settings(), "general.sound_file").description.clone();
        let windows = find(&windows_system_settings(10, WINDOWS_BACKDROP_MIN_BUILD, "keyswitch"), "general.sound_file").description.clone();
        assert_eq!(everywhere, "Звуковой файл для сигнала исправления; пустое поле — системный звук. Длинный файл обрывается через 5 секунд.");
        assert_eq!(windows, "Файл WAV для сигнала исправления (другие форматы Windows не играет); пустое поле — системный звук. Длинный файл обрывается через 5 секунд.");
        // The rest of the page is the same on both but the look of the windows, on a Windows that has no background row.
        let others = |specs: Vec<SettingSpec>| specs.into_iter().filter(|spec| !["general.sound_file", "appearance.accent", "appearance.window_scale"].contains(&spec.path.as_str())).map(|spec| spec.description).collect::<Vec<_>>();
        assert_eq!(others(system_settings()), others(windows_system_settings(10, WINDOWS_BACKDROP_MIN_BUILD - 1, "keyswitch")));
    }

    #[test]
    fn a_windows_sound_file_is_a_full_path_short_enough_to_a_file() {
        let there = |path: &str| path.ends_with("there.wav").then(|| riff(*b"WAVE", &[(b"fmt ", &[0; 16]), (b"data", &[0; 4])]));
        for path in ["C:\\Звуки\\there.wav", "d:/sounds/there.wav", "\\\\server\\share\\there.wav"] {
            assert_eq!(windows_sound_file_problem(path, &there), None, "{path}");
        }
        assert_eq!(windows_sound_file_problem("C:\\Звуки\\gone.wav", &there).unwrap(), "Файл не найден: C:\\Звуки\\gone.wav");
        // A name that is no full path: PlaySound would look for it in the current folder, the Windows folders and PATH.
        for path in ["there.wav", "", "C:there.wav", "1:\\there.wav", "C", "C:", "\\there.wav"] {
            assert!(windows_sound_file_problem(path, &there).unwrap().starts_with("Укажите полный путь"), "{path}");
        }
        // 255 characters with the NUL PlaySound adds are 256: the longest it takes.
        let longest = format!("C:\\{}there.wav", "я".repeat(WINDOWS_SOUND_PATH_MAX_CHARACTERS - "C:\\there.wav".len()));
        assert_eq!(longest.encode_utf16().count(), WINDOWS_SOUND_PATH_MAX_CHARACTERS);
        assert_eq!(windows_sound_file_problem(&longest, &there), None);
        let longer = longest.replacen("C:\\", "C:\\я", 1);
        assert_eq!(
            windows_sound_file_problem(&longer, &there).unwrap(),
            "Путь к файлу длиннее 255 знаков, такой Windows не сыграет. Положите файл в папку с путём короче."
        );
    }

    /// A RIFF file of `form` with `chunks`, each padded to an even length.
    fn riff(form: [u8; 4], chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = form.to_vec();
        for (id, data) in chunks {
            body.extend_from_slice(*id);
            body.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
            body.extend_from_slice(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        file.extend_from_slice(&body);
        file
    }

    #[test]
    fn a_windows_sound_file_is_a_wave_with_its_format_before_its_data() {
        let problem = |bytes: Vec<u8>| windows_sound_file_problem("C:\\a.wav", &move |_: &str| Some(bytes.clone()));
        let refused = Some("Файл не в формате WAV: C:\\a.wav. Windows играет только файлы WAV.".to_owned());
        let format = [0; 16];
        assert_eq!(problem(riff(*b"WAVE", &[(b"fmt ", &format), (b"data", &[1, 2])])), None);
        // Chunks before the format are passed over, an odd one with its pad byte; what comes after `fmt ` is not read.
        assert_eq!(problem(riff(*b"WAVE", &[(b"JUNK", &[0; 3]), (b"bext", &[0; 8]), (b"fmt ", &[0; 18])])), None);
        let mut cut = riff(*b"WAVE", &[(b"fmt ", &format)]);
        cut.truncate(24);
        assert_eq!(problem(cut), None);
        for refused_file in [
            // An MP3, a text with the name of a WAV, an empty file, a RIFF of another form, a format chunk too short to be one,
            // data before any format, chunks that end before a format, a chunk head cut short, a size past the end.
            b"ID3\x04\0\0\0\0\0\0".to_vec(),
            b"not a sound at all".to_vec(),
            Vec::new(),
            riff(*b"AVI ", &[(b"fmt ", &format)]),
            riff(*b"WAVE", &[(b"fmt ", &[0; 14])]),
            riff(*b"WAVE", &[(b"data", &[1, 2]), (b"fmt ", &format)]),
            riff(*b"WAVE", &[(b"LIST", &[0; 4])]),
            [riff(*b"WAVE", &[]), b"fmt \x10\0".to_vec()].concat(),
            [riff(*b"WAVE", &[]), b"LIST\xff\xff\xff\xff".to_vec()].concat(),
        ] {
            assert_eq!(problem(refused_file.clone()), refused, "{refused_file:?}");
        }
    }

    #[test]
    fn the_head_of_a_sound_file_is_read_from_the_disk() {
        let folder = std::env::temp_dir().join(format!("ks-ui-sound-head-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let long = folder.join("long.wav");
        std::fs::write(&long, vec![7u8; usize::try_from(WINDOWS_SOUND_HEADER_BYTES).unwrap() + 10]).unwrap();
        assert_eq!(sound_file_head(long.to_str().unwrap()).unwrap().len(), usize::try_from(WINDOWS_SOUND_HEADER_BYTES).unwrap());
        // No file, and a folder, have no head.
        assert_eq!(sound_file_head(folder.join("gone.wav").to_str().unwrap()), None);
        assert_eq!(sound_file_head(folder.to_str().unwrap()), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_sound_file_is_named_by_its_file_and_its_problem_says_what_plays() {
        assert_eq!(sound_file_label(""), SOUND_DEFAULT_LABEL);
        assert_eq!(sound_file_label("   "), SOUND_DEFAULT_LABEL);
        assert_eq!(sound_file_label("/home/user/click.wav"), "click.wav");
        // A name with spaces at its ends is a name like any other.
        assert_eq!(sound_file_label("/home/user/click.wav "), "click.wav ");
        assert_eq!(sound_file_label("/"), "/");
        assert!(has_sound_file(" a ") && !has_sound_file(" \t"));
        assert_eq!(sound_file_problem("/a/b.m4a", true, "Подойдут WAV."), "Файл «b.m4a» не удалось сыграть, звучит системный звук. Подойдут WAV.");
        assert_eq!(sound_file_problem("/a/b.wav", false, "Подойдут WAV."), "Файл «b.wav» не найден, звучит системный звук.");
    }

    #[test]
    fn the_hotkeys_are_the_settings_under_their_prefix() {
        assert!(hotkey_settings().iter().filter(|spec| spec.kind == Text).all(|spec| is_hotkey_setting(&spec.path)));
        assert!(is_hotkey_setting("hotkeys.convert_last") && !is_hotkey_setting("detection.layout_switch_key") && !is_hotkey_setting("hotkeys"));
        // Each has its title, the one the window shows; a path that is no hotkey has none.
        for spec in hotkey_settings().iter().filter(|spec| spec.kind == Text) {
            assert_eq!(hotkey_title(&spec.path), spec.title, "{}", spec.path);
        }
        assert_eq!((hotkey_title("convert_last"), hotkey_title("hotkeys.nothing")), ("", ""));
        // A new combination is compared with every one of them.
        let shown: Vec<String> = hotkey_settings().into_iter().filter(|spec| spec.kind == Text).map(|spec| spec.path).collect();
        assert_eq!(shown, HOTKEY_KEYS.map(|key| key.path().to_owned()));
    }

    /// The hotkeys of `values` in a store of their own, the defaults of this system under them.
    fn hotkeys(values: &[(&str, &str)]) -> (SettingsStore, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("ks-ui-hotkeys-{}-{}", std::process::id(), values.len()));
        std::fs::create_dir_all(&root).unwrap();
        let settings = SettingsStore::new(Some(root.join("config.json")));
        for (path, value) in values {
            settings.set(path, json!(value), false).unwrap();
        }
        (settings, root)
    }

    #[test]
    fn a_combination_another_command_has_is_refused_but_the_word_and_the_selection_may_share_one() {
        let (settings, root) = hotkeys(&[
            ("hotkeys.toggle", "Ctrl+Alt+P"),
            ("hotkeys.convert_last", "Pause"),
            ("hotkeys.undo", "Ctrl+Alt+Z"),
            ("hotkeys.selection_layout", "Shift+Pause"),
            ("hotkeys.selection_case", "Alt+Pause"),
            ("hotkeys.selection_transliterate", "Alt+Scroll_Lock"),
        ]);
        let any_key = |_: &str| true;
        // The word and the selection on Pause, either way round, however it is written.
        assert_eq!(hotkey_refusal(&settings, "hotkeys.selection_layout", " pause ", any_key), None);
        assert_eq!(hotkey_refusal(&settings, "hotkeys.selection_layout", "Break", any_key), None);
        settings.set("hotkeys.selection_layout", json!("Pause"), false).unwrap();
        assert_eq!(hotkey_refusal(&settings, "hotkeys.convert_last", "Pause", any_key), None);
        // Any other command on a combination taken is refused, naming the command that has it.
        assert_eq!(
            hotkey_refusal(&settings, "hotkeys.undo", "Pause", any_key).as_deref(),
            Some(
                "«Pause» уже назначено команде «Преобразовать последнее слово»: одно сочетание выполняет одну команду. Одно на \
                 двоих можно задать только командам «Преобразовать последнее слово» и «Сменить раскладку выделенного текста». \
                 Выберите другое сочетание или сначала смените его там"
            )
        );
        let refused = hotkey_refusal(&settings, "hotkeys.selection_case", "ctrl+alt+p", any_key).unwrap();
        assert!(refused.starts_with("«ctrl+alt+p» уже назначено команде «Включить или приостановить»"), "{refused}");
        let refused = hotkey_refusal(&settings, "hotkeys.convert_last", "Alt+Pause", any_key).unwrap();
        assert!(refused.starts_with("«Alt+Pause» уже назначено команде «Сменить регистр выделенного текста»"), "{refused}");
        // Break fires where Pause does: taken as well.
        let refused = hotkey_refusal(&settings, "hotkeys.undo", "Break", any_key).unwrap();
        assert!(refused.starts_with("«Break» уже назначено команде «Преобразовать последнее слово»"), "{refused}");
        // Other modifiers, another key: free.
        assert_eq!(hotkey_refusal(&settings, "hotkeys.undo", "Ctrl+Pause", any_key), None);
        assert_eq!(hotkey_refusal(&settings, "hotkeys.undo", "Ctrl+Alt+Y", any_key), None);
        // A value the setting holds already is let be, though another command has it too (stored before this check).
        settings.set("hotkeys.undo", json!("Ctrl+Alt+P"), false).unwrap();
        assert_eq!(hotkey_refusal(&settings, "hotkeys.undo", "Ctrl+Alt+P ", any_key), None);
        // A hotkey that can never fire is refused for that first, and a setting with no text is no hotkey to share.
        assert_eq!(hotkey_refusal(&settings, "hotkeys.undo", "Ctrl", any_key), Some(HotkeyProblem::NoKey.message()));
        settings.set("hotkeys.toggle", json!(null), false).unwrap();
        assert_eq!(hotkey_refusal(&settings, "hotkeys.selection_case", "Ctrl+Alt+Q", any_key), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_modifier_alone_for_the_conversion_hotkey_is_told_where_a_single_key_is_chosen() {
        let alone = hotkey_problem_text("hotkeys.convert_last", &HotkeyProblem::NoKey);
        assert_eq!(
            alone,
            "Сочетанию нужна обычная клавиша: одни Ctrl, Alt, Shift и Super не срабатывают. Например, Ctrl+Alt+K. Одиночный левый или \
             правый Ctrl либо Shift для этой команды выбирается в настройке «Преобразовать последнее слово одной клавишей»"
        );
        // Another hotkey, another problem: the message alone.
        assert_eq!(hotkey_problem_text("hotkeys.toggle", &HotkeyProblem::NoKey), HotkeyProblem::NoKey.message());
        assert_eq!(hotkey_problem_text("hotkeys.convert_last", &HotkeyProblem::SeveralKeys), HotkeyProblem::SeveralKeys.message());
    }

    #[test]
    fn the_settings_window_names_its_version() {
        assert_eq!(settings_window_title("0.71.2"), "KeySwitch 0.71.2");
        assert_eq!(text_scaled_dpi(96, 1.0), 96);
        assert_eq!(text_scaled_dpi(144, 1.5), 216);
        assert_eq!(text_scaled_dpi(120, 1.25), 150);
        assert_eq!(text_scaled_dpi(96, 3.0), 216);
        assert_eq!(text_scaled_dpi(96, 0.5), 96);
        assert_eq!(text_scaled_dpi(96, f64::NAN), 96);
    }

    #[test]
    fn the_size_of_the_windows_is_a_factor_beside_the_text_size_of_windows() {
        let setting = windows_scale_setting();
        assert_eq!((setting.path.as_str(), setting.title.as_str(), setting.kind), ("appearance.window_scale", "Размер окон", Choice));
        assert_eq!(description_parts(&setting.description).0, "Во сколько раз крупнее показывать окна KeySwitch.");
        // Every size of the list: what is stored, what the list shows, how many times larger the windows are.
        let sizes: Vec<(&str, &str, f64)> = setting.choices.iter().map(|(stored, label)| (stored.as_str(), label.as_str(), window_scale_factor(stored))).collect();
        assert_eq!(
            sizes,
            [("100", "100 %", 1.0), ("110", "110 %", 1.1), ("125", "125 %", 1.25), ("150", "150 %", 1.5), ("175", "175 %", 1.75), ("200", "200 %", 2.0)]
        );
        // The shipped setting is the size of the windows as it was; so is anything the list does not have.
        assert_eq!(default_settings(Some("windows"))["appearance"]["window_scale"], json!("100"));
        for unknown in ["", " ", "0", "99", "120", "150%", "1.5", "300", "-150", "x"] {
            assert_eq!(window_scale_factor(unknown).to_bits(), 1.0_f64.to_bits(), "{unknown:?}");
        }
        // It grows the DPI together with the scale of the screen and the text size of Windows, up to the largest text size.
        let shown = |dpi: i32, text_size: f64, stored: &str| text_scaled_dpi(dpi, text_size * window_scale_factor(stored));
        assert_eq!((shown(96, 1.0, "100"), shown(96, 1.5, "100"), shown(96, 1.0, "150")), (96, 144, 144));
        assert_eq!((shown(120, 1.0, "110"), shown(96, 1.25, "125"), shown(96, 1.5, "150")), (132, 150, 216));
        assert_eq!((shown(96, 1.0, "200"), shown(96, 1.5, "200"), shown(96, 2.25, "200")), (192, 216, 216));
    }

    #[test]
    fn the_size_chosen_grows_the_windows_as_far_as_the_screen_is_wide() {
        // A 1920 pixels wide screen holds the least width of the settings window, 900 pixels, at 204 DPI: twice the size at
        // 100 %, 1.4 times at 150 %. A 2560 pixels wide one holds every size at 125 %.
        let (full_hd, quad_hd) = (1920 * 96 / 900, 2560 * 96 / 900);
        assert_eq!((full_hd, quad_hd), (204, 273));
        assert_eq!((window_scaled_dpi(96, 1.0, 2.0, full_hd), window_scaled_dpi(120, 1.0, 1.5, full_hd)), (192, 180));
        assert_eq!((window_scaled_dpi(120, 1.0, 2.0, full_hd), window_scaled_dpi(144, 1.0, 2.0, full_hd)), (204, 204));
        assert_eq!(window_scaled_dpi(120, 1.0, 2.0, quad_hd), 240);
        // The size of the windows left as it is: the DPI of the monitor and of the text size of Windows, on any screen.
        for (dpi, text_scale) in [(96, 1.0), (144, 1.0), (144, 1.5), (144, 2.25), (288, 1.0)] {
            assert_eq!(window_scaled_dpi(dpi, text_scale, 1.0, full_hd), text_scaled_dpi(dpi, text_scale), "{dpi} {text_scale}");
        }
        // Where the text size alone is past the screen, the size chosen adds nothing and takes nothing away.
        assert_eq!(window_scaled_dpi(144, 2.0, 1.5, full_hd), 288);
    }

    #[test]
    fn python_truth_and_python_text_of_every_kind_of_value() {
        for (value, truth, text) in [
            (json!(null), false, "None"),
            (json!(0), false, "0"),
            (json!(2.5), true, "2.5"),
            (json!(""), false, ""),
            (json!(["a"]), true, r#"["a"]"#),
            (json!({}), false, "{}"),
            (json!(true), true, "True"),
            (json!(false), false, "False"),
        ] {
            assert_eq!(truthy(&value), truth, "{value}");
            assert_eq!(py_str(&value), text, "{value}");
        }
    }

    #[test]
    fn controls_lists_rows_and_colours() {
        let plain = SettingSpec { path: "a".to_owned(), title: "t".to_owned(), description: "d".to_owned(), kind: Int, choices: Vec::new(), minimum: 1.0, maximum: 9.0, step: 1.0 };
        assert_eq!(control_text(&plain, Some(&json!(3))), "3");
        assert_eq!(parse_number(&plain, "nan").map(|(_, text)| text), Some("9".to_owned()));
        assert!(string_list(Some(&json!("a"))).is_empty() && string_list(None).is_empty());
        assert_eq!(with_word(vec!["a".to_owned()], " "), None);
        assert_eq!(catalog_label("Name", "id"), "Name — id");
        let row = history_row(&HistoryEntry::with_timestamp("now".to_owned(), "a", "b", "app", 0.5));
        assert_eq!(row[4], "0.50");
        assert_eq!(rule_row(&LearnedRule::new("ghbdtn", 0, 1))[0], "ghbdtn");
        assert!(locations_text("s", "h", "r", "l").contains("Журнал: l"));
        assert!(!palette(false).dark && palette(true).dark);
    }

    #[test]
    fn a_build_without_updates_does_nothing_when_asked() {
        let updates = NoUpdates { version: "1".to_owned() };
        updates.subscribe(std::sync::Arc::new(|_| {}));
        assert!(!updates.check(true, true) && !updates.install_available());
        updates.installation_failed(&"x");
        assert_eq!(updates.snapshot().current_version, "1");
    }

    fn find<'a>(specs: &'a [SettingSpec], path: &str) -> &'a SettingSpec {
        specs.iter().find(|spec| spec.path == path).unwrap()
    }

    #[test]
    fn every_setting_the_window_offers_exists_in_the_defaults() {
        let defaults = Value::Object(default_settings(Some("windows")));
        let lookup = |path: &str| path.split('.').try_fold(&defaults, |value, part| value.get(part)).is_some();
        let groups = [
            autocorrection_settings(),
            manual_switch_settings(),
            trigger_settings(),
            hotkey_settings(),
            system_settings(),
            update_settings(),
            rule_settings(),
            snippet_settings(true, true, true),
            diagnostic_settings(),
            application_settings(),
            vec![windows_backdrop_setting(), windows_accent_setting("keyswitch"), windows_scale_setting()],
        ];
        let mut count = 0;
        for group in &groups {
            for spec in group {
                assert!(lookup(&spec.path), "{} has no default", spec.path);
                count += 1;
            }
        }
        assert_eq!(count, 20 + 1 + 6 + 13 + 13 + 2 + 1 + 3 + 1 + 1 + 3);
    }

    #[test]
    fn the_pointer_setting_says_that_wayland_has_no_such_thing() {
        assert_eq!(pointer_aside_description(false), POINTER_ASIDE_DESCRIPTION);
        assert!(pointer_aside_description(true).starts_with("Недоступно в сеансе Wayland"));
    }

    #[test]
    fn a_row_shows_the_first_sentence_of_its_description_and_keeps_the_rest_for_its_tooltip() {
        assert_eq!(description_parts("Одна фраза."), ("Одна фраза.".to_owned(), None));
        assert_eq!(description_parts("Первая. Вторая."), ("Первая.".to_owned(), Some("Первая. Вторая.".to_owned())));
        assert_eq!(description_parts("Т. е. одна, ICAO Doc 9303. a"), ("Т. е. одна, ICAO Doc 9303. a".to_owned(), None));
        // Every row of every page says a whole sentence, of three lines of the window at the most: a longer one was cut short.
        let rows = [
            autocorrection_settings(),
            manual_switch_settings(),
            trigger_settings(),
            hotkey_settings(),
            windows_hotkey_settings(),
            snippet_settings(true, true, true),
            system_settings(),
            vec![windows_backdrop_setting(), windows_accent_setting("keyswitch"), windows_scale_setting()],
        ];
        let wrong: Vec<String> = rows
            .iter()
            .flatten()
            .map(|spec| (spec, description_parts(&spec.description).0))
            .filter(|(_, shown)| !shown.ends_with('.') || shown.chars().count() > 170)
            .map(|(spec, shown)| format!("{}: {} characters: {shown}", spec.path, shown.chars().count()))
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn snippet_helpers_format_counts_and_multiline_previews() {
        assert_eq!(snippet_count_text(0), "Сокращений пока нет");
        assert_eq!(snippet_count_text(2), "Сокращений: 2");
        assert_eq!(snippet_preview("Строка 1\nСтрока 2"), "Строка 1 ↵ Строка 2");
        let long = "а".repeat(80);
        let truncated = snippet_preview(&long);
        assert!(truncated.ends_with('…') && truncated.chars().count() == 60);
        assert_eq!(snippet_preview("а\r\nб\rв"), "а ↵ б ↵ в");
        assert_eq!(snippet_preview(&"а".repeat(SNIPPET_PREVIEW_MAX_CHARACTERS)), "а".repeat(SNIPPET_PREVIEW_MAX_CHARACTERS));
        let row = snippet_row(&Snippet::new(";sig", "С уважением,\nКоманда"));
        assert_eq!(row, [";sig".to_owned(), "С уважением, ↵ Команда".to_owned()]);
        // Enter and Tab end an abbreviation only where the hook keeps them back.
        assert!(snippet_settings(true, true, true)[0].description.contains("Enter или Tab"));
        // Where the text at the caret cannot be shown, its switch is not offered.
        assert_eq!((snippet_settings(false, false, false).len(), snippet_settings(false, false, true).len()), (2, 3));
        assert!(snippet_settings(false, true, true)[0].description.contains("знака или Enter"));
        // Where nothing can be pasted, neither the setting nor the hint promises lines or the clipboard.
        assert!(snippet_settings(true, true, true)[0].description.contains("из нескольких строк"));
        assert!(!snippet_settings(true, false, true)[0].description.contains("из нескольких строк"));
        assert!(snippet_template_hint(true).contains("{date:YYYY-MM-DD}") && snippet_template_hint(true).contains("{{ и }}"));
        assert!(snippet_template_hint(true).ends_with("прежнее содержимое назад."));
        assert!(snippet_template_hint(false).contains("Wayland"));
    }

    #[test]
    fn the_snippet_editor_says_what_it_changes_and_starts_a_new_one() {
        let list = [Snippet::new(";sig", "Подпись"), Snippet::new(";addr", "Адрес")];
        let mut editor = SnippetEditor::default();
        assert_eq!((editor.editing(), editor.status()), (None, "Новое сокращение: «Сохранить» добавит его в список".to_owned()));
        editor.edit(";sig");
        assert_eq!(editor.editing(), Some(";sig"));
        assert_eq!(editor.status(), "Изменяется «;sig»: «Сохранить» заменит его, «Новое» начнёт другое сокращение");
        // «Новое»: what is saved next is added, and renames nothing.
        editor.start_new();
        assert_eq!(editor.editing(), None);
        // Named where the list is a text.
        assert_eq!(editor.open(&list, " ;addr ").map(|snippet| snippet.replacement.as_str()), Ok("Адрес"));
        assert_eq!(editor.editing(), Some(";addr"));
        assert_eq!(editor.open(&list, ";none"), Err("Сокращения «;none» нет в списке".to_owned()));
        assert_eq!(editor.open(&list, " "), Err("Укажите сокращение из списка".to_owned()));
        assert_eq!(editor.editing(), Some(";addr"), "a name not found leaves the editor as it was");
        // Still on the list, it stays edited; gone from it, the editor holds a new one.
        editor.list_changed(&list);
        assert_eq!(editor.editing(), Some(";addr"));
        editor.list_changed(&list[..1]);
        assert_eq!(editor.editing(), None);
    }

    #[test]
    fn window_backdrop_requires_windows_11_22h2_or_newer() {
        let on = |major, build| BackdropSystem { major, build, transparency: Some(1), high_contrast: false };
        assert_eq!(window_backdrop("mica", on(6, 9_600)), WindowBackdrop::Solid);
        assert_eq!(window_backdrop("mica", on(10, 19_045)), WindowBackdrop::Solid);
        assert_eq!(window_backdrop("acrylic", on(10, 22_000)), WindowBackdrop::Solid);
        assert_eq!(window_backdrop("acrylic", on(10, WINDOWS_BACKDROP_MIN_BUILD - 1)), WindowBackdrop::Solid);
        assert_eq!(window_backdrop("mica", on(10, WINDOWS_BACKDROP_MIN_BUILD)), WindowBackdrop::Mica);
        assert_eq!(window_backdrop("acrylic", on(10, 26_100)), WindowBackdrop::Acrylic);
        assert_eq!(window_backdrop("solid", on(10, 26_100)), WindowBackdrop::Solid);
        assert_eq!(window_backdrop("unknown", on(10, 26_100)), WindowBackdrop::Solid);
        assert_eq!(window_backdrop("mica", on(11, 100)), WindowBackdrop::Mica);
        assert!(!backdrop_supported(10, 22_000));
        assert!(backdrop_supported(10, 26_200));
        let backdrop = windows_backdrop_setting();
        assert_eq!(backdrop.path, "appearance.backdrop");
        assert_eq!(control_text(&backdrop, Some(&json!("solid"))), "Сплошной");
        assert_eq!(control_text(&backdrop, Some(&json!("mica"))), "Mica");
        assert_eq!(control_text(&backdrop, Some(&json!("acrylic"))), "Стекло (Acrylic)");
        assert_eq!(default_settings(Some("windows"))["appearance"]["backdrop"], json!("solid"));
    }

    #[test]
    fn the_size_row_follows_the_scheme_and_the_background_where_windows_draws_a_material() {
        let paths = |specs: Vec<SettingSpec>| specs.into_iter().map(|spec| spec.path).collect::<Vec<_>>();
        // The other systems have neither row.
        let shared = paths(system_settings());
        let theme = shared.iter().position(|path| path == "appearance.theme").unwrap();
        let with = |rows: &[&str]| [&shared[..=theme], &rows.iter().map(|row| (*row).to_owned()).collect::<Vec<_>>(), &shared[theme + 1..]].concat();
        for build in [19_045, WINDOWS_BACKDROP_MIN_BUILD - 1] {
            assert_eq!(paths(windows_system_settings(10, build, "keyswitch")), with(&["appearance.accent", "appearance.window_scale"]), "{build}");
        }
        assert_eq!(paths(windows_system_settings(10, WINDOWS_BACKDROP_MIN_BUILD, "keyswitch")), with(&["appearance.backdrop", "appearance.accent", "appearance.window_scale"]));
    }

    #[test]
    fn window_backdrop_is_solid_without_transparency_and_in_a_contrast_theme() {
        let system = BackdropSystem { major: 10, build: 26_200, transparency: Some(1), high_contrast: false };
        assert_eq!(window_backdrop("acrylic", system), WindowBackdrop::Acrylic);
        // No value kept is Windows' own default, the effects on.
        assert_eq!(window_backdrop("mica", BackdropSystem { transparency: None, ..system }), WindowBackdrop::Mica);
        assert_eq!(window_backdrop("mica", BackdropSystem { transparency: Some(0), ..system }), WindowBackdrop::Solid);
        assert_eq!(window_backdrop("acrylic", BackdropSystem { high_contrast: true, ..system }), WindowBackdrop::Solid);
    }

    #[test]
    fn dwm_is_asked_only_for_a_change_and_never_for_a_window_that_never_had_a_material() {
        use DwmBackdrop::{Acrylic, Default, Mica, Untouched};
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Solid, Untouched), None);
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Solid, Default), None);
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Solid, Mica), Some(Default));
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Solid, Acrylic), Some(Default));
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Mica, Untouched), Some(Mica));
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Mica, Mica), None);
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Mica, Acrylic), Some(Mica));
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Acrylic, Default), Some(Acrylic));
        assert_eq!(dwm_backdrop_request(WindowBackdrop::Acrylic, Acrylic), None);
    }

    #[test]
    fn a_new_look_rebuilds_the_controls_only_when_the_scheme_or_the_background_changes() {
        use WindowBackdrop::{Acrylic, Mica, Solid};
        assert!(look_rebuilds(None, (false, Solid), true));
        assert!(!look_rebuilds(Some((false, Solid)), (false, Solid), true));
        assert!(look_rebuilds(Some((false, Solid)), (false, Solid), false));
        assert!(look_rebuilds(Some((false, Mica)), (true, Mica), true));
        assert!(look_rebuilds(Some((false, Solid)), (false, Mica), true));
        assert!(look_rebuilds(Some((true, Acrylic)), (true, Solid), true));
        assert!(look_rebuilds(Some((true, Mica)), (true, Acrylic), true));
        assert!(!look_rebuilds(Some((true, Acrylic)), (true, Acrylic), true));
    }

    #[test]
    fn both_messages_say_whether_the_window_is_shown_or_hidden() {
        use ShowMessage::{PositionChanged, ShowWindow};
        assert!(ShowWindow(true).shown() && PositionChanged(true).shown());
        assert!(!ShowWindow(false).shown() && !PositionChanged(false).shown());
    }

    #[test]
    fn the_scheme_the_background_and_the_size_are_the_settings_of_the_look() {
        assert!(changes_look(APPEARANCE_THEME.path()) && changes_look(APPEARANCE_BACKDROP.path()) && changes_look(APPEARANCE_WINDOW_SCALE.path()));
        assert!(!changes_look(DETECTION_BOTH_SHIFTS_TOGGLE.path()));
    }

    #[test]
    fn the_colour_key_sits_next_to_the_plain_colour_of_its_material() {
        use WindowBackdrop::{Acrylic, Mica, Solid};
        assert_eq!(backdrop_key(false, Mica), Rgb(0xf3, 0xf3, 0xf4));
        assert_eq!(backdrop_key(true, Mica), Rgb(0x20, 0x20, 0x21));
        assert_eq!(backdrop_key(false, Acrylic), Rgb(0xd3, 0xd3, 0xd4));
        assert_eq!(backdrop_key(true, Acrylic), Rgb(0x54, 0x54, 0x55));
        assert_eq!(backdrop_key(true, Solid), backdrop_key(true, Mica));
        assert_eq!(backdrop_key(false, Solid), backdrop_key(false, Mica));
        for dark in [false, true] {
            let colours = palette(dark);
            for backdrop in [Mica, Acrylic] {
                let key = backdrop_key(dark, backdrop);
                for colour in [colours.content, colours.field, colours.line, colours.foreground, colours.muted, colours.accent] {
                    assert_ne!(key, colour);
                }
            }
        }
    }

    #[test]
    fn the_fills_over_a_material_are_told_apart_and_leave_the_text_readable() {
        use WindowBackdrop::{Acrylic, Mica, Solid};
        for dark in [false, true] {
            assert_eq!(glass(dark, Solid), glass(dark, Mica));
            for backdrop in [Mica, Acrylic] {
                let (fills, material) = (glass(dark, backdrop), backdrop_key(dark, backdrop));
                let seen = |colour: Rgb| colour.mixed(material, fills.opacity.to::<i32>(), 255);
                let shown = [fills.card, fills.button, fills.button_hover, fills.button_pressed, fills.field].map(seen);
                for ground in shown.into_iter().chain([material]) {
                    assert!(palette(dark).foreground.contrast(ground) >= 4.5, "{backdrop:?} {dark} {ground:?}");
                    assert!(fills.muted.contrast(ground) >= 4.5, "{backdrop:?} {dark} muted {ground:?}");
                }
                for accent in [ACCENT, GOLD, RED, BLACK, WHITE] {
                    assert!(colours(dark, backdrop, accent).1.accent_text.contrast(shown[0]) >= 4.5, "{backdrop:?} {dark} {accent:?} {:?}", shown[0]);
                }
                assert!(shown[0] != material && shown[1] != shown[0] && shown[2] != shown[1] && shown[3] != shown[1] && seen(fills.field_line) != shown[0]);
                for colour in [fills.card, fills.card_line, fills.button, fills.button_hover, fills.button_pressed, fills.button_line, fills.field, fills.field_line] {
                    assert_ne!(colour, material, "a fill in the colour key would not be seen");
                }
            }
        }
    }

    // Accent colours of Windows, and the two no page can be told from.
    const GOLD: Rgb = Rgb(0xff, 0xb9, 0x00);
    const RED: Rgb = Rgb(0xe8, 0x11, 0x23);
    const BLACK: Rgb = Rgb(0, 0, 0);
    const WHITE: Rgb = Rgb(0xff, 0xff, 0xff);

    #[test]
    fn a_colour_is_kept_as_its_digits_and_read_from_them() {
        assert_eq!((GOLD.hex(), Rgb::from_hex("#ffb900"), Rgb::from_hex("#FFB900")), ("#ffb900".to_owned(), Some(GOLD), Some(GOLD)));
        for wrong in ["", "ffb900", "#ffb90", "#ffb9000", "#ffb9g0", "#+fb900", "#ффф", "keyswitch"] {
            assert_eq!(Rgb::from_hex(wrong), None, "{wrong}");
        }
        assert_eq!((Rgb::from_colorref(GOLD.colorref()), Rgb::from_colorref(0xffd4_7800)), (GOLD, Rgb(0x00, 0x78, 0xd4)));
        assert!((BLACK.contrast(WHITE) - 21.0).abs() < 1e-9 && (GOLD.contrast(GOLD) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_accent_colour_is_the_program_s_the_system_s_or_the_user_s() {
        assert_eq!(accent_colour("keyswitch", Some(RED)), ACCENT);
        assert_eq!((accent_colour("windows", Some(RED)), accent_colour("windows", None)), (RED, ACCENT));
        assert_eq!((accent_colour("#ffb900", Some(RED)), accent_colour("", Some(RED)), accent_colour("#12", None)), (GOLD, ACCENT, ACCENT));
        assert_eq!(default_settings(Some("windows"))["appearance"]["accent"], json!("keyswitch"));
        // The user's own colour is a choice of the list only while it is chosen.
        assert_eq!(windows_accent_setting("windows").labels(), ["Синий KeySwitch", "Как в Windows"]);
        assert_eq!(windows_accent_setting("#ffb900").labels(), ["Синий KeySwitch", "Как в Windows", "Свой (#FFB900)"]);
        assert_eq!(control_text(&windows_accent_setting("#ffb900"), Some(&json!("#ffb900"))), "Свой (#FFB900)");
    }

    #[test]
    fn the_colours_follow_the_accent_and_stay_readable() {
        use WindowBackdrop::{Acrylic, Mica, Solid};
        for (dark, backdrop) in [false, true].into_iter().flat_map(|dark| [Solid, Mica, Acrylic].map(|backdrop| (dark, backdrop))) {
            let (own, fills) = (palette(dark), glass(dark, backdrop));
            assert_eq!(colours(dark, backdrop, ACCENT), (own, fills));
            assert_eq!([own.accent, own.on_accent, own.open, own.on_open], [ACCENT, WHITE, ACCENT, WHITE]);
            // What the names of the pages and the controls of a page stand on.
            let material = backdrop_key(dark, backdrop);
            let (sidebar, page) = if backdrop == Solid { (own.sidebar, own.content) } else { (material, fills.card.mixed(material, fills.opacity.to::<i32>(), 255)) };
            for accent in [GOLD, RED, BLACK, WHITE, sidebar, page] {
                let (shown, over) = colours(dark, backdrop, accent);
                assert!(shown.open.contrast(sidebar) >= ACCENT_CONTRAST_MIN && shown.accent.contrast(page) >= ACCENT_CONTRAST_MIN, "{dark} {backdrop:?} {accent:?}");
                assert!(shown.accent_text.contrast(page) >= ACCENT.contrast(own.content) && over.accent_text.contrast(page) >= fills.accent_text.contrast(page), "{dark} {backdrop:?} {accent:?}");
                assert!(shown.on_accent.contrast(shown.accent) >= ON_ACCENT_CONTRAST_MIN && shown.on_open.contrast(shown.open) >= ON_ACCENT_CONTRAST_MIN, "{dark} {backdrop:?} {accent:?}");
                assert_ne!(shown.navigation_hover, own.sidebar);
                assert_eq!((shown.content, shown.foreground, over.card), (own.content, own.foreground, fills.card));
            }
            // A colour told from both stays as it was chosen; what stands on a light one is dark.
            let (red, _) = colours(dark, backdrop, RED);
            assert_eq!([red.accent, red.on_accent, red.open, red.on_open], [RED, WHITE, RED, WHITE]);
        }
        let (gold, _) = colours(true, Mica, GOLD);
        assert_eq!([gold.accent, gold.on_accent, gold.open, gold.on_open], [GOLD, palette(false).foreground, GOLD, palette(false).foreground]);
    }

    #[test]
    fn the_thumb_of_a_scroll_bar_stands_where_the_part_in_view_does() {
        let page = Span { whole: 3000, seen: 750, from: 0 };
        assert_eq!(page.thumb(800, 30), Some((0, 200)));
        assert_eq!(Span { from: 2250, ..page }.thumb(800, 30), Some((600, 200)));
        assert_eq!(Span { from: 9999, ..page }.thumb(800, 30), Some((600, 200)));
        // A long whole leaves the thumb long enough to be caught, and it still reaches both ends.
        let list = Span { whole: 100_000, seen: 10, from: 99_990 };
        assert_eq!(list.thumb(300, 30), Some((270, 30)));
        // All in view, nothing to show it in, or no room for a thumb: there is none, and a pull moves nothing.
        for none in [Span { whole: 10, seen: 10, from: 0 }, Span { whole: 10, seen: 0, from: 0 }, Span::default()] {
            assert_eq!(none.thumb(300, 30), None);
            assert_eq!(none.pulled(300, 30, 120), none.from);
        }
        assert_eq!(page.thumb(20, 30), None);
        // Pulled to an end or past it the whole ends there; halfway, halfway, and from the end back the same.
        assert_eq!([-5, 300, 600, 900].map(|by| page.pulled(800, 30, by)), [0, 1125, 2250, 2250]);
        assert_eq!([5, -300, -900].map(|by| Span { from: 2250, ..page }.pulled(800, 30, by)), [2250, 1125, 0]);
        // Held and moved by less than a row, a list of rows stays where it is, wherever it stands.
        for from in 0..=7 {
            let rows = Span { whole: 12, seen: 5, from };
            assert_eq!([-2, 0, 2].map(|by| rows.pulled(100, 30, by)), [from; 3]);
        }
    }

    #[test]
    fn a_round_corner_takes_the_share_of_each_pixel_the_circle_leaves_inside() {
        // The very corner of a corner rounded by four is outside, its far end inside, and it is the same across and down.
        assert_eq!(corner_cover(4, 0, 0), 0);
        assert_eq!(corner_cover(4, 3, 3), CORNER_POINTS);
        for (x, y) in (0..4).flat_map(|x| (0..4).map(move |y| (x, y))) {
            assert_eq!(corner_cover(4, x, y), corner_cover(4, y, x));
            assert!(x == 0 || corner_cover(4, x, y) >= corner_cover(4, x - 1, y));
        }
        assert!((1..CORNER_POINTS).contains(&corner_cover(4, 1, 0)));
        // Past the corner, and without one, all of the pixel is inside.
        assert_eq!(corner_cover(4, 9, 0), CORNER_POINTS);
        assert_eq!(corner_cover(0, 0, 0), CORNER_POINTS);
    }

    #[test]
    fn two_colours_are_mixed_by_their_parts() {
        let (white, black) = (Rgb(255, 255, 255), Rgb(0, 0, 0));
        assert_eq!(white.mixed(black, 0, 16), black);
        assert_eq!(white.mixed(black, 16, 16), white);
        assert_eq!(Rgb(200, 100, 0).mixed(Rgb(0, 100, 200), 1, 4), Rgb(50, 100, 150));
    }

    #[test]
    fn a_point_is_inside_a_rectangle_up_to_its_right_and_bottom_edges() {
        let cards = [(10, 20, 110, 220), (10, 300, 110, 400)];
        assert!(inside_any(&cards, (10, 20)));
        assert!(inside_any(&cards, (109, 399)));
        assert!(!inside_any(&cards, (110, 50)));
        assert!(!inside_any(&cards, (50, 220)));
        assert!(!inside_any(&cards, (9, 50)));
        assert!(!inside_any(&cards, (50, 250)));
        assert!(!inside_any(&[], (0, 0)));
    }

    #[test]
    fn the_macos_window_leaves_out_the_setting_it_cannot_follow() {
        let paths = |specs: Vec<SettingSpec>| specs.into_iter().map(|spec| spec.path).collect::<Vec<String>>();
        let mut shared = paths(autocorrection_settings());
        shared.retain(|path| path != DETECTION_INJECTED_INPUT.path());
        assert_eq!(paths(mac_autocorrection_settings()), shared);
        assert_eq!(shared.len() + 1, autocorrection_settings().len());
    }

    #[test]
    fn the_setting_of_yo_stands_under_the_typos_in_both_windows() {
        for settings in [autocorrection_settings(), mac_autocorrection_settings()] {
            let typos = settings.iter().position(|spec| spec.path == "detection.correct_typos_english").unwrap();
            let row = &settings[typos + 1];
            assert_eq!((row.path.as_str(), row.kind, row.title.as_str()), ("detection.restore_yo", Bool, "Расставлять ё"));
            assert_eq!(description_parts(&row.description).0, "Заменять е на ё там, где слово пишется только так: еще → ещё, самолет → самолёт.");
        }
    }

    #[test]
    fn choices_keep_their_order_and_labels() {
        let settings = autocorrection_settings();
        let catch_up = find(&settings, "detection.field_catch_up");
        assert_eq!(catch_up.choices.first().unwrap(), &("off".to_owned(), "Не ждать".to_owned()));
        assert_eq!(catch_up.choices.last().unwrap().0, "1000");
        assert_eq!(control_text(catch_up, Some(&json!("300"))), "0,3 с");
        assert_eq!(choice_value(catch_up, "0,5 с"), "500");
        assert_eq!(choice_value(catch_up, "unknown"), "unknown");
    }

    #[test]
    fn texts_built_from_numbers_read_as_the_python_writes_them() {
        let hotkeys = hotkey_settings();
        assert!(find(&hotkeys, "hotkeys.undo").description.ends_with("Доступно 10 секунд после исправления."));
        assert!(find(&update_settings(), "updates.check_automatically").description.ends_with("раз в 6 часов."));
        assert!(find(&autocorrection_settings(), "detection.early_switch_min_length").description.contains("(2–8)"));
        assert_eq!(hotkeys.len(), 13);
        let tap = find(&hotkeys, "detection.layout_switch_key");
        assert_eq!((tap.kind, control_text(tap, Some(&json!(""))), control_text(tap, Some(&json!("Shift_L")))), (Choice, "Выключено".to_owned(), "Левый Shift".to_owned()));
        assert_eq!((choice_value(tap, "Правый Ctrl"), choice_value(tap, "Любой Shift")), ("Control_R".to_owned(), "Shift".to_owned()));
        // The conversion key offers the same keys but either Shift, right after the conversion hotkey.
        let convert = find(&hotkeys, "detection.convert_last_key");
        let either: Vec<(String, String)> = tap.choices.iter().filter(|(key, _)| key != "Shift").cloned().collect();
        assert_eq!((convert.kind, &convert.choices, convert.title.as_str()), (Choice, &either, "Преобразовать последнее слово одной клавишей"));
        // The double tap and both Shifts come right after the layout switch key, as switches.
        let place = |path: &str| hotkeys.iter().position(|spec| spec.path == path).unwrap();
        assert_eq!((place("detection.double_tap_converts"), place("detection.both_shifts_toggle")), (1, 2));
        let double = find(&hotkeys, "detection.double_tap_converts");
        assert_eq!((double.kind, double.title.as_str()), (Bool, "Двойное нажатие переводит слово"));
        assert!(double.description.contains(&format!("«{LAYOUT_SWITCH_KEY_TITLE}»")) && double.description.contains("«Сменить раскладку выделенного текста»"), "{}", double.description);
        let both = find(&hotkeys, "detection.both_shifts_toggle");
        assert!(both.kind == Bool && both.description.contains("пункт «Автопереключение» в меню значка"), "{}", both.description);
        assert_eq!(both_shifts_toggle_subtitle(None), both_shifts_toggle_description());
        assert_eq!(
            both_shifts_toggle_subtitle(Some("переключают раскладку")),
            "Недоступно: в настройках клавиатуры системы оба Shift вместе переключают раскладку. KeySwitch оставляет это сочетание системе"
        );
        // The English and Russian keys come right after both Shifts, and offer the keys of the conversion key.
        assert_eq!((place("detection.english_key"), place("detection.russian_key")), (3, 4));
        for (path, title) in [("detection.english_key", "Включать английскую раскладку одной клавишей"), ("detection.russian_key", "Включать русскую раскладку одной клавишей")] {
            let language = find(&hotkeys, path);
            assert_eq!((language.kind, &language.choices, language.title.as_str()), (Choice, &either, title));
            assert_eq!(control_text(language, Some(&json!(""))), "Выключено");
        }
        assert_eq!(place("detection.convert_last_key"), place("hotkeys.convert_last") + 1);
        assert!(convert.description.starts_with("Нажатие и отпускание выбранной клавиши") && convert.description.ends_with("с удалённого компьютера."));
        // The texts name the conversion hotkey of this system: Pause has no key on a Mac.
        let named = |path: &str| find(&autocorrection_settings(), path).description.contains(&format!("{CONVERT_HOTKEY_NAME} "));
        assert!(named("detection.hold_after_caret_move") && CONVERT_HOTKEY_NAME == if cfg!(target_os = "macos") { "Control+Option+K" } else { "Pause" });
        assert!(find(&autocorrection_settings(), "detection.learning").description.contains(&format!("({CONVERT_HOTKEY_NAME})")));
        assert!(capture_hint_text().ends_with("через 3 секунды."));
    }

    /// Caps Lock is offered as the layout switch key on Windows alone, and as no other key there.
    #[test]
    fn the_windows_window_offers_caps_lock_as_the_layout_switch_key() {
        let (shared, windows) = (hotkey_settings(), windows_hotkey_settings());
        assert!(shared.iter().all(|spec| spec.choices.iter().all(|(key, _)| key != "Caps_Lock")));
        let tap = find(&windows, "detection.layout_switch_key");
        assert_eq!((control_text(tap, Some(&json!("Caps_Lock"))), choice_value(tap, "Caps Lock")), ("Caps Lock".to_owned(), "Caps_Lock".to_owned()));
        let before = find(&shared, "detection.layout_switch_key");
        assert_eq!(tap.choices.split_last().map(|(_, others)| others), Some(before.choices.as_slice()));
        assert!(tap.description.starts_with(&before.description) && tap.description.ends_with("Caps Lock работает как обычно."), "{}", tap.description);
        for (here, there) in windows.iter().zip(&shared).filter(|(spec, _)| spec.path != "detection.layout_switch_key") {
            assert_eq!((&here.path, &here.choices, &here.description), (&there.path, &there.choices, &there.description));
        }
        assert_eq!(windows.len(), shared.len());
    }

    #[test]
    fn numbers_are_clamped_rounded_to_even_and_shown_as_python_shows_them() {
        let settings = trigger_settings();
        let pause = find(&settings, "detection.pause_delay_seconds");
        assert_eq!(parse_number(pause, "1,25"), Some((json!(1.25), "1.25".to_owned())));
        assert_eq!(parse_number(pause, "0.1"), Some((json!(0.3), "0.3".to_owned())));
        assert_eq!(parse_number(pause, " 99 "), Some((json!(5.0), "5.0".to_owned())));
        assert_eq!(parse_number(pause, "abc"), None);
        let system = system_settings();
        let limit = find(&system, "history.limit");
        assert_eq!(parse_number(limit, "10.5"), Some((json!(10), "10".to_owned())));
        assert_eq!(parse_number(limit, "12.5"), Some((json!(12), "12".to_owned())));
        assert_eq!(parse_number(limit, "13.5"), Some((json!(14), "14".to_owned())));
        assert_eq!(stepped_text(limit, "200", 1), "210");
        assert_eq!(stepped_text(pause, "0.7", -1), "0.6");
        assert_eq!(stepped_text(pause, "0.3", -1), "0.3");
    }

    #[test]
    fn exclusion_lists_compare_by_case_folding() {
        let stored = string_list(Some(&json!(["Code", " ", "  ", "Teams"])));
        assert_eq!(stored, ["Code", "Teams"]);
        assert_eq!(sorted_casefold(vec!["b".into(), "A".into(), "C".into()]), ["A", "b", "C"]);
        assert_eq!(with_application(vec!["code".into()], "  CODE "), None);
        assert_eq!(with_application(vec!["code".into()], " Teams "), Some(vec!["code".into(), "teams".into()]));
        assert_eq!(with_application(Vec::new(), "  "), None);
        assert_eq!(with_word(vec!["Привет".into()], "привет"), None);
        assert_eq!(with_word(Vec::new(), " Слово "), Some(vec!["Слово".into()]));
        assert_eq!(without(vec!["Code".into(), "x".into()], "code"), ["x"]);
    }

    #[test]
    fn a_snapshot_is_let_on_to_the_windows_only_when_what_they_show_changes() {
        let shown = ShownStatus::default();
        let mut snapshot = EngineSnapshot::default();
        assert!(shown.changed(&snapshot));
        assert!(!shown.changed(&snapshot));
        // The word typed so far, the backend and the context's action are not shown: every key changes the word.
        snapshot.current_word = "ghb".into();
        snapshot.backend = "x11".into();
        snapshot.context_action = "keep".into();
        assert!(!shown.changed(&snapshot));
        // Each of what is shown is.
        let changes: [fn(&mut EngineSnapshot); 6] = [
            |one| one.running = !one.running,
            |one| one.enabled = !one.enabled,
            |one| one.current_group += 1,
            |one| one.correction_count += 1,
            |one| one.last_action.push('.'),
            |one| one.last_error.push('!'),
        ];
        for change in changes {
            change(&mut snapshot);
            assert!(shown.changed(&snapshot));
            assert!(!shown.changed(&snapshot));
        }
    }

    #[test]
    fn status_and_log_texts() {
        assert_eq!(status_line(true, true), "Автокоррекция включена");
        assert_eq!(status_line(false, true), "Автокоррекция на паузе");
        assert_eq!(status_line(true, false), "Движок остановлен");
        assert_eq!(learning_count_text(0), "Правил пока нет");
        assert_eq!(learning_count_text(3), "Правил: 3");
        let mut status = status_of_nothing();
        status.installed = true;
        status.size = 2048;
        assert!(log_state_text(&status, "x.log", "5 МБ × 2 файлов").contains("Состояние: записывается, 2.0 КБ\n"));
        status.size = 0;
        assert!(log_state_text(&status, "x.log", "r").contains("файл пуст"));
        status.size = -1;
        assert!(log_state_text(&status, "x.log", "r").contains("файл недоступен"));
        status.installed = false;
        assert!(log_state_text(&status, "x.log", "r").contains("обработчик не установлен"));
    }

    #[test]
    fn update_view_follows_the_phase() {
        let mut snapshot = NoUpdates { version: "0.70.0".into() }.snapshot();
        let view = update_view(&snapshot);
        assert_eq!(view.version, "Установлена версия 0.70.0");
        assert!(view.check_enabled && !view.install_enabled && !view.release_enabled);
        snapshot.phase = UpdatePhase::Downloading;
        snapshot.progress = 40;
        snapshot.available_version = "0.71.0".into();
        snapshot.release_url = "https://example.invalid".into();
        let view = update_view(&snapshot);
        assert_eq!((view.version.as_str(), view.progress.as_str()), ("Доступна версия 0.71.0", "Загрузка: 40%"));
        assert!(!view.check_enabled && !view.install_enabled && view.release_enabled);
        snapshot.phase = UpdatePhase::Available;
        assert!(update_view(&snapshot).install_enabled);
        snapshot.phase = UpdatePhase::Installing;
        let view = update_view(&snapshot);
        assert!(!view.check_enabled && !view.install_enabled);
        // One that did not go in may be tried again at once; a check that failed found nothing to install.
        snapshot.phase = UpdatePhase::Error;
        assert!(update_view(&snapshot).install_enabled);
        snapshot.available_version.clear();
        assert!(!update_view(&snapshot).install_enabled);
    }

    #[test]
    fn the_theme_follows_the_choice_and_asks_the_system_only_when_left_to_it() {
        assert!(dark_theme("dark", || panic!("not asked")));
        assert!(!dark_theme("light", || panic!("not asked")));
        assert!(dark_theme("system", || true));
        assert!(dark_theme("anything", || true));
        assert!(dark_from_apps_use_light_theme(Some(0)));
        assert!(!dark_from_apps_use_light_theme(Some(1)));
        assert!(!dark_from_apps_use_light_theme(None));
        assert_eq!(palette(true).content, Rgb(0x20, 0x23, 0x2a));
        assert_eq!(Rgb(0x4f, 0x7c, 0xff).colorref(), 0x00ff_7c4f);
    }

    #[test]
    fn the_prompt_sits_above_the_caret_inside_the_screen() {
        let screen = (0, 0, 1920, 1080);
        assert_eq!(prompt_position((500, 400), (390, 80), screen, 12, 8), (305, 308));
        assert_eq!(prompt_position((5, 10), (390, 80), screen, 12, 8), (8, 8));
        assert_eq!(prompt_position((1900, 1070), (390, 80), screen, 12, 8), (1522, 978));
    }

    #[test]
    fn diagnostics_keep_the_pythons_keys_and_order() {
        let input = DiagnosticsInput {
            version: "0.70.0".into(),
            available: true,
            session_type: "win32".into(),
            display: "desktop".into(),
            record_version: "hook".into(),
            xtest_version: "SendInput".into(),
            xkb_version: "layouts".into(),
            current_group: 1,
            current_layout: "RU".into(),
            intent_model: json!({"status": "ok"}),
            context_model: Map::from_iter([("available".to_owned(), json!(true))]),
            prefix_model: Map::from_iter([("available".to_owned(), json!(false))]),
            autostart: json!({"effective": true}),
            technical_logging: false,
            technical_log: "log".into(),
            log: status_of_nothing(),
            settings: "s".into(),
            data: "d".into(),
            error: String::new(),
            trouble: String::new(),
        };
        let text = diagnostics_text(&input, json!("assist"), json!(false), "wait", json!(true));
        let keys: Vec<&str> = text.lines().filter(|line| line.starts_with("  \"")).map(|line| line.split('"').nth(1).unwrap()).collect();
        assert_eq!(
            keys,
            ["keyswitch", "available", "session_type", "desktop", "keyboard_hook", "injection", "layouts", "current_group", "current_layout",
             "intent_model", "context_model", "prefix_model", "autostart", "technical_logging", "technical_log", "log", "settings", "data", "error", "not_correcting"]
        );
        assert!(text.contains("\"last_action\": \"wait\""));
    }
}
