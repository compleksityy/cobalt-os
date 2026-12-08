//! The installed application catalog.
//!
//! The launcher must not offer an entry that cannot start. On Linux the catalog
//! is read from the XDG application directories, so the list is what is really
//! installed on the machine. An entry whose command is missing from `PATH` stays
//! in the list but is marked unavailable, and the launcher will not activate it.

use std::path::{Path, PathBuf};
use std::process::Command;

/// One application that was found on this machine.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CatalogEntry {
    pub app_id: String,
    pub name: String,
    pub category: String,
    /// The command line, when the desktop entry names one that exists.
    pub exec: Option<String>,
}

impl CatalogEntry {
    pub fn new(app_id: &str, name: &str, category: &str, exec: Option<&str>) -> Self {
        Self {
            app_id: app_id.to_string(),
            name: name.to_string(),
            category: category.to_string(),
            exec: exec.map(str::to_string),
        }
    }

    pub fn available(&self) -> bool {
        self.exec.is_some()
    }

    /// True when the entry matches a lowercased search query.
    pub fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        self.name.to_ascii_lowercase().contains(query)
            || self.app_id.to_ascii_lowercase().contains(query)
            || self.category.to_ascii_lowercase().contains(query)
    }

    pub fn to_shell_entry(&self) -> shell::AppEntry {
        shell::AppEntry {
            app_id: self.app_id.clone(),
            name: self.name.clone(),
            category: self.category.clone(),
        }
    }
}

/// Why an application did not start.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("no application with id {0} is installed")]
    Unknown(String),
    #[error("{app_id} has no executable command")]
    NoCommand { app_id: String },
    #[error("cannot start {app_id}: {source}")]
    Spawn {
        app_id: String,
        #[source]
        source: std::io::Error,
    },
}

/// The applications found on this machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppCatalog {
    entries: Vec<CatalogEntry>,
}

impl AppCatalog {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Build a catalog from entries, sorted by name.
    pub fn from_entries(mut entries: Vec<CatalogEntry>) -> Self {
        entries.sort_by_key(|e| (e.name.to_ascii_lowercase(), e.app_id.clone()));
        entries.dedup_by(|a, b| a.app_id == b.app_id);
        Self { entries }
    }

    /// Read the catalog from the running system.
    pub fn scan() -> Self {
        let dirs = desktop_dirs_from(|name| std::env::var(name).ok());
        Self::scan_paths(&dirs)
    }

    pub fn scan_paths(dirs: &[PathBuf]) -> Self {
        Self::from_entries(discover(dirs))
    }

    pub fn entries(&self) -> &[CatalogEntry] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn find(&self, app_id: &str) -> Option<&CatalogEntry> {
        self.entries.iter().find(|e| e.app_id == app_id)
    }

    /// The entries the launcher can show and start.
    pub fn available(&self) -> Vec<&CatalogEntry> {
        self.entries.iter().filter(|e| e.available()).collect()
    }

    /// The shell model entries: only applications that can start.
    pub fn shell_entries(&self) -> Vec<shell::AppEntry> {
        self.entries
            .iter()
            .filter(|e| e.available())
            .map(|e| e.to_shell_entry())
            .collect()
    }

    /// Build the command for an application, without starting it.
    pub fn command(&self, app_id: &str) -> Result<Command, LaunchError> {
        let entry = self
            .find(app_id)
            .ok_or_else(|| LaunchError::Unknown(app_id.to_string()))?;
        let exec = entry.exec.as_ref().ok_or_else(|| LaunchError::NoCommand {
            app_id: app_id.to_string(),
        })?;
        let (program, args) = split_exec(exec);
        let mut command = Command::new(program);
        command.args(args);
        Ok(command)
    }

    /// Start an application. Returns its process id.
    pub fn spawn(&self, app_id: &str) -> Result<u32, LaunchError> {
        let child = self
            .command(app_id)?
            .spawn()
            .map_err(|source| LaunchError::Spawn {
                app_id: app_id.to_string(),
                source,
            })?;
        Ok(child.id())
    }
}

/// The XDG application directories, most specific first.
pub fn desktop_dirs_from(get: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_data_dir = |base: &str| {
        dirs.push(PathBuf::from(base).join("applications"));
    };
    if let Some(home) = get("XDG_DATA_HOME") {
        if !home.is_empty() {
            push_data_dir(&home);
        }
    }
    let data_dirs = get("XDG_DATA_DIRS")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    for dir in data_dirs.split(':').filter(|d| !d.is_empty()) {
        push_data_dir(dir);
    }
    dirs
}

/// Read every desktop entry under the given directories.
pub fn discover(dirs: &[PathBuf]) -> Vec<CatalogEntry> {
    let path_env = std::env::var("PATH").unwrap_or_default();
    discover_with_path(dirs, &path_env)
}

/// The same, with an explicit `PATH`, so a test does not change the process
/// environment.
pub fn discover_with_path(dirs: &[PathBuf], path_env: &str) -> Vec<CatalogEntry> {
    let mut out: Vec<CatalogEntry> = Vec::new();
    for dir in dirs {
        collect_dir(dir, 0, path_env, &mut out);
    }
    out
}

fn collect_dir(dir: &Path, depth: u32, path_env: &str, out: &mut Vec<CatalogEntry>) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Some(mut parsed) = parse_desktop_entry(&text, stem) {
                // A command that is not on PATH stays listed as unavailable.
                if let Some(exec) = parsed.exec.clone() {
                    if !exec_exists_in(&exec, path_env) {
                        parsed.exec = None;
                    }
                }
                out.push(parsed.into());
            }
        } else if path.is_dir() {
            collect_dir(&path, depth + 1, path_env, out);
        }
    }
}

fn exec_exists_in(exec: &str, path_env: &str) -> bool {
    let (program, _) = split_exec(exec);
    executable_exists(&program, path_env)
}

/// True when a program can be found, either by absolute path or in `PATH`.
pub fn executable_exists(program: &str, path_env: &str) -> bool {
    if program.is_empty() {
        return false;
    }
    let path = Path::new(program);
    if path.is_absolute() || program.contains('/') || program.contains('\\') {
        return path.is_file();
    }
    path_env
        .split(':')
        .filter(|d| !d.is_empty())
        .any(|dir| Path::new(dir).join(program).is_file())
}

/// A parsed desktop entry.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DesktopEntry {
    pub app_id: String,
    pub name: String,
    pub category: String,
    /// The command line with field codes removed.
    pub exec: Option<String>,
}

/// Parse a `.desktop` file.
///
/// Only the `[Desktop Entry]` group is read. Entries that ask not to be shown,
/// that are not applications, or that have no `Name` are skipped, so the
/// launcher cannot list a link or a hidden helper as an application.
pub fn parse_desktop_entry(text: &str, file_stem: &str) -> Option<DesktopEntry> {
    let mut in_group = false;
    let mut kind = String::new();
    let mut name = String::new();
    let mut exec = String::new();
    let mut categories = String::new();
    let mut hidden = false;
    let mut no_display = false;

    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_group || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Type" => kind = value.to_string(),
            "Name" => name = value.to_string(),
            "Exec" => exec = value.to_string(),
            "Categories" => categories = value.to_string(),
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if kind != "Application" || hidden || no_display || name.is_empty() {
        return None;
    }
    let exec = strip_field_codes(&exec);
    Some(DesktopEntry {
        app_id: file_stem.to_string(),
        name,
        category: friendly_category(&categories),
        exec: if exec.is_empty() { None } else { Some(exec) },
    })
}

impl DesktopEntry {
    fn into_catalog_entry(self) -> CatalogEntry {
        CatalogEntry {
            app_id: self.app_id,
            name: self.name,
            category: self.category,
            exec: self.exec,
        }
    }
}

impl From<DesktopEntry> for CatalogEntry {
    fn from(entry: DesktopEntry) -> Self {
        entry.into_catalog_entry()
    }
}

/// Split a command line, honouring double quotes.
pub fn split_exec(exec: &str) -> (String, Vec<String>) {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in exec.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    let mut iter = tokens.into_iter();
    let program = iter.next().unwrap_or_default();
    (program, iter.collect())
}

/// Remove `%f`, `%U` and the other desktop-entry field codes.
fn strip_field_codes(exec: &str) -> String {
    exec.split_whitespace()
        .filter(|token| {
            !(token.len() == 2
                && token.starts_with('%')
                && "fFuUdDnNickvm".contains(token.chars().nth(1).unwrap_or(' ')))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Map the first `Categories` value to a short label the launcher can show.
fn friendly_category(categories: &str) -> String {
    let first = categories
        .split(';')
        .map(str::trim)
        .find(|c| !c.is_empty())
        .unwrap_or("");
    match first {
        "" => "Application".to_string(),
        "AudioVideo" | "Audio" | "Video" => "Media".to_string(),
        "Development" => "Development".to_string(),
        "Game" => "Gaming".to_string(),
        "Graphics" => "Graphics".to_string(),
        "Network" => "Network".to_string(),
        "Office" => "Office".to_string(),
        "System" => "System".to_string(),
        "Settings" => "Settings".to_string(),
        "Utility" => "Utilities".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TERMINAL: &str = "\
[Desktop Entry]
Type=Application
Name=Terminal
Exec=kgx --new-window %U
Categories=System;Utility;
";
    const HIDDEN: &str = "\
[Desktop Entry]
Type=Application
Name=Secret Helper
Exec=helper
NoDisplay=true
";
    const LINK: &str = "\
[Desktop Entry]
Type=Link
Name=A link
URL=https://example.invalid
";

    #[test]
    fn a_desktop_entry_is_read() {
        let entry = parse_desktop_entry(TERMINAL, "org.gnome.Console").expect("entry");
        assert_eq!(entry.app_id, "org.gnome.Console");
        assert_eq!(entry.name, "Terminal");
        assert_eq!(entry.category, "System");
        assert_eq!(entry.exec.as_deref(), Some("kgx --new-window"));
    }

    #[test]
    fn hidden_and_non_application_entries_are_skipped() {
        assert!(parse_desktop_entry(HIDDEN, "helper").is_none());
        assert!(parse_desktop_entry(LINK, "link").is_none());
        assert!(parse_desktop_entry("", "empty").is_none());
    }

    #[test]
    fn localised_names_do_not_break_the_parse() {
        let text =
            "[Desktop Entry]\nType=Application\nName=Files\nName[de]=Dateien\nExec=nautilus\n";
        let entry = parse_desktop_entry(text, "org.gnome.Nautilus").expect("entry");
        assert_eq!(entry.name, "Files");
        assert_eq!(entry.category, "Application");
    }

    #[test]
    fn field_codes_are_removed() {
        assert_eq!(strip_field_codes("app %f %U %i"), "app");
        assert_eq!(strip_field_codes("app --x=%f"), "app --x=%f");
        assert_eq!(strip_field_codes("%c"), "");
    }

    #[test]
    fn a_quoted_argument_stays_one_argument() {
        let (program, args) = split_exec("\"/opt/my app/run\" --flag \"a b\"");
        assert_eq!(program, "/opt/my app/run");
        assert_eq!(args, vec!["--flag", "a b"]);
    }

    #[test]
    fn executable_lookup_uses_the_given_path() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("myapp");
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
        let path_env = dir.path().to_string_lossy().to_string();
        assert!(executable_exists("myapp", &path_env));
        assert!(!executable_exists("other-app", &path_env));
        assert!(executable_exists(&bin.to_string_lossy(), ""));
        assert!(!executable_exists("", &path_env));
    }

    #[test]
    fn discovery_reads_a_directory_tree() {
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("applications");
        let nested = apps.join("extra");
        std::fs::create_dir_all(&nested).unwrap();
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let program = bin_dir.join("present-app");
        std::fs::write(&program, b"#!/bin/sh\n").unwrap();

        let good = String::from(
            "[Desktop Entry]\nType=Application\nName=Present\nExec=present-app %U\nCategories=Game;\n",
        );
        std::fs::write(apps.join("present.desktop"), &good).unwrap();
        std::fs::write(nested.join("present.desktop"), &good).unwrap();
        std::fs::write(
            apps.join("missing.desktop"),
            "[Desktop Entry]\nType=Application\nName=Missing\nExec=not-installed-app\n",
        )
        .unwrap();

        let entries = discover_with_path(std::slice::from_ref(&apps), &bin_dir.to_string_lossy());

        let catalog = AppCatalog::from_entries(entries);
        let present = catalog.find("present").expect("present entry");
        assert_eq!(present.name, "Present");
        assert_eq!(present.category, "Gaming");
        assert!(present.available());
        let missing = catalog.find("missing").expect("missing entry");
        assert!(!missing.available(), "a missing program must not activate");
        // The same app_id found twice is one entry.
        assert_eq!(catalog.len(), 2);
    }

    #[test]
    fn the_shell_only_gets_entries_that_can_start() {
        let catalog = AppCatalog::from_entries(vec![
            CatalogEntry::new("a.one", "One", "System", Some("sh")),
            CatalogEntry::new("b.two", "Two", "System", None),
        ]);
        let shell_entries = catalog.shell_entries();
        assert_eq!(shell_entries.len(), 1);
        assert_eq!(shell_entries[0].app_id, "a.one");
        assert_eq!(catalog.available().len(), 1);
    }

    #[test]
    fn an_unknown_application_is_reported_not_started() {
        let catalog =
            AppCatalog::from_entries(vec![CatalogEntry::new("a.one", "One", "System", None)]);
        match catalog.command("a.one") {
            Err(LaunchError::NoCommand { app_id }) => assert_eq!(app_id, "a.one"),
            other => panic!("expected NoCommand, got {other:?}"),
        }
        assert!(matches!(
            catalog.command("missing"),
            Err(LaunchError::Unknown(_))
        ));
    }

    #[test]
    fn data_directories_follow_the_xdg_variables() {
        let dirs = desktop_dirs_from(|name| match name {
            "XDG_DATA_HOME" => Some("/home/user/.local/share".into()),
            "XDG_DATA_DIRS" => Some("/usr/local/share:/usr/share".into()),
            _ => None,
        });
        assert_eq!(
            dirs[0],
            PathBuf::from("/home/user/.local/share/applications")
        );
        assert_eq!(dirs[2], PathBuf::from("/usr/share/applications"));
        // Without the variables, the standard directories are used.
        let dirs = desktop_dirs_from(|_| None);
        assert_eq!(dirs[1], PathBuf::from("/usr/share/applications"));
    }
}
