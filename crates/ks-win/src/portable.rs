//! A portable copy: the program unpacked from the archive keeps its settings and data in its own folder.
//!
//! The portable archive carries `portable.txt` next to `KeySwitch.exe`; the installer does not. A copy that finds the file
//! beside it keeps its settings in `config` and its data (the rules, the history, the hints, the log) in `data` next to
//! itself, instead of `%APPDATA%\KeySwitch` and `%LOCALAPPDATA%\KeySwitch`. It says so to the rest of the program the way
//! the tests and the build do, by `KEYSWITCH_CONFIG_DIR` and `KEYSWITCH_DATA_DIR`, set at the very start of `main`, before
//! any thread runs and before anything reads a folder.
//!
//! - A folder that cannot be written (unpacked into Program Files, a read-only stick) keeps the folders of the profile, and
//!   the log says why. Such a copy is updated by hand (`updated_by_hand`): it offers the release page, whose archive is
//!   unpacked over the folder.
//! - The first start of a portable copy copies what the profile holds into its folders (an earlier version of the same
//!   archive kept everything there), except the downloaded updates; the profile keeps its own files. A start whose folders
//!   are empty is a first one, whoever made them.
//! - Folders already given by the environment stay as they are, except those of a portable copy. A child process inherits
//!   the environment of its parent: a browser a portable copy started to open a page passes them on to an installer
//!   downloaded in it, and the installer to the program it starts at its end. A copy without the marker gives them up and
//!   keeps the profile; a portable copy keeps its own folders.
//! - A copy without the marker that stands elsewhere than the installer put `KeySwitch` keeps the profile and is updated by hand:
//!   the installer would replace the installed copy and close this one, half a minute after each start.
//! - Any other portable copy updates itself as an installed one does. The installer is told the folder (`folder_to_update`),
//!   replaces the program there and makes nothing outside it; `config`, `data` and the marker are not among its files.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use ks_config::logsetup::{self, Level};

use crate::constants::{
    PORTABLE_CONFIG_FOLDER_NAME, PORTABLE_DATA_FOLDER_NAME, PORTABLE_MARKER_FILE_NAME, PORTABLE_WRITE_CHECK_FILE_NAME,
    UPDATES_FOLDER_NAME,
};

const LOGGER: &str = "keyswitch.portable";
/// The variables by which the rest of the program learns its folders (`ks_config::config::config_dir_from`,
/// `ks_config::history::data_dir_from`).
pub const CONFIG_FOLDER_VARIABLE: &str = "KEYSWITCH_CONFIG_DIR";
pub const DATA_FOLDER_VARIABLE: &str = "KEYSWITCH_DATA_DIR";

/// What the copy copied from the profile at its first start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    pub files: usize,
    /// Each file that could not be copied, with the error.
    pub failures: Vec<String>,
}

/// Where this copy keeps its settings and data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    /// In the profile: an installed copy, or folders the environment gives.
    Profile,
    /// As `Profile`, for a copy that stands in another folder than the installed one.
    NotInstalled,
    /// In the program's folder. `updatable`: the program itself can be replaced there too, not only its settings.
    Portable { folder: PathBuf, copied: Copied, updatable: bool },
    /// A portable copy whose folder cannot be written: in the profile.
    Unwritable { folder: PathBuf, error: String },
}

impl Placement {
    const fn is_portable(&self) -> bool {
        matches!(self, Placement::Portable { .. } | Placement::Unwritable { .. })
    }

    const fn updated_by_hand(&self) -> bool {
        matches!(self, Placement::NotInstalled | Placement::Unwritable { .. } | Placement::Portable { updatable: false, .. })
    }

    fn folder_to_update(&self) -> Option<&Path> {
        match self {
            Placement::Portable { folder, updatable: true, .. } => Some(folder),
            Placement::Portable { .. } | Placement::Profile | Placement::NotInstalled | Placement::Unwritable { .. } => None,
        }
    }
}

/// The settings and data folders of the profile, as an installed copy has them.
pub struct ProfileFolders {
    pub config: PathBuf,
    pub data: PathBuf,
}

static PLACEMENT: OnceLock<Placement> = OnceLock::new();

/// Learns the placement of the copy in `program_folder` (None: the program's file is unknown, the profile serves), makes
/// the folders and tells the rest of the program by `set` (None: the variable goes).
pub fn place(
    program_folder: Option<&Path>,
    environment: &dyn Fn(&str) -> Option<String>,
    profile: &ProfileFolders,
    set: &mut dyn FnMut(&str, Option<&Path>),
) -> Placement {
    let names = [CONFIG_FOLDER_VARIABLE, DATA_FOLDER_VARIABLE];
    let inherited = |name: &str| environment(name).is_some_and(|value| of_a_portable_copy(name, Path::new(&value)));
    let given = names.iter().any(|name| !inherited(name) && environment(name).is_some_and(|value| !value.is_empty()));
    if given {
        return Placement::Profile;
    }
    let Some(folder) = program_folder.filter(|folder| folder.join(PORTABLE_MARKER_FILE_NAME).is_file()) else {
        for name in names.into_iter().filter(|name| inherited(name)) {
            set(name, None);
        }
        return Placement::Profile;
    };
    let config = folder.join(PORTABLE_CONFIG_FOLDER_NAME);
    let data = folder.join(PORTABLE_DATA_FOLDER_NAME);
    if let Err(error) = make_writable_folders(&config, &data) {
        return Placement::Unwritable { folder: folder.to_path_buf(), error: error.to_string() };
    }
    let mut copied = Copied::default();
    // Empty and not merely missing: a first start that failed after making the folders left them so, and the settings of
    // the profile never came over.
    if !ks_config::installation::holds_earlier_files(&config, &data) {
        // The copy may stand in the folder of the profile it copies from: its own folders are left out, or it would copy
        // itself into itself, one level deeper each time.
        let skipped = [&profile.data.join(UPDATES_FOLDER_NAME), folder, &config, &data].map(real_path);
        copy_tree(&profile.config, &config, &skipped, &mut copied);
        copy_tree(&profile.data, &data, &skipped, &mut copied);
    }
    set(CONFIG_FOLDER_VARIABLE, Some(&config));
    set(DATA_FOLDER_VARIABLE, Some(&data));
    let updatable = write_a_file(folder).is_ok();
    Placement::Portable { folder: folder.to_path_buf(), copied, updatable }
}

/// Whether `value` of the variable `name` is the folder a portable copy keeps it in: `config` or `data` beside the marker.
fn of_a_portable_copy(name: &str, value: &Path) -> bool {
    let own = if name == CONFIG_FOLDER_VARIABLE { PORTABLE_CONFIG_FOLDER_NAME } else { PORTABLE_DATA_FOLDER_NAME };
    value.file_name().is_some_and(|folder| folder == own) && value.parent().is_some_and(|copy| copy.join(PORTABLE_MARKER_FILE_NAME).is_file())
}

fn make_writable_folders(config: &Path, data: &Path) -> io::Result<()> {
    std::fs::create_dir_all(config)?;
    std::fs::create_dir_all(data)?;
    write_a_file(config)
}

/// Whether a file can be written in `folder`. A folder made is not yet a file written: an access list may allow the one and
/// refuse the other.
fn write_a_file(folder: &Path) -> io::Result<()> {
    let check = folder.join(PORTABLE_WRITE_CHECK_FILE_NAME);
    std::fs::write(&check, b"")?;
    std::fs::remove_file(check)
}

/// The path by which one folder reached in two ways is the same; the path as it is where the system does not tell.
fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Copies every file under `from` that `to` does not have yet, leaving out the folders `skipped` (their `real_path`). A
/// missing `from` copies nothing.
fn copy_tree(from: &Path, to: &Path, skipped: &[PathBuf], copied: &mut Copied) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            if skipped.contains(&real_path(&source)) {
                continue;
            }
            match std::fs::create_dir_all(&target) {
                Ok(()) => copy_tree(&source, &target, skipped, copied),
                Err(error) => copied.failures.push(format!("{}: {error}", source.display())),
            }
        } else if !target.exists() {
            match std::fs::copy(&source, &target) {
                Ok(_) => copied.files += 1,
                Err(error) => copied.failures.push(format!("{}: {error}", source.display())),
            }
        }
    }
}

/// `place` for this process, once, with its environment and the profile folders it would use; what it found is kept for
/// [`placement`]. It runs first in `main`: `set` changes the process's environment. `installed_folder` is where the installer
/// put `KeySwitch` and updates it.
pub fn start(program_folder: Option<&Path>, installed_folder: Option<&Path>) {
    let profile = ProfileFolders { config: ks_config::config::config_dir(), data: ks_config::history::data_dir() };
    let mut found = place(program_folder, &|name| std::env::var(name).ok(), &profile, &mut set_environment);
    if found == Placement::Profile && program_folder.map(real_path) != installed_folder.map(real_path) {
        found = Placement::NotInstalled;
    }
    let _ = PLACEMENT.set(found);
}

#[expect(unsafe_code, reason = "the environment of the process is changed, which the standard library leaves to the caller")]
fn set_environment(name: &str, value: Option<&Path>) {
    // SAFETY: called from `start`, at the beginning of `main`, before the program starts a thread: no other thread reads
    // or writes the environment meanwhile.
    unsafe {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
}

/// What `start` found; None before it ran (a test that builds the parts of the program itself).
#[must_use]
pub fn placement() -> Option<&'static Placement> {
    PLACEMENT.get()
}

/// This copy carries the marker of the portable archive, whether its folder can be written or not.
#[must_use]
pub fn is_portable() -> bool {
    placement().is_some_and(Placement::is_portable)
}

/// The installer cannot update this copy: it is a portable one in a folder where the program cannot be replaced, or neither portable nor the
/// installed one. Told of no folder, the installer would replace the program in the profile, or put one there, and leave this one as it is, to
/// find the same update at its next start.
#[must_use]
pub fn updated_by_hand() -> bool {
    placement().is_some_and(Placement::updated_by_hand)
}

/// The folder the installer has to update a portable copy in; None for the installed one, which it finds itself.
#[must_use]
pub fn folder_to_update() -> Option<&'static Path> {
    placement().and_then(Placement::folder_to_update)
}

/// The line of the log about the placement, with its level; nothing for a copy in the profile.
#[must_use]
pub fn log_line(placement: &Placement) -> Option<(Level, String)> {
    match placement {
        Placement::Profile | Placement::NotInstalled => None,
        Placement::Portable { folder, copied, .. } => {
            let mut line = format!("Портативная копия: настройки и данные хранятся в {}", folder.display());
            let mut level = Level::Info;
            if copied.files > 0 {
                line.push_str(&format!("; из профиля пользователя скопировано файлов: {}", copied.files));
            }
            if !copied.failures.is_empty() {
                line.push_str(&format!("; не скопированы: {}", copied.failures.join(", ")));
                level = Level::Warning;
            }
            Some((level, line))
        }
        Placement::Unwritable { folder, error } => Some((
            Level::Warning,
            format!("Портативная копия: в папку {} нельзя записать ({error}), настройки и данные хранятся в профиле пользователя", folder.display()),
        )),
    }
}

/// Writes what `start` found into the log, once the log is open.
pub fn log_placement() {
    if let Some((level, line)) = placement().and_then(log_line) {
        logsetup::log(level, LOGGER, &line);
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("ks-portable-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("a scratch folder");
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn nothing(_: &str) -> Option<String> {
        None
    }

    fn run(program: Option<&Path>, environment: &dyn Fn(&str) -> Option<String>, profile: &ProfileFolders) -> (Placement, BTreeMap<String, Option<PathBuf>>) {
        let mut set = BTreeMap::new();
        let placement = place(program, environment, profile, &mut |name, value| {
            set.insert(name.to_owned(), value.map(Path::to_path_buf));
        });
        (placement, set)
    }

    fn profile_in(root: &Path) -> ProfileFolders {
        ProfileFolders { config: root.join("roaming"), data: root.join("local") }
    }

    #[test]
    fn an_installed_copy_keeps_the_profile() {
        let root = Folder::new("installed");
        let profile = profile_in(&root.0);
        assert_eq!(run(Some(&root.0), &nothing, &profile), (Placement::Profile, BTreeMap::new()));
        assert_eq!(run(None, &nothing, &profile), (Placement::Profile, BTreeMap::new()));
        assert!(!root.0.join(PORTABLE_CONFIG_FOLDER_NAME).exists());
    }

    #[test]
    fn folders_the_environment_gives_win_over_the_marker() {
        let root = Folder::new("given");
        std::fs::write(root.0.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
        let profile = profile_in(&root.0);
        let config = |name: &str| (name == CONFIG_FOLDER_VARIABLE).then(|| "C:/given".to_owned());
        let data = |name: &str| (name == DATA_FOLDER_VARIABLE).then(|| "C:/given".to_owned());
        let empty = |_: &str| Some(String::new());
        assert_eq!(run(Some(&root.0), &config, &profile).0, Placement::Profile);
        assert_eq!(run(Some(&root.0), &data, &profile).0, Placement::Profile);
        assert!(matches!(run(Some(&root.0), &empty, &profile).0, Placement::Portable { .. }));
    }

    #[test]
    fn a_portable_copy_keeps_everything_next_to_itself_and_takes_the_profile_once() {
        let root = Folder::new("portable");
        let program = root.0.join("KeySwitch");
        std::fs::create_dir_all(&program).unwrap();
        std::fs::write(program.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
        let profile = profile_in(&root.0);
        std::fs::create_dir_all(profile.config.join("nested")).unwrap();
        std::fs::write(profile.config.join("config.json"), "{}").unwrap();
        std::fs::write(profile.config.join("nested").join("inner.json"), "1").unwrap();
        std::fs::create_dir_all(profile.data.join(UPDATES_FOLDER_NAME)).unwrap();
        std::fs::write(profile.data.join(UPDATES_FOLDER_NAME).join("KeySwitch-Setup.exe"), "x").unwrap();
        std::fs::write(profile.data.join("learning.json"), "[]").unwrap();
        let (placement, set) = run(Some(&program), &nothing, &profile);
        let config = program.join(PORTABLE_CONFIG_FOLDER_NAME);
        let data = program.join(PORTABLE_DATA_FOLDER_NAME);
        assert_eq!(placement, Placement::Portable { folder: program.clone(), copied: Copied { files: 3, failures: vec![] }, updatable: true });
        assert_eq!(set, BTreeMap::from([(CONFIG_FOLDER_VARIABLE.to_owned(), Some(config.clone())), (DATA_FOLDER_VARIABLE.to_owned(), Some(data.clone()))]));
        assert_eq!(std::fs::read_to_string(config.join("nested").join("inner.json")).unwrap(), "1");
        assert!(data.join("learning.json").is_file());
        assert!(!data.join(UPDATES_FOLDER_NAME).exists());
        assert!(!config.join(PORTABLE_WRITE_CHECK_FILE_NAME).exists());
        // A later start copies nothing: what the copy changed is its own.
        std::fs::write(config.join("config.json"), "{\"enabled\": false}").unwrap();
        std::fs::write(profile.config.join("later.json"), "{}").unwrap();
        assert_eq!(run(Some(&program), &nothing, &profile).0, Placement::Portable { folder: program.clone(), copied: Copied::default(), updatable: true });
        assert_eq!(std::fs::read_to_string(config.join("config.json")).unwrap(), "{\"enabled\": false}");
        assert!(!config.join("later.json").exists());
    }

    #[test]
    fn a_file_already_there_is_kept_and_a_file_that_fails_is_named() {
        let root = Folder::new("failures");
        let from = root.0.join("from");
        let to = root.0.join("to");
        std::fs::create_dir_all(from.join("folder")).unwrap();
        std::fs::write(from.join("kept.json"), "new").unwrap();
        std::fs::write(from.join("added.json"), "added").unwrap();
        std::fs::write(from.join("folder").join("inner"), "x").unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("kept.json"), "old").unwrap();
        let mut copied = Copied::default();
        copy_tree(&from, &to, &[], &mut copied);
        assert_eq!(copied, Copied { files: 2, failures: vec![] });
        assert_eq!(std::fs::read_to_string(to.join("kept.json")).unwrap(), "old");
        assert!(to.join("folder").join("inner").is_file());
        // Into a file nothing goes: each file and folder is named.
        let file_target = root.0.join("file-target");
        std::fs::write(&file_target, "").unwrap();
        let mut failed = Copied::default();
        copy_tree(&from, &file_target, &[], &mut failed);
        assert_eq!(failed.files, 0);
        assert_eq!(failed.failures.len(), 3, "{:?}", failed.failures);
        assert!(failed.failures.iter().any(|failure| failure.contains("folder")));
        // A source that is no folder copies nothing.
        let mut nothing_copied = Copied::default();
        copy_tree(&from.join("kept.json"), &to, &[], &mut nothing_copied);
        assert_eq!(nothing_copied, Copied::default());
    }

    #[test]
    fn a_folder_that_cannot_be_written_keeps_the_profile() {
        let root = Folder::new("unwritable");
        std::fs::write(root.0.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
        // The folder of the settings is taken by a file: it cannot be made.
        std::fs::write(root.0.join(PORTABLE_CONFIG_FOLDER_NAME), "").unwrap();
        let (placement, set) = run(Some(&root.0), &nothing, &profile_in(&root.0));
        assert!(matches!(&placement, Placement::Unwritable { folder, .. } if *folder == root.0), "{placement:?}");
        // The installer does not update it, and updates one whose folder can be written where it stands.
        assert!(placement.updated_by_hand() && placement.is_portable());
        assert_eq!(placement.folder_to_update(), None);
        let portable = Placement::Portable { folder: root.0.clone(), copied: Copied::default(), updatable: true };
        assert!(!portable.updated_by_hand() && portable.is_portable());
        assert_eq!(portable.folder_to_update(), Some(root.0.as_path()));
        let settings_alone = Placement::Portable { folder: root.0.clone(), copied: Copied::default(), updatable: false };
        assert!(settings_alone.updated_by_hand() && settings_alone.is_portable());
        assert_eq!(settings_alone.folder_to_update(), None);
        assert!(!Placement::Profile.updated_by_hand() && !Placement::Profile.is_portable());
        assert_eq!(Placement::Profile.folder_to_update(), None);
        assert!(Placement::NotInstalled.updated_by_hand() && !Placement::NotInstalled.is_portable());
        assert_eq!(Placement::NotInstalled.folder_to_update(), None);
        assert!(set.is_empty());
        std::fs::remove_file(root.0.join(PORTABLE_CONFIG_FOLDER_NAME)).unwrap();
        std::fs::write(root.0.join(PORTABLE_DATA_FOLDER_NAME), "").unwrap();
        assert!(matches!(run(Some(&root.0), &nothing, &profile_in(&root.0)).0, Placement::Unwritable { .. }));
        std::fs::remove_file(root.0.join(PORTABLE_DATA_FOLDER_NAME)).unwrap();
        // The check file is taken by a folder that is not empty: it can be neither written nor removed.
        std::fs::create_dir_all(root.0.join(PORTABLE_CONFIG_FOLDER_NAME).join(PORTABLE_WRITE_CHECK_FILE_NAME).join("x")).unwrap();
        assert!(matches!(run(Some(&root.0), &nothing, &profile_in(&root.0)).0, Placement::Unwritable { .. }));
    }

    /// A first start that could not write into the folder it had just made (a guard of the system held the check file)
    /// leaves empty folders behind. The start after it, which can, is still the first one: the settings and the rules of
    /// the profile come over.
    #[test]
    fn a_first_start_that_failed_leaves_the_profile_to_the_next_one() {
        let root = Folder::new("failed-first");
        let program = root.0.join("KeySwitch");
        let taken = program.join(PORTABLE_CONFIG_FOLDER_NAME).join(PORTABLE_WRITE_CHECK_FILE_NAME);
        std::fs::create_dir_all(taken.join("x")).unwrap();
        std::fs::write(program.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
        let profile = profile_in(&root.0);
        std::fs::create_dir_all(&profile.config).unwrap();
        std::fs::write(profile.config.join("config.json"), "{}").unwrap();
        assert!(matches!(run(Some(&program), &nothing, &profile).0, Placement::Unwritable { .. }));
        std::fs::remove_dir_all(&taken).unwrap();
        let copied = Copied { files: 1, failures: vec![] };
        assert_eq!(run(Some(&program), &nothing, &profile).0, Placement::Portable { folder: program.clone(), copied, updatable: true });
        assert!(program.join(PORTABLE_CONFIG_FOLDER_NAME).join("config.json").is_file());
    }

    /// The archive unpacked into the folder an installed copy keeps its data in, or into a folder inside it: the copy takes
    /// the files of the profile once and does not copy its own folder into itself, one level deeper each time.
    #[test]
    fn a_copy_inside_the_profile_folder_does_not_copy_itself() {
        for (name, inner) in [("the-data-folder", ""), ("inside-the-data-folder", "portable")] {
            let root = Folder::new(name);
            let profile = profile_in(&root.0);
            let program = profile.data.join(inner);
            std::fs::create_dir_all(&program).unwrap();
            std::fs::create_dir_all(&profile.config).unwrap();
            std::fs::write(program.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
            std::fs::write(profile.config.join("config.json"), "{}").unwrap();
            std::fs::write(profile.data.join("learning.json"), "[]").unwrap();
            let (placement, _) = run(Some(&program), &nothing, &profile);
            let (config, data) = (program.join(PORTABLE_CONFIG_FOLDER_NAME), program.join(PORTABLE_DATA_FOLDER_NAME));
            assert!(config.join("config.json").is_file());
            assert!(data.join("learning.json").is_file());
            for own in [PORTABLE_CONFIG_FOLDER_NAME, PORTABLE_DATA_FOLDER_NAME, "portable"] {
                assert!(!data.join(own).exists(), "{name}: {own} is in the copy's own data");
            }
            assert!(matches!(placement, Placement::Portable { copied, .. } if copied.failures.is_empty()), "{name}");
        }
    }

    #[test]
    fn the_log_says_where_the_copy_keeps_its_files() {
        let folder = PathBuf::from("D:/KeySwitch");
        assert_eq!((log_line(&Placement::Profile), log_line(&Placement::NotInstalled)), (None, None));
        let quiet = log_line(&Placement::Portable { folder: folder.clone(), copied: Copied::default(), updatable: true }).unwrap();
        assert!(quiet.0 == Level::Info && quiet.1.contains("D:/KeySwitch") && !quiet.1.contains("скопировано"));
        let copied = log_line(&Placement::Portable { folder: folder.clone(), copied: Copied { files: 4, failures: vec![] }, updatable: true }).unwrap();
        assert!(copied.0 == Level::Info && copied.1.contains("скопировано файлов: 4"));
        let failed = log_line(&Placement::Portable { folder: folder.clone(), copied: Copied { files: 0, failures: vec!["a: denied".to_owned()] }, updatable: true }).unwrap();
        assert!(failed.0 == Level::Warning && failed.1.contains("не скопированы: a: denied"));
        let unwritable = log_line(&Placement::Unwritable { folder, error: "denied".to_owned() }).unwrap();
        assert!(unwritable.0 == Level::Warning && unwritable.1.contains("(denied)"));
    }

    /// `start` changes the environment of the process, so it runs in a process of its own.
    #[test]
    fn the_program_learns_its_folders_from_the_start() {
        const CHILD: &str = "KS_TEST_PORTABLE_CHILD";
        const FOLDER: &str = "KS_TEST_PORTABLE_FOLDER";
        const INSTALLED: &str = "KS_TEST_PORTABLE_INSTALLED";
        const ELSEWHERE: &str = "KS_TEST_PORTABLE_ELSEWHERE";
        if let Some(folder) = std::env::var_os(FOLDER).filter(|_| std::env::var_os(CHILD).is_some()) {
            let folder = PathBuf::from(folder);
            assert_eq!(placement(), None);
            assert!(!updated_by_hand() && !is_portable() && folder_to_update().is_none());
            log_placement();
            let elsewhere = std::env::var_os(ELSEWHERE).map(PathBuf::from);
            // The installer names the folder it updates: this one, or another copy's.
            start(Some(&folder), Some(elsewhere.as_ref().unwrap_or(&folder)));
            if elsewhere.is_some() {
                assert_eq!(placement(), Some(&Placement::NotInstalled));
                assert!(updated_by_hand() && !is_portable() && folder_to_update().is_none());
                return;
            }
            if let Some(portable) = std::env::var_os(INSTALLED).map(PathBuf::from) {
                // The folders a portable copy passed on through the programs it started are given up.
                assert!(!is_portable() && !updated_by_hand() && folder_to_update().is_none());
                assert_eq!(std::env::var_os(CONFIG_FOLDER_VARIABLE), None);
                assert_eq!(std::env::var_os(DATA_FOLDER_VARIABLE), None);
                assert!(!ks_config::config::config_dir().starts_with(&portable));
                assert!(!ks_config::history::data_dir().starts_with(&portable));
                return;
            }
            assert!(is_portable() && !updated_by_hand());
            assert_eq!(folder_to_update(), Some(folder.as_path()));
            assert_eq!(ks_config::config::config_dir(), folder.join(PORTABLE_CONFIG_FOLDER_NAME));
            assert_eq!(ks_config::history::data_dir(), folder.join(PORTABLE_DATA_FOLDER_NAME));
            log_placement();
            return;
        }
        let root = Folder::new("start");
        std::fs::write(root.0.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
        let unwritable = Folder::new("start-unwritable");
        let name = "portable::tests::the_program_learns_its_folders_from_the_start";
        let child = |folder: &Path| {
            std::process::Command::new(std::env::current_exe().expect("this test"))
                .args(["--exact", name])
                .env(CHILD, "1")
                .env(FOLDER, folder)
                .env_remove(CONFIG_FOLDER_VARIABLE)
                .env_remove(DATA_FOLDER_VARIABLE)
                .env("APPDATA", unwritable.0.join("roaming"))
                .env("LOCALAPPDATA", unwritable.0.join("local"))
                .env("XDG_CONFIG_HOME", unwritable.0.join("roaming"))
                .env("XDG_DATA_HOME", unwritable.0.join("local"))
                .status()
                .expect("started")
        };
        assert!(child(&root.0).success());
        assert!(root.0.join(PORTABLE_DATA_FOLDER_NAME).is_dir());
        // The installed program an installer downloaded in a browser the portable copy started inherits its folders.
        let installed = Folder::new("start-installed");
        let inherited = std::process::Command::new(std::env::current_exe().expect("this test"))
            .args(["--exact", name])
            .env(CHILD, "1")
            .env(FOLDER, &installed.0)
            .env(INSTALLED, &root.0)
            .env(CONFIG_FOLDER_VARIABLE, root.0.join(PORTABLE_CONFIG_FOLDER_NAME))
            .env(DATA_FOLDER_VARIABLE, root.0.join(PORTABLE_DATA_FOLDER_NAME))
            .env("APPDATA", unwritable.0.join("roaming"))
            .env("LOCALAPPDATA", unwritable.0.join("local"))
            .env("XDG_CONFIG_HOME", unwritable.0.join("roaming"))
            .env("XDG_DATA_HOME", unwritable.0.join("local"))
            .status()
            .expect("started");
        assert!(inherited.success());
        // A copy that stands beside the installed one, built or unpacked there, is no copy the installer updates.
        let elsewhere = std::process::Command::new(std::env::current_exe().expect("this test"))
            .args(["--exact", name])
            .env(CHILD, "1")
            .env(FOLDER, &installed.0)
            .env(ELSEWHERE, &root.0)
            .env_remove(CONFIG_FOLDER_VARIABLE)
            .env_remove(DATA_FOLDER_VARIABLE)
            .status()
            .expect("started");
        assert!(elsewhere.success());
    }

    /// A child process inherits the environment of its parent. A browser a portable copy started to open a page passes the
    /// copy's folders on to an installer downloaded in it, and the installer to the program it starts at its end: that
    /// program, installed, keeps the profile, and a portable copy started so keeps its own folders and is updated by hand.
    #[test]
    fn folders_a_portable_copy_passed_on_are_given_up() {
        let root = Folder::new("passed-on");
        let profile = profile_in(&root.0);
        let other = root.0.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
        let folder_of = |copy: &Path, name: &str| {
            Some(copy.join(if name == CONFIG_FOLDER_VARIABLE { PORTABLE_CONFIG_FOLDER_NAME } else { PORTABLE_DATA_FOLDER_NAME }).display().to_string())
        };
        let of_other = |name: &str| folder_of(&other, name);
        let installed = root.0.join("installed");
        std::fs::create_dir_all(&installed).unwrap();
        let both_go = BTreeMap::from([(CONFIG_FOLDER_VARIABLE.to_owned(), None), (DATA_FOLDER_VARIABLE.to_owned(), None)]);
        assert_eq!(run(Some(&installed), &of_other, &profile), (Placement::Profile, both_go.clone()));
        assert_eq!(run(None, &of_other, &profile), (Placement::Profile, both_go));
        // The data folder of a portable copy given as the settings folder is no folder that copy made: it is given.
        let swapped = |name: &str| of_other(if name == CONFIG_FOLDER_VARIABLE { DATA_FOLDER_VARIABLE } else { CONFIG_FOLDER_VARIABLE });
        assert_eq!(run(Some(&installed), &swapped, &profile), (Placement::Profile, BTreeMap::new()));
        // Nor is a folder of that name beside no marker.
        let unmarked = root.0.join("unmarked");
        assert_eq!(run(Some(&installed), &|name| folder_of(&unmarked, name), &profile), (Placement::Profile, BTreeMap::new()));
        // A portable copy started with the folders of another one, or with its own, keeps its own.
        let portable = root.0.join("portable");
        std::fs::create_dir_all(&portable).unwrap();
        std::fs::write(portable.join(PORTABLE_MARKER_FILE_NAME), "").unwrap();
        let own = BTreeMap::from([
            (CONFIG_FOLDER_VARIABLE.to_owned(), Some(portable.join(PORTABLE_CONFIG_FOLDER_NAME))),
            (DATA_FOLDER_VARIABLE.to_owned(), Some(portable.join(PORTABLE_DATA_FOLDER_NAME))),
        ]);
        let of_itself = |name: &str| folder_of(&portable, name);
        let environments: [&dyn Fn(&str) -> Option<String>; 2] = [&of_other, &of_itself];
        for environment in environments {
            let (placement, set) = run(Some(&portable), environment, &profile);
            assert!(placement.is_portable(), "{placement:?}");
            assert!(matches!(&placement, Placement::Portable { folder, .. } if *folder == portable), "{placement:?}");
            assert_eq!(set, own);
        }
    }
}
