//! The launcher: open, search, select and activate.
//!
//! The launcher only offers applications the catalog can actually start. An
//! entry with no command is shown as unavailable and never activates.

use crate::apps::{AppCatalog, CatalogEntry};

/// One row of the launcher list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LauncherItem {
    pub app_id: String,
    pub name: String,
    pub category: String,
    /// True when a desktop entry with a command was found.
    pub available: bool,
}

impl LauncherItem {
    fn from_entry(entry: &CatalogEntry) -> Self {
        Self {
            app_id: entry.app_id.clone(),
            name: entry.name.clone(),
            category: entry.category.clone(),
            available: entry.available(),
        }
    }
}

/// The launcher state machine.
#[derive(Clone, Debug, Default)]
pub struct LauncherState {
    open: bool,
    query: String,
    selected: Option<usize>,
    results: Vec<LauncherItem>,
}

impl LauncherState {
    /// Open the launcher with an empty query and the catalog as it stands.
    pub fn open(&mut self, catalog: &AppCatalog) {
        self.open = true;
        self.query.clear();
        self.refresh(catalog);
        self.selected = if self.results.is_empty() {
            None
        } else {
            Some(0)
        };
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.selected = None;
        self.results.clear();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn results(&self) -> &[LauncherItem] {
        &self.results
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_item(&self) -> Option<&LauncherItem> {
        self.selected.and_then(|i| self.results.get(i))
    }

    /// Move the selection by `delta` items. Returns true when it moved.
    ///
    /// A move past either end stops at that end instead of wrapping, so a held
    /// key cannot run through the whole list in one step.
    pub fn move_selection(&mut self, delta: i32) -> bool {
        if self.results.is_empty() || delta == 0 {
            self.selected = if self.results.is_empty() {
                None
            } else {
                self.selected
            };
            return false;
        }
        let current = self.selected.unwrap_or(0) as i32;
        let next = (current + delta).clamp(0, self.results.len() as i32 - 1);
        if next == current {
            return false;
        }
        self.selected = Some(next as usize);
        true
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.results.len() || self.selected == Some(index) {
            return false;
        }
        self.selected = Some(index);
        true
    }

    /// Add a typed character to the query.
    pub fn type_char(&mut self, c: char, catalog: &AppCatalog) -> bool {
        if !self.open || c.is_control() {
            return false;
        }
        self.query.push(c);
        self.refresh(catalog);
        true
    }

    pub fn backspace(&mut self, catalog: &AppCatalog) -> bool {
        if !self.open || self.query.pop().is_none() {
            return false;
        }
        self.refresh(catalog);
        true
    }

    pub fn clear_query(&mut self, catalog: &AppCatalog) -> bool {
        if !self.open || self.query.is_empty() {
            return false;
        }
        self.query.clear();
        self.refresh(catalog);
        true
    }

    /// The application id to start, if the selected entry can start one.
    pub fn activation_target(&self) -> Option<&str> {
        self.selected_item()
            .filter(|item| item.available)
            .map(|item| item.app_id.as_str())
    }

    /// Recompute the results for the current query and keep the selection
    /// inside the new list.
    fn refresh(&mut self, catalog: &AppCatalog) {
        let query = self.query.trim().to_ascii_lowercase();
        let mut matches: Vec<&CatalogEntry> = catalog
            .entries()
            .iter()
            .filter(|entry| entry.matches(&query))
            .collect();
        // A name that starts with the query ranks above a name that contains it.
        matches.sort_by_key(|entry| {
            let name = entry.name.to_ascii_lowercase();
            let rank = if name.starts_with(&query) { 0 } else { 1 };
            (rank, name, entry.app_id.clone())
        });
        self.results = matches
            .iter()
            .map(|e| LauncherItem::from_entry(e))
            .collect();
        if self.results.is_empty() {
            self.selected = None;
        } else {
            let index = self.selected.unwrap_or(0).min(self.results.len() - 1);
            self.selected = Some(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::CatalogEntry;

    fn catalog() -> AppCatalog {
        AppCatalog::from_entries(vec![
            CatalogEntry::new("org.cmplx.Files", "Files", "System", Some("nautilus")),
            CatalogEntry::new("org.cmplx.Terminal", "Terminal", "System", Some("kgx")),
            CatalogEntry::new(
                "org.cmplx.Appearance",
                "Appearance",
                "Personalisation",
                None,
            ),
            CatalogEntry::new("com.valvesoftware.Steam", "Steam", "Gaming", Some("steam")),
        ])
    }

    #[test]
    fn opening_lists_every_application_in_name_order() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        assert!(launcher.is_open());
        let names: Vec<&str> = launcher.results().iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["Appearance", "Files", "Steam", "Terminal"]);
        assert_eq!(launcher.selected(), Some(0));
    }

    #[test]
    fn typing_filters_the_list_and_resets_the_selection() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        launcher.move_selection(3);
        for c in "ter".chars() {
            assert!(launcher.type_char(c, &catalog()));
        }
        let names: Vec<&str> = launcher.results().iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["Terminal"]);
        assert_eq!(launcher.selected(), Some(0));
        assert_eq!(launcher.query(), "ter");
    }

    #[test]
    fn a_name_prefix_ranks_first() {
        let catalog = AppCatalog::from_entries(vec![
            CatalogEntry::new("a.musical", "Musical", "Media", Some("x")),
            CatalogEntry::new("b.music", "Music", "Media", Some("y")),
        ]);
        let mut launcher = LauncherState::default();
        launcher.open(&catalog);
        for c in "mus".chars() {
            launcher.type_char(c, &catalog);
        }
        assert_eq!(launcher.results()[0].name, "Music");
    }

    #[test]
    fn search_matches_the_category_and_the_id() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        for c in "gaming".chars() {
            launcher.type_char(c, &catalog());
        }
        assert_eq!(launcher.results().len(), 1);
        launcher.clear_query(&catalog());
        for c in "valvesoftware".chars() {
            launcher.type_char(c, &catalog());
        }
        assert_eq!(launcher.results()[0].name, "Steam");
    }

    #[test]
    fn backspace_widens_the_list_again() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        for c in "term".chars() {
            launcher.type_char(c, &catalog());
        }
        assert_eq!(launcher.results().len(), 1);
        assert!(launcher.backspace(&catalog()));
        assert_eq!(launcher.results().len(), 1);
        // "te" is in Terminal and Steam, and also in the System category.
        assert!(launcher.backspace(&catalog()));
        assert_eq!(launcher.results().len(), 3);
    }

    #[test]
    fn an_entry_without_a_command_never_activates() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        for c in "appearance".chars() {
            launcher.type_char(c, &catalog());
        }
        assert_eq!(launcher.results().len(), 1);
        assert!(!launcher.results()[0].available);
        assert_eq!(launcher.activation_target(), None);
    }

    #[test]
    fn the_selected_available_entry_is_the_activation_target() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        for c in "term".chars() {
            launcher.type_char(c, &catalog());
        }
        assert_eq!(launcher.activation_target(), Some("org.cmplx.Terminal"));
    }

    #[test]
    fn arrow_keys_move_by_one_and_by_a_row() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        assert!(launcher.move_selection(1));
        assert_eq!(launcher.selected(), Some(1));
        assert!(launcher.move_selection(2));
        assert_eq!(launcher.selected(), Some(3));
        // Already at the end.
        assert!(!launcher.move_selection(1));
        assert!(launcher.move_selection(-2));
        assert_eq!(launcher.selected(), Some(1));
    }

    #[test]
    fn a_key_that_does_not_move_reports_it() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        assert!(!launcher.move_selection(-1));
        assert!(!launcher.move_selection(0));
    }

    #[test]
    fn closing_clears_the_query_and_the_results() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        launcher.type_char('f', &catalog());
        launcher.close();
        assert!(!launcher.is_open());
        assert_eq!(launcher.query(), "");
        assert!(launcher.results().is_empty());
        assert_eq!(launcher.selected(), None);
        // Typing while closed does nothing.
        assert!(!launcher.type_char('x', &catalog()));
    }

    #[test]
    fn an_empty_catalog_shows_nothing_and_activates_nothing() {
        let mut launcher = LauncherState::default();
        launcher.open(&AppCatalog::empty());
        assert!(launcher.results().is_empty());
        assert_eq!(launcher.selected(), None);
        assert_eq!(launcher.activation_target(), None);
        assert!(!launcher.move_selection(1));
    }

    #[test]
    fn clicking_a_tile_selects_it() {
        let mut launcher = LauncherState::default();
        launcher.open(&catalog());
        assert!(launcher.select(2));
        assert_eq!(
            launcher.selected_item().map(|i| i.name.as_str()),
            Some("Steam")
        );
        assert!(!launcher.select(2));
        assert!(!launcher.select(99));
    }
}
