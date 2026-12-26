//! Persistent, observable application settings.
//!
//! The file and its tree are kept by `settings_file`. A setting is named by a typed [`Key`] (`constants.rs` has one for
//! every setting): [`SettingsStore::read`] gives its value in that type and [`SettingsStore::write`] sets it, and
//! [`SettingsStore::subscribe_changes`] tells of each change as a [`SettingChange`]. The dotted-path calls next to them
//! serve the crates that are not typed yet.

use crate::constants::{SETTINGS_FILE_NAME, SettingChange, UNREADABLE_FILE_SUFFIX, UNREADABLE_FILE_TIME_FORMAT};
use crate::logsetup::{local_time, strftime, warning};
use crate::pycompat::with_name_suffix;
use crate::settings_file::Subscriber;
pub use crate::settings_file::{Key, SettingCallback, SettingsData, default_settings};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};

const LOGGER_NAME: &str = "keyswitch.config";

/// What [`SettingsStore::subscribe_changes`] calls with each change.
pub type ChangeCallback = Arc<dyn Fn(&SettingChange) + Send + Sync>;
/// What [`SettingsStore::subscribe`] returns; calling it more than once is harmless.
pub type Unsubscribe = Box<dyn Fn() + Send + Sync>;

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// `Path.home()`.
pub fn home_dir() -> PathBuf {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env_nonempty(variable).map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// `config_dir()` with the environment given: `KEYSWITCH_CONFIG_DIR`, else `%APPDATA%\KeySwitch` on Windows and
/// `$XDG_CONFIG_HOME/keyswitch` (`~/.config/keyswitch`) elsewhere. macOS follows the second rule, as the Python does.
pub fn config_dir_from(windows: bool, home: &Path, env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let get = |name: &str| env(name).filter(|value| !value.is_empty());
    if let Some(over) = get("KEYSWITCH_CONFIG_DIR") {
        return PathBuf::from(over);
    }
    if windows {
        let base = match get("APPDATA") {
            Some(roaming) => PathBuf::from(roaming),
            None => home.join("AppData").join("Roaming"),
        };
        return base.join("KeySwitch");
    }
    let base = match get("XDG_CONFIG_HOME") {
        Some(xdg) => PathBuf::from(xdg),
        None => home.join(".config"),
    };
    base.join("keyswitch")
}

#[must_use]
pub fn config_dir() -> PathBuf {
    config_dir_from(running_on_windows(), &home_dir(), &|name| std::env::var(name).ok())
}

fn running_on_windows() -> bool {
    cfg!(windows)
}

/// Move a user file that could not be read out of the way of the next save.
///
/// The application then runs on defaults, and saving them must not destroy what the user had: the bytes stay next to
/// the file under a dated name.
#[must_use]
pub fn set_aside_unreadable(path: &Path) -> Option<PathBuf> {
    move_aside(path).inspect_err(|error| warning(LOGGER_NAME, &format!("{} could not be read or moved aside: {error}", path.display()))).ok()
}

fn move_aside(path: &Path) -> io::Result<PathBuf> {
    let suffix = format!("{UNREADABLE_FILE_SUFFIX}{}", strftime(UNREADABLE_FILE_TIME_FORMAT, &local_time()));
    let target = with_name_suffix(path, &suffix);
    std::fs::rename(path, &target)?;
    let name = target.file_name().map_or_default(|n| n.to_string_lossy().into_owned());
    warning(LOGGER_NAME, &format!("{} could not be read; kept as {}, defaults in use", path.display(), name));
    Ok(target)
}

/// The file of a store: read, moved aside, or left where it is until it can be read.
///
/// A file another program holds for a moment is a good one. It was taken for a broken one, and the first change of a
/// setting after that moved it aside and saved the defaults in its place: the program the user had turned off was on
/// again. Such a file is read again before anything is changed or saved (`waits`), and nothing is saved over it until it is
/// read.
#[derive(Default)]
pub(crate) struct UnreadFile {
    waits: AtomicBool,
    aside: Mutex<Option<PathBuf>>,
    told: Once,
}

impl UnreadFile {
    /// The bytes of the file, or `None` where there is none to read: none was written yet, or this program may not read it
    /// and it was moved aside. An error leaves it in its place for the next try.
    pub(crate) fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        let found = match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
            Err(error) if matches!(error.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::IsADirectory) => {
                return self.set_aside(path).map(|()| None);
            }
            Err(error) => Err(error),
        };
        self.note(path, &found);
        found
    }

    /// Move aside a file that holds nothing this program understands. One that cannot be moved waits.
    pub(crate) fn set_aside(&self, path: &Path) -> io::Result<()> {
        let moved = move_aside(path);
        self.note(path, &moved);
        *lock(&self.aside) = Some(moved?);
        Ok(())
    }

    /// The file waits after a failure. The log hears of the first one: the tries go on for as long as it takes.
    fn note<T>(&self, path: &Path, tried: &io::Result<T>) {
        self.waits.store(tried.is_err(), Ordering::Relaxed);
        if let Err(error) = tried {
            self.told.call_once(|| warning(LOGGER_NAME, &format!("{} could not be read or moved aside: {error}", path.display())));
        }
    }

    /// Whether the file is still to be read.
    pub(crate) fn waits(&self) -> bool {
        self.waits.load(Ordering::Relaxed)
    }

    /// Where the last file moved aside went.
    pub(crate) fn aside(&self) -> Option<PathBuf> {
        lock(&self.aside).clone()
    }

    /// Asked before every save: what the program holds in place of a file it has not read must not be written over it.
    pub(crate) fn before_save(&self, path: &Path) -> io::Result<()> {
        if self.waits() {
            return Err(io::Error::other(format!("{} не удалось прочитать, поэтому файл не перезаписан", path.display())));
        }
        Ok(())
    }
}

/// Whether a list may be changed beside a file that waits, after another try to read it. One that another program holds is a
/// good file: a list made without knowing what is in it would be lost with the next reading, or take its place. One out of
/// this program's reach stops no change for this session.
pub(crate) fn changeable(tried: io::Result<()>) -> io::Result<()> {
    tried.or_else(|error| if error.kind() == io::ErrorKind::PermissionDenied { Ok(()) } else { Err(error) })
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) struct Data {
    pub(crate) data: SettingsData,
    /// Whether the last save failed: the file holds other settings than these.
    pub(crate) unsaved: bool,
    /// Whether the switching is off only because the file could not be read at the start (`load_first`).
    pub(crate) off_until_read: bool,
    /// The settings changed while the file waited, by their dotted paths: they are laid over what is read.
    pub(crate) pending: SettingsData,
}

type Callbacks = Arc<Mutex<Vec<(u64, Subscriber)>>>;

/// Thread-safe JSON settings with dotted-path access and change callbacks.
pub struct SettingsStore {
    pub path: PathBuf,
    pub(crate) defaults: SettingsData,
    pub(crate) state: Mutex<Data>,
    pub(crate) unread: UnreadFile,
    pub(crate) callbacks: Callbacks,
    next_callback: Mutex<u64>,
}

impl SettingsStore {
    /// `SettingsStore(path)`: the file is read at once (`config_dir()/config.json` for `None`).
    #[must_use]
    pub fn new(path: Option<PathBuf>) -> SettingsStore {
        Self::with_defaults(path, default_settings(None))
    }

    /// A store backed by `defaults` instead of this platform's shipped table (used by trace replay for older schemas).
    #[must_use]
    pub fn with_defaults(path: Option<PathBuf>, defaults: SettingsData) -> SettingsStore {
        let store = SettingsStore {
            path: path.unwrap_or_else(|| config_dir().join(SETTINGS_FILE_NAME)),
            state: Mutex::new(Data::of(defaults.clone())),
            unread: UnreadFile::default(),
            defaults,
            callbacks: Arc::new(Mutex::new(Vec::new())),
            next_callback: Mutex::new(0),
        };
        store.load_first();
        store
    }

    /// Where an unreadable settings file was moved, if anywhere.
    pub fn unreadable(&self) -> Option<PathBuf> {
        self.unread.aside()
    }

    /// Writes the settings: aside under a temporary name, then swapped in.
    pub fn save(&self) -> io::Result<()> {
        if self.unread.waits() {
            self.recover()?;
        }
        self.save_locked(&mut lock(&self.state))
    }

    pub(crate) fn callbacks_snapshot(&self) -> Vec<Subscriber> {
        lock(&self.callbacks).iter().map(|(_, subscriber)| subscriber.clone()).collect()
    }

    fn add_subscriber(&self, subscriber: Subscriber) -> Unsubscribe {
        let id = {
            let mut next = lock(&self.next_callback);
            *next += 1;
            *next
        };
        lock(&self.callbacks).push((id, subscriber));
        let callbacks = Arc::clone(&self.callbacks);
        Box::new(move || {
            lock(&callbacks).retain(|(held, _)| *held != id);
        })
    }

    /// `subscribe(callback)`: called with the dotted path that changed (`"*"` for a reset) and its new value.
    pub fn subscribe(&self, callback: SettingCallback) -> Unsubscribe {
        self.add_subscriber(Subscriber::Tree(callback))
    }

    /// Called after each change of a setting of the table with what changed, and of a `reset` with `SettingChange::Reset`.
    pub fn subscribe_changes(&self, callback: ChangeCallback) -> Unsubscribe {
        self.add_subscriber(Subscriber::Change(callback))
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::constants::{APPLICATIONS_REMOTE_KEY_INTERVAL_MS as INTERVAL, DEFAULT_REMOTE_KEY_INTERVAL_MS, ENABLED, GENERAL_KEEP_HISTORY};

    #[test]
    fn the_folder_of_the_running_system_has_a_name() {
        let _ = config_dir();
    }

    #[test]
    fn paths_honor_overrides_and_xdg() {
        let home = Path::new("/home/u");
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
        };
        assert_eq!(config_dir_from(false, home, &env(&[("KEYSWITCH_CONFIG_DIR", "/tmp/key-conf")])), Path::new("/tmp/key-conf"));
        assert_eq!(config_dir_from(false, home, &env(&[("XDG_CONFIG_HOME", "/tmp/xdg")])), Path::new("/tmp/xdg/keyswitch"));
        assert_eq!(config_dir_from(false, home, &env(&[("XDG_CONFIG_HOME", "")])), Path::new("/home/u/.config/keyswitch"));
        assert_eq!(config_dir_from(true, home, &env(&[("APPDATA", "C:/R")])), Path::new("C:/R/KeySwitch"));
        assert_eq!(config_dir_from(true, home, &env(&[])), Path::new("/home/u/AppData/Roaming/KeySwitch"));
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ks-held-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The file at `path` held by another program until this is dropped: on Windows it is open and shared with nobody. No
    /// other system holds a file so; there a link that leads to itself stands in its place, which cannot be read either.
    struct Held {
        path: PathBuf,
        #[cfg(windows)]
        file: Option<std::fs::File>,
    }

    impl Held {
        #[cfg(windows)]
        fn new(path: &Path) -> Held {
            use std::os::windows::fs::OpenOptionsExt as _;
            Held { path: path.to_path_buf(), file: Some(std::fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()) }
        }

        #[cfg(unix)]
        fn new(path: &Path) -> Held {
            std::fs::rename(path, with_name_suffix(path, ".held")).unwrap();
            std::os::unix::fs::symlink(path, path).unwrap();
            Held { path: path.to_path_buf() }
        }
    }

    impl Drop for Held {
        #[cfg(windows)]
        fn drop(&mut self) {
            self.file = None;
            assert!(self.path.exists());
        }

        #[cfg(unix)]
        fn drop(&mut self) {
            std::fs::remove_file(&self.path).unwrap();
            std::fs::rename(with_name_suffix(&self.path, ".held"), &self.path).unwrap();
        }
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// The paths `store` tells its subscribers of.
    fn told(store: &SettingsStore) -> Arc<Mutex<Vec<String>>> {
        let told: Arc<Mutex<Vec<String>>> = Arc::default();
        let record = told.clone();
        let _keeps_telling = store.subscribe(Arc::new(move |path, _| record.lock().unwrap().push(path.to_owned())));
        told
    }

    #[test]
    fn settings_held_by_another_program_are_read_later_and_nothing_takes_their_place() {
        let folder = folder("settings");
        let path = folder.join("config.json");
        std::fs::write(&path, r#"{"applications": {"remote_key_interval_ms": 77}, "mine": 42}"#).unwrap();
        let held = Held::new(&path);
        let store = SettingsStore::new(Some(path.clone()));
        let told = told(&store);
        // The user may have turned the program off in there: it does nothing until that is known.
        assert_eq!((store.read(ENABLED), store.read(INTERVAL)), (Some(false), Some(DEFAULT_REMOTE_KEY_INTERVAL_MS)));
        assert_eq!(store.unreadable(), None);
        assert!(store.recover().is_err() && store.save().is_err());
        // A setting changed meanwhile holds at once, and is not saved over what nobody has read.
        assert!(store.write(GENERAL_KEEP_HISTORY, false, true).is_err() && store.write(GENERAL_KEEP_HISTORY, false, true).is_err());
        assert_eq!(store.read(GENERAL_KEEP_HISTORY), Some(false));
        // Everything as shipped, or a list made of what is shipped, is not: that would be the user's file gone.
        assert!(store.reset().is_err() && store.set("exclusions.words", vec!["слово"].into(), true).is_err());
        assert!(store.get("exclusions.words") == store.default("exclusions.words") && store.read(GENERAL_KEEP_HISTORY) == Some(false));
        drop(held);
        assert_eq!(names(&folder), ["config.json"]);
        store.recover().unwrap();
        store.recover().unwrap();
        assert_eq!((store.read(ENABLED), store.read(INTERVAL)), (Some(true), Some(77)));
        // It is laid over the file, and in it.
        let saved = SettingsStore::new(Some(path.clone()));
        assert_eq!((store.read(GENERAL_KEEP_HISTORY), saved.read(GENERAL_KEEP_HISTORY), saved.read(INTERVAL)), (Some(false), Some(false), Some(77)));
        assert_eq!(*told.lock().unwrap(), ["general.keep_history", "*"]);
        store.write(INTERVAL, 88, true).unwrap();
        let saved = SettingsStore::new(Some(path.clone()));
        assert!(saved.read(INTERVAL) == Some(88) && saved.get("mine").is_some());
        // Let go, and not read yet as the user adds to a list: the list was made of the defaults, so it is refused, and the
        // user's own is there for the second try.
        std::fs::write(&path, r#"{"exclusions": {"words": ["один", "два"]}}"#).unwrap();
        let held = Held::new(&path);
        let store = SettingsStore::new(Some(path.clone()));
        drop(held);
        let refused = store.set("exclusions.words", vec!["три"].into(), true).unwrap_err();
        assert!(refused.to_string().contains("повторите"));
        assert_eq!(store.get("exclusions.words"), Some(vec!["один", "два"].into()));
        store.set("exclusions.words", vec!["один", "два", "три"].into(), true).unwrap();
        let saved = SettingsStore::new(Some(path.clone()));
        assert_eq!(saved.get("exclusions.words"), Some(vec!["один", "два", "три"].into()));
        assert_eq!(names(&folder), ["config.json"]);
        // Turned on by the user while nobody knew what the file says: on it stays.
        std::fs::write(&path, r#"{"enabled": false, "exclusions": {"words": ["один", "два", "три"]}}"#).unwrap();
        let held = Held::new(&path);
        let store = SettingsStore::new(Some(path.clone()));
        assert!(store.write(ENABLED, true, true).is_err() && store.read(ENABLED) == Some(true));
        drop(held);
        store.recover().unwrap();
        assert!(store.read(ENABLED) == Some(true) && SettingsStore::new(Some(path.clone())).read(ENABLED) == Some(true));
        // Changed in the moment between the file let go and read: over what it holds.
        let held = Held::new(&path);
        let store = SettingsStore::new(Some(path.clone()));
        drop(held);
        store.write(INTERVAL, 33, true).unwrap();
        assert!(store.read(INTERVAL) == Some(33) && store.get("exclusions.words") == saved.get("exclusions.words"));
        // Saved and put back whole once it can be read.
        let held = Held::new(&path);
        let store = SettingsStore::new(Some(path.clone()));
        drop(held);
        store.save().unwrap();
        assert_eq!(store.get("exclusions.words"), saved.get("exclusions.words"));
        let held = Held::new(&path);
        let store = SettingsStore::new(Some(path));
        drop(held);
        store.reset().unwrap();
        assert_ne!(store.get("exclusions.words"), saved.get("exclusions.words"));
        // Gone by the time it could be read: a program with no file of settings is on.
        let held = Held::new(&saved.path);
        let store = SettingsStore::new(Some(saved.path.clone()));
        assert_eq!(store.read(ENABLED), Some(false));
        drop(held);
        std::fs::remove_file(&saved.path).unwrap();
        store.recover().unwrap();
        assert_eq!(store.read(ENABLED), Some(true));
    }

    #[test]
    fn a_setting_that_could_not_be_saved_holds_and_goes_to_the_file_when_it_is_set_again() {
        let folder = folder("unsaved");
        let path = folder.join("config.json");
        std::fs::write(&path, r#"{"enabled": true}"#).unwrap();
        let store = SettingsStore::new(Some(path.clone()));
        let told = told(&store);
        let on_disk = || SettingsStore::new(Some(path.clone())).read(ENABLED);
        // A folder where the new file is written first: nothing can be saved.
        let in_the_way = folder.join("config.json.tmp");
        std::fs::create_dir(&in_the_way).unwrap();
        assert!(store.write(ENABLED, false, true).is_err());
        assert_eq!((store.read(ENABLED), on_disk()), (Some(false), Some(true)));
        assert!(store.reset().is_err());
        assert_eq!((store.read(ENABLED), on_disk()), (Some(true), Some(true)));
        assert!(store.write(ENABLED, false, true).is_err() && store.write(ENABLED, false, true).is_err());
        assert!(store.recover().is_err());
        std::fs::remove_dir(&in_the_way).unwrap();
        store.write(ENABLED, false, true).unwrap();
        assert_eq!((store.read(ENABLED), on_disk()), (Some(false), Some(false)));
        assert_eq!(*told.lock().unwrap(), ["enabled", "*", "enabled"]);
        // Nobody sets it again: the next look at the files saves it.
        std::fs::create_dir(&in_the_way).unwrap();
        assert!(store.write(ENABLED, true, true).is_err());
        std::fs::remove_dir(&in_the_way).unwrap();
        store.recover().unwrap();
        assert_eq!(on_disk(), Some(true));
    }

    #[test]
    fn the_other_files_of_the_user_held_by_another_program_are_read_before_the_first_change() {
        use crate::learning::{LearnedRule, LearningStore};
        use crate::personal_words::PersonalWords;
        use crate::snippets::SnippetStore;
        let folder = folder("others");
        let rules = folder.join("learning.json");
        let words = folder.join("personal-words.json");
        let snippets = folder.join("snippets.json");
        let old = LearnedRule::new("hello", 0, 1);
        let new = LearnedRule::new("other", 0, 1);
        LearningStore::new(Some(rules.clone()), None).unwrap().add_rule(old.clone()).unwrap();
        let first = PersonalWords::always_persisting(Some(words.clone()));
        first.add("старое");
        first.settle();
        SnippetStore::open(snippets.clone()).save(None, "old", "first").unwrap();

        let held = [&rules, &words, &snippets].map(|path| Held::new(path));
        let kept_rules = LearningStore::new(Some(rules.clone()), None).unwrap();
        let kept_words = PersonalWords::always_persisting(Some(words.clone()));
        let kept_snippets = SnippetStore::open(snippets.clone());
        let told = Arc::new(AtomicBool::new(false));
        let tell = told.clone();
        kept_snippets.subscribe(Arc::new(move |_: &SnippetStore| tell.store(true, Ordering::Relaxed)));
        assert!(kept_rules.recover().is_err() && kept_words.recover().is_err() && kept_snippets.recover().is_err());
        assert!(kept_rules.remove_rule(&old).is_err() && kept_rules.clear().is_err() && kept_rules.add_rule(new.clone()).is_err());
        assert!(kept_rules.replace_rule(&old, new.clone()).is_err() && kept_rules.save().is_err());
        assert!(kept_snippets.save(None, "new", "second").is_err() && kept_snippets.remove("old").is_err());
        assert!(kept_snippets.rename("old", "new").is_err() && kept_snippets.clear().is_err());
        kept_words.add("на раз");
        assert!(kept_words.contains("на раз") && !kept_words.contains("старое"));
        assert!(kept_rules.count() == 0 && kept_snippets.count() == 0 && !kept_snippets.active() && !told.load(Ordering::Relaxed));

        drop(held);
        kept_rules.recover().unwrap();
        assert_eq!(kept_rules.rules(), std::slice::from_ref(&old));
        kept_rules.add_rule(new).unwrap();
        kept_snippets.recover().unwrap();
        assert!(kept_snippets.active() && told.load(Ordering::Relaxed));
        kept_snippets.recover().unwrap();
        kept_snippets.save(None, "new", "second").unwrap();
        kept_words.add("новое");
        kept_words.settle();
        kept_words.recover().unwrap();
        assert_eq!(LearningStore::new(Some(rules), None).unwrap().count(), 2);
        assert_eq!(SnippetStore::open(snippets).count(), 2);
        let words = PersonalWords::always_persisting(Some(words));
        assert!(words.contains("старое") && words.contains("новое") && !words.contains("на раз"));
        assert_eq!(names(&folder), ["learning.json", "personal-words.json", "snippets.json"]);
    }

    #[test]
    fn rules_of_an_old_version_that_make_no_sense_are_an_error_when_they_are_read_later_too() {
        use crate::learning::LearningStore;
        let path = folder("old-rules").join("learning.json");
        std::fs::write(&path, r#"{"rules": {"²:word": {"target_group": 1, "confirmations": 5}}}"#).unwrap();
        assert!(LearningStore::new(Some(path.clone()), None).is_err());
        let held = Held::new(&path);
        let store = LearningStore::new(Some(path), None).unwrap();
        drop(held);
        assert!(store.recover().unwrap_err().to_string().contains("invalid literal"));
    }

    #[test]
    fn a_rule_removed_while_the_file_cannot_be_written_does_not_come_back() {
        use crate::learning::{LearnedRule, LearningStore};
        let folder = folder("rules");
        let path = folder.join("learning.json");
        let store = LearningStore::new(Some(path.clone()), None).unwrap();
        let on_disk = || LearningStore::new(Some(path.clone()), None).unwrap().rules();
        let rule = LearnedRule::new("hello", 0, 1);
        let other = LearnedRule::new("other", 0, 1);
        store.add_rule(rule.clone()).unwrap();
        let in_the_way = folder.join("learning.json.tmp");
        std::fs::create_dir(&in_the_way).unwrap();
        assert!(store.remove_rule(&rule).is_err() && store.remove_rule(&rule).is_err() && store.recover().is_err());
        assert_eq!((store.count(), on_disk()), (0, vec![rule.clone()]));
        std::fs::remove_dir(&in_the_way).unwrap();
        assert!(!store.remove_rule(&rule).unwrap());
        assert_eq!((store.count(), on_disk().len()), (0, 0));
        // Nobody asks again: the next look at the files saves it.
        std::fs::create_dir(&in_the_way).unwrap();
        assert!(store.add_rule(rule.clone()).is_err() && store.replace_rule(&rule, other.clone()).is_err());
        std::fs::remove_dir(&in_the_way).unwrap();
        store.recover().unwrap();
        assert_eq!((store.rules(), on_disk()), (vec![other.clone()], vec![other]));
    }

    /// A folder this program may not write in: what stands in place of the file can be neither read nor moved aside, now or
    /// later, so the program works with the defaults rather than stay off for good.
    #[cfg(unix)]
    #[test]
    fn a_file_out_of_reach_leaves_the_defaults_in_force() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = folder("reach");
        let path = folder.join("config.json");
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        let store = SettingsStore::new(Some(path.clone()));
        assert!(store.read(ENABLED) == Some(true) && store.save().is_err() && store.unreadable().is_none());
        // It can still be turned off for this session, and a rule holds for it too.
        assert!(store.write(ENABLED, false, true).is_err() && store.write(ENABLED, false, true).is_err());
        assert_eq!(store.read(ENABLED), Some(false));
        assert!(store.reset().is_err() && store.read(ENABLED) == Some(true));
        // Nobody's list is lost by one of this session either.
        assert!(store.set("exclusions.words", vec!["слово"].into(), true).is_err());
        assert_eq!(store.get("exclusions.words"), Some(vec!["слово"].into()));
        let rules = crate::learning::LearningStore::new(Some(path.clone()), None).unwrap();
        assert!(rules.add_rule(crate::learning::LearnedRule::new("hello", 0, 1)).is_err() && rules.count() == 1);
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        store.recover().unwrap();
        store.write(ENABLED, false, true).unwrap();
        assert!(path.is_file() && store.unreadable().is_some_and(|aside| aside.is_dir()));
    }
}
