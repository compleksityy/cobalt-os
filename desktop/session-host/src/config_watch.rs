//! Watching the settings file so a change reaches the desktop without a restart.
//!
//! The watcher polls the file's modification time and length. Polling costs one
//! `stat` per interval and needs no inotify handle, no D-Bus service and no
//! extra process, which keeps the session simple and portable. The interval is
//! the session's choice.

use std::path::Path;
use std::time::SystemTime;
use system_config::{ConfigError, Settings, SettingsStore};

/// The identity of a settings file at one moment.
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?
        .as_nanos() as u64;
    Some((mtime, meta.len()))
}

/// Polls the settings file and reports real changes.
#[derive(Clone, Debug)]
pub struct ConfigWatcher {
    store: SettingsStore,
    last: Option<(u64, u64)>,
}

impl ConfigWatcher {
    pub fn new(store: SettingsStore) -> Self {
        let last = stamp(store.path());
        Self { store, last }
    }

    pub fn path(&self) -> &Path {
        self.store.path()
    }

    /// Check for a change. `Some(settings)` means the file changed and parsed.
    /// `None` means nothing changed, or the file is not readable yet.
    pub fn poll(&mut self) -> Option<Result<Settings, ConfigError>> {
        let now = stamp(self.store.path());
        if now == self.last {
            return None;
        }
        self.last = now;
        // A file that was removed or is being written reads as `None` and is
        // retried on the next poll.
        now?;
        Some(self.store.load())
    }

    /// Forget the current stamp, so the next poll reports the file as changed.
    pub fn invalidate(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_theme::Rgba;

    #[test]
    fn a_missing_file_never_reports_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let mut watcher = ConfigWatcher::new(SettingsStore::new(dir.path().join("settings.toml")));
        assert!(watcher.poll().is_none());
        assert!(watcher.poll().is_none());
    }

    #[test]
    fn a_save_is_reported_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let store = SettingsStore::new(&path);
        let mut watcher = ConfigWatcher::new(store.clone());
        assert!(watcher.poll().is_none());

        let mut settings = Settings::default();
        settings.appearance.accent = Rgba::from_hex("#35C98A").unwrap();
        store.save(&settings).unwrap();

        let change = watcher.poll().expect("change").expect("valid settings");
        assert_eq!(change.appearance.accent, Rgba::rgb(0x35, 0xC9, 0x8A));
        assert!(watcher.poll().is_none(), "the same file reported twice");
    }

    #[test]
    fn a_second_edit_is_reported_too() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let store = SettingsStore::new(&path);
        let mut watcher = ConfigWatcher::new(store.clone());

        let mut settings = Settings::default();
        store.save(&settings).unwrap();
        assert!(watcher.poll().is_some());

        settings.appearance.mode = system_theme::ThemeMode::Light;
        // Make sure the length changes as well as the time.
        std::thread::sleep(std::time::Duration::from_millis(10));
        store.save(&settings).unwrap();
        let change = watcher.poll().expect("change").expect("valid settings");
        assert_eq!(change.appearance.mode, system_theme::ThemeMode::Light);
    }

    #[test]
    fn a_corrupt_file_is_reported_as_defaults_not_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let store = SettingsStore::new(&path);
        let mut watcher = ConfigWatcher::new(store.clone());
        std::fs::write(&path, "this is [ not toml").unwrap();
        let change = watcher.poll().expect("change").expect("settings");
        assert_eq!(change, Settings::default());
    }

    #[test]
    fn invalidate_forces_the_next_poll() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let store = SettingsStore::new(&path);
        store.save(&Settings::default()).unwrap();
        let mut watcher = ConfigWatcher::new(store.clone());
        assert!(watcher.poll().is_none());
        watcher.invalidate();
        assert!(watcher.poll().is_some());
        assert_eq!(watcher.path(), path.as_path());
    }
}
