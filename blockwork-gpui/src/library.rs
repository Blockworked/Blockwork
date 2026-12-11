//! LibraryPanel.qml's rows: search, folders (collapsible) and macros.

use std::collections::HashSet;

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

/// The popup's state while open.
#[derive(Debug, Default)]
pub struct Ui {
    pub query: String,
    pub collapsed: HashSet<String>,
}

fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

/// Top-level macros first, then each folder with its macros.
pub fn rows(entries: &[LibraryEntryDto], query: &str, collapsed: &HashSet<String>) -> Vec<Row> {
    let q = query.trim().to_lowercase();
    let mut hits: Vec<&LibraryEntryDto> = entries
        .iter()
        .filter(|e| {
            q.is_empty()
                || e.name.to_lowercase().contains(&q)
                || e.folder.to_lowercase().contains(&q)
        })
        .collect();
    hits.sort_by(|a, b| by_name(&a.name, &b.name));
    let row = |e: &LibraryEntryDto| Row::Macro {
        id: e.id.clone(),
        name: e.name.clone(),
        nested: !e.folder.is_empty(),
        restricted: e.restricted,
        always_listening: e.has_triggers && e.always_listen,
    };
    let mut out: Vec<Row> = hits
        .iter()
        .filter(|e| e.folder.is_empty())
        .map(|e| row(e))
        .collect();
    let mut folders: Vec<&str> = vec![];
    for e in entries {
        if !e.folder.is_empty() && !folders.contains(&e.folder.as_str()) {
            folders.push(&e.folder);
        }
    }
    folders.sort_by(|a, b| by_name(a, b));
    for folder in folders {
        let inside: Vec<_> = hits.iter().filter(|e| e.folder == folder).collect();
        if inside.is_empty() {
            continue;
        }
        let open = !q.is_empty() || !collapsed.contains(folder);
        out.push(Row::Folder {
            name: folder.into(),
            count: inside.len(),
            open,
        });
        if open {
            out.extend(inside.into_iter().map(|e| row(e)));
        }
    }
    out
}

/// The macro Enter opens: the first one listed.
pub fn first_macro(rows: &[Row]) -> Option<&str> {
    rows.iter().find_map(|r| match r {
        Row::Macro { id, .. } => Some(id.as_str()),
        _ => None,
    })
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
        assert_eq!(first_macro(&rows(&entries, "farm", &collapsed)), Some("c"));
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
