//! LibraryPanel.qml's rows: search, folders (collapsible) and macros.

use std::collections::{HashMap, HashSet};

use blockwork_client::state::LibraryEntryDto;

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Folder {
        name: String,
        count: usize,
        open: bool,
    },
    Macro {
        id: String,
        name: String,
        /// Inside a folder, so indented.
        nested: bool,
        restricted: bool,
        always_listening: bool,
    },
}

impl Row {
    fn macro_id(&self) -> Option<&str> {
        match self {
            Self::Macro { id, .. } => Some(id),
            Self::Folder { .. } => None,
        }
    }
}

/// The popup's state while open.
#[derive(Debug, Default)]
pub struct Ui {
    pub query: String,
    pub scroll: gpui::ScrollHandle,
    pub selected: Option<String>,
    pub previous_focus: Option<gpui::FocusHandle>,
}

impl Ui {
    pub fn search(&mut self, text: &str) {
        if self.query != text {
            text.clone_into(&mut self.query);
            self.selected = None;
            self.scroll.set_offset(Default::default());
        }
    }

    /// Keep the chosen macro through reordering, skipping folder headings.
    pub fn step(&mut self, rows: &[Row], down: bool) {
        let current = self
            .selected
            .as_deref()
            .and_then(|id| rows.iter().position(|r| r.macro_id() == Some(id)));
        let next = if down {
            (current.map_or(0, |i| i + 1)..rows.len()).find(|&i| rows[i].macro_id().is_some())
        } else {
            (0..current.unwrap_or(rows.len()))
                .rev()
                .find(|&i| rows[i].macro_id().is_some())
        };
        if let Some(i) = next.or(current) {
            self.selected = rows[i].macro_id().map(str::to_owned);
            self.scroll.scroll_to_item(i);
        }
    }

    /// Enter defaults to the first visible macro, as in LibraryPanel.
    pub fn target<'a>(&self, rows: &'a [Row]) -> Option<&'a str> {
        let ids = || rows.iter().filter_map(Row::macro_id);
        self.selected
            .as_deref()
            .and_then(|selected| ids().find(|id| *id == selected))
            .or_else(|| ids().next())
    }
}

/// Top-level macros first, then each folder with its macros.
pub fn rows(entries: &[LibraryEntryDto], query: &str, collapsed: &HashSet<String>) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    let mut top = vec![];
    let mut folders = Vec::<(&str, Vec<&LibraryEntryDto>)>::new();
    let mut indices = HashMap::new();
    for e in entries {
        if !q.is_empty()
            && !e.name.to_lowercase().contains(&q)
            && !e.folder.to_lowercase().contains(&q)
        {
            continue;
        }
        if e.folder.is_empty() {
            top.push(e);
        } else {
            let i = *indices.entry(e.folder.as_str()).or_insert_with(|| {
                folders.push((&e.folder, vec![]));
                folders.len() - 1
            });
            folders[i].1.push(e);
        }
    }
    let row = |e: &LibraryEntryDto| Row::Macro {
        id: e.id.clone(),
        name: e.name.clone(),
        nested: !e.folder.is_empty(),
        restricted: e.restricted,
        always_listening: e.has_triggers && e.always_listen,
    };
    top.sort_by_cached_key(|e| e.name.to_lowercase());
    let mut out: Vec<_> = top.into_iter().map(row).collect();
    folders.sort_by_cached_key(|(name, _)| name.to_lowercase());
    for (folder, mut inside) in folders {
        let open = !q.is_empty() || !collapsed.contains(folder);
        out.push(Row::Folder {
            name: folder.into(),
            count: inside.len(),
            open,
        });
        if open {
            inside.sort_by_cached_key(|e| e.name.to_lowercase());
            out.extend(inside.into_iter().map(row));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str, folder: &str) -> LibraryEntryDto {
        LibraryEntryDto {
            id: id.into(),
            name: name.into(),
            folder: folder.into(),
            always_listen: id == "b",
            has_triggers: true,
            restricted: false,
        }
    }

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                Row::Folder { name, count, open } => format!("[{name} {count} {open}]"),
                Row::Macro { name, .. } => name.clone(),
            })
            .collect()
    }

    #[test]
    fn arrows_skip_folders_and_follow_ids_when_the_library_changes() {
        let mut entries = vec![
            entry("a", "Alpha", ""),
            entry("b", "Box", "Work"),
            entry("c", "Colors", "Games"),
        ];
        let mut ui = Ui::default();
        let collapsed = HashSet::from(["Games".to_owned()]);
        let shown = rows(&entries, "", &collapsed);
        assert_eq!(ui.target(&shown), Some("a"));
        ui.step(&shown, true);
        assert_eq!(ui.selected.as_deref(), Some("a"));
        ui.step(&shown, true);
        ui.step(&shown, true);
        assert_eq!(ui.target(&shown), Some("b"));
        entries.push(entry("d", "Art", "Work"));
        let shown = rows(&entries, "", &collapsed);
        assert_eq!(ui.target(&shown), Some("b"));
        ui.step(&shown, false);
        assert_eq!(ui.target(&shown), Some("d"));
        assert_eq!(ui.target(&shown[..2]), Some("a"));
    }

    #[test]
    fn searching_resets_navigation_and_scroll_and_opens_matching_folders() {
        let entries = [entry("a", "Alpha", "Work"), entry("b", "Box", "Games")];
        let mut ui = Ui::default();
        ui.step(&rows(&entries, "", &HashSet::new()), false);
        assert_eq!(ui.selected.as_deref(), Some("a"));
        ui.scroll
            .set_offset(gpui::point(gpui::px(0.), gpui::px(-140.)));
        ui.search(" GAMES ");
        assert!(ui.selected.is_none());
        assert_eq!(ui.scroll.offset().y, gpui::px(0.));
        let shown = rows(&entries, &ui.query, &HashSet::from(["Games".to_owned()]));
        assert_eq!(ui.target(&shown), Some("b"));
        ui.search("zzz");
        let empty = rows(&entries, &ui.query, &HashSet::new());
        ui.step(&empty, false);
        assert_eq!(ui.target(&empty), None);
    }

    #[test]
    fn lists_top_level_macros_then_folders() {
        let entries = [
            entry("a", "zeta", ""),
            entry("b", "Alpha", ""),
            entry("c", "farm", "Work"),
            entry("d", "Build", "work"),
            entry("e", "mine", "Games"),
        ];
        let mut collapsed = HashSet::new();
        assert_eq!(
            names(&rows(&entries, "", &collapsed)),
            [
                "Alpha",
                "zeta",
                "[Games 1 true]",
                "mine",
                "[Work 1 true]",
                "farm",
                "[work 1 true]",
                "Build"
            ]
        );
        collapsed.insert("Games".to_owned());
        let shown = rows(&entries, "", &collapsed);
        assert_eq!(names(&shown)[2..4], ["[Games 1 false]", "[Work 1 true]"]);
        // A search opens every folder and keeps only matches.
        assert_eq!(
            names(&rows(&entries, " MIN", &collapsed)),
            ["[Games 1 true]", "mine"]
        );
        assert_eq!(
            Ui::default().target(&rows(&entries, "farm", &collapsed)),
            Some("c")
        );
        assert!(matches!(
            &shown[0],
            Row::Macro {
                always_listening: true,
                nested: false,
                ..
            }
        ));
    }
}
