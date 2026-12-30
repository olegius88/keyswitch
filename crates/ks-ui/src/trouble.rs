//! Why KeySwitch corrects nothing although it is switched on: what the tray and the settings window say then. The icon
//! alone looked the same whether the program worked or could not, and nobody could tell which it was.

/// What keeps the words typed now from being corrected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The engine did not start; its error says why.
    NotStarted(String),
    /// The letters come from another program, and `detection.injected_input` is off.
    TypedByProgram,
    /// The letters are typed in a layout of neither language of the pair, or in a window Windows names no layout of.
    OtherLayout,
    /// The window in front is of a program run as administrator, whose name this is: Windows shows its keys to no hook of
    /// a program without those rights.
    WindowOfAdministrator(String),
}

impl Trouble {
    /// A few words, for the menu and the tooltip of the icon.
    #[must_use]
    pub fn short(&self) -> String {
        match self {
            Trouble::NotStarted(_) => "движок не запустился".to_owned(),
            Trouble::TypedByProgram => "клавиши присылает другая программа".to_owned(),
            Trouble::OtherLayout => "раскладка окна не EN и не RU".to_owned(),
            Trouble::WindowOfAdministrator(application) => format!("окно {application} открыто от имени администратора"),
        }
    }

    /// What happened and what to do about it, for the first page of the settings window and the report.
    #[must_use]
    pub fn advice(&self) -> String {
        match self {
            Trouble::NotStarted(error) => error.clone(),
            Trouble::TypedByProgram => format!(
                "Последние буквы пришли не с клавиатуры, а от другой программы: удалённого доступа, экранной клавиатуры, \
                 переназначения клавиш. Чтобы KeySwitch исправлял и их, включите «{}» на странице «{}».",
                crate::windows_ui_model::INJECTED_INPUT_TITLE,
                crate::windows_ui_model::AUTOCORRECTION_PAGE_TITLE
            ),
            Trouble::OtherLayout => "Последние буквы набраны в раскладке, которая не английская и не русская, или Windows не называет \
                                     раскладку этого окна. KeySwitch исправляет слова только этих двух раскладок."
                .to_owned(),
            Trouble::WindowOfAdministrator(application) => format!(
                "Программа {application} запущена от имени администратора, и Windows не показывает KeySwitch клавиши, нажатые в \
                 её окне. Слова в нём не исправляются."
            ),
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn each_trouble_says_what_it_is_and_what_to_do() {
        let stopped = Trouble::NotStarted("В Windows нет русской раскладки".to_owned());
        assert_eq!((stopped.short().as_str(), stopped.advice().as_str()), ("движок не запустился", "В Windows нет русской раскладки"));
        assert!(Trouble::TypedByProgram.short().contains("другая программа"));
        assert!(Trouble::TypedByProgram.advice().contains("«Ввод от других программ» на странице «Автокоррекция»"));
        assert!(Trouble::OtherLayout.short().contains("не RU") && Trouble::OtherLayout.advice().contains("двух раскладок"));
        let elevated = Trouble::WindowOfAdministrator("Taskmgr".to_owned());
        assert!(elevated.short().contains("Taskmgr") && elevated.advice().contains("Taskmgr"));
    }
}
