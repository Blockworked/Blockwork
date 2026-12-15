//! LibraryPanel.qml's rows: search, folders (collapsible) and macros.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::{Shell, frame};
use blockstitch_gpui::controls::Kit;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, ListAlignment, ListOffset, ListState,
    MouseButton, MouseDownEvent, Render, Role, SharedString, Window, div, list, prelude::*, px,
};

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
    fn height(&self) -> f32 {
        match self {
            Self::Macro { .. } => 38.,
            Self::Folder { .. } => 32.,
        }
    }

    fn same_item(&self, other: &Row) -> bool {
        match (self, other) {
            (Self::Folder { name: a, .. }, Self::Folder { name: b, .. }) => a == b,
            (Self::Macro { id: a, .. }, Self::Macro { id: b, .. }) => a == b,
            _ => false,
        }
    }

    fn macro_id(&self) -> Option<&str> {
        match self {
            Self::Macro { id, .. } => Some(id),
            Self::Folder { .. } => None,
        }
    }
}

/// The popup's state while open.
#[derive(Debug)]
pub struct Ui {
    pub query: String,
    scroll: ListState,
    cache: Rc<Vec<Row>>,
    dirty: bool,
    reset_scroll: bool,
    pub selected: Option<String>,
    pub previous_focus: Option<gpui::FocusHandle>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            query: String::new(),
            scroll: ListState::new(0, ListAlignment::Top, px(38.)),
            cache: Rc::default(),
            dirty: true,
            reset_scroll: true,
            selected: None,
            previous_focus: None,
        }
    }
}

impl Ui {
    pub fn entries_changed(&mut self, old: &[LibraryEntryDto], new: &[LibraryEntryDto]) {
        self.dirty |= old.len() != new.len()
            || old.iter().zip(new).any(|(a, b)| {
                a.id != b.id
                    || a.name != b.name
                    || a.folder != b.folder
                    || a.restricted != b.restricted
                    || a.always_listen != b.always_listen
                    || a.has_triggers != b.has_triggers
            });
    }

    fn visible(
        &mut self,
        entries: &[LibraryEntryDto],
        collapsed: &HashSet<String>,
    ) -> Rc<Vec<Row>> {
        if self.dirty {
            let next = rows(entries, &self.query, collapsed);
            let top = self.scroll.logical_scroll_top();
            // Give unmeasured rows a size so jumping to a distant match works on first open.
            self.scroll.reset_with_uniform_height(next.len(), px(38.));
            if !self.reset_scroll
                && let Some(first) = self.cache.get(top.item_ix)
            {
                let index = next
                    .iter()
                    .position(|row| row.same_item(first))
                    .unwrap_or(top.item_ix);
                self.scroll.scroll_to(ListOffset {
                    item_ix: index,
                    ..top
                });
            }
            if let Some(id) = &self.selected
                && !next.iter().any(|r| r.macro_id() == Some(id))
            {
                self.selected = None;
            }
            self.cache = Rc::new(next);
            self.reset_scroll = false;
            self.dirty = false;
        }
        self.cache.clone()
    }

    fn toggle(&mut self, name: &str, collapsed: &mut HashSet<String>) {
        // Search temporarily expands matching folders without changing their saved state.
        if !self.query.trim().is_empty() {
            return;
        }
        if !collapsed.remove(name) {
            collapsed.insert(name.to_owned());
        }
        self.dirty = true;
        self.selected = None;
    }

    pub fn search(&mut self, text: &str) {
        if self.query != text {
            text.clone_into(&mut self.query);
            self.selected = None;
            self.dirty = true;
            self.reset_scroll = true;
        }
    }

    /// Keep the chosen macro through reordering, skipping folder headings.
    pub fn navigate(&mut self, rows: &[Row], key: &str) {
        let down = matches!(key, "down" | "pagedown");
        let current = self
            .selected
            .as_deref()
            .and_then(|id| rows.iter().position(|r| r.macro_id() == Some(id)));
        let distance = if key.starts_with("page") {
            f32::from(self.scroll.viewport_bounds().size.height)
        } else {
            0.
        };
        if let Some(i) = destination(rows, current, down, distance) {
            self.selected = rows[i].macro_id().map(str::to_owned);
            let top = self.scroll.logical_scroll_top();
            let height = f32::from(self.scroll.viewport_bounds().size.height);
            if let Some(offset) = reveal(rows, i, top, height) {
                self.scroll.scroll_to(offset);
            }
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

// GPUI clears unmeasured height hints on first layout and resize. Walk at
// most one viewport back from the selected row, including folder headings.
fn reveal(rows: &[Row], index: usize, top: ListOffset, height: f32) -> Option<ListOffset> {
    if index <= top.item_ix || height <= rows[index].height() {
        return Some(ListOffset {
            item_ix: index,
            offset_in_item: px(0.),
        });
    }
    let mut start = index;
    let mut total = rows[index].height();
    while total < height && start > top.item_ix {
        start -= 1;
        total += rows[start].height();
    }
    let offset = px(total - height);
    if start == top.item_ix && offset <= top.offset_in_item {
        return None;
    }
    Some(ListOffset {
        item_ix: start,
        offset_in_item: offset,
    })
}

fn destination(rows: &[Row], current: Option<usize>, down: bool, distance: f32) -> Option<usize> {
    let mut next = current;
    let mut covered = 0.;
    let mut cursor = current.map_or(if down { 0 } else { rows.len() }, |i| i + usize::from(down));
    loop {
        let i = if down {
            cursor
        } else if cursor > 0 {
            cursor - 1
        } else {
            break;
        };
        let Some(row) = rows.get(i) else { break };
        covered += row.height();
        if row.macro_id().is_some() {
            next = Some(i);
            if covered >= distance {
                break;
            }
        }
        cursor = if down { i + 1 } else { i };
    }
    next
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

struct StatusTip {
    kit: Rc<Kit>,
    text: String,
}

impl Render for StatusTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(320.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(self.kit.c("panelRaised"))
            .border_1()
            .border_color(self.kit.c("border"))
            .shadow_sm()
            .text_size(px(12.))
            .font_family(blockstitch_gpui::FONT_FAMILY)
            .text_color(self.kit.c("text"))
            .child(self.text.clone())
    }
}

impl Shell {
    pub(super) fn library_rows(&mut self) -> Rc<Vec<Row>> {
        let (Some(state), Some(ui)) = (&self.state, &mut self.library) else {
            return Rc::default();
        };
        ui.visible(&state.library, &self.collapsed_folders)
    }

    pub(super) fn macro_library_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.library_rows();
        let container = div()
            .id("library-list")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col();
        if rows.is_empty() {
            let empty = self.state.as_ref().is_none_or(|s| s.library.is_empty());
            return container
                .items_center()
                .justify_center()
                .child(div().text_color(self.kit.c("textDim")).child(self.tr(
                    "LibraryPanel",
                    if empty {
                        "No macros yet"
                    } else {
                        "No macros match"
                    },
                )))
                .into_any_element();
        }
        let scroll = self.library.as_ref().expect("open library").scroll.clone();
        container
            .child(
                list(
                    scroll,
                    cx.processor(move |shell, i: usize, _, cx| shell.library_row(&rows[i], cx)),
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn library_row(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let kit = &self.kit;
        let t = |s| self.tr("LibraryPanel", s);
        let (name, action, menu_key, key, indent) = match row {
            Row::Folder { name, .. } => (
                name.clone(),
                format!("folder_more:{name}"),
                format!("bundle_folder:{name}"),
                name,
                10.,
            ),
            Row::Macro {
                id, name, nested, ..
            } => (
                if name.is_empty() {
                    t("Untitled")
                } else {
                    name.clone()
                },
                format!("more:{id}"),
                format!("open:{id}"),
                id,
                if *nested { 28. } else { 10. },
            ),
        };
        let folder = matches!(row, Row::Folder { .. });
        let group: SharedString = format!("library:{action}").into();
        let current = !folder && self.record["id"].as_str() == Some(key);
        let selected = self.library.as_ref().and_then(|ui| ui.selected.as_deref());
        let highlighted = !folder && selected.map_or(current, |id| id == key);
        let menu_open = self
            .menu
            .as_ref()
            .is_some_and(|menu| menu.actions.contains(&menu_key));
        let mut line = div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(indent))
            .pr(px(6.))
            .rounded(px(6.))
            .when(highlighted, |d| d.bg(kit.c("selection")))
            .when(!highlighted, |d| d.hover(|s| s.bg(kit.c("panelRaised"))));
        if let Row::Folder { open, .. } = row {
            line = line
                .child(frame::icon(
                    kit,
                    if *open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    "textDim",
                ))
                .child(frame::icon(kit, "folder", 15., "warning"));
        }
        line = line.child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(folder || current, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(name.clone()),
        );
        let status = |id: &'static str, label| {
            let kit = kit.clone();
            let text = t(label);
            div()
                .id(id)
                .flex_none()
                .aria_label(text.clone())
                .tooltip(move |_, cx| {
                    cx.new(|_| StatusTip {
                        kit: kit.clone(),
                        text: text.clone(),
                    })
                    .into()
                })
        };
        match row {
            Row::Folder { count, .. } => {
                line = line.child(
                    div()
                        .text_size(px(11.))
                        .text_color(kit.c("textDim"))
                        .child(count.to_string()),
                );
            }
            Row::Macro {
                restricted,
                always_listening,
                ..
            } => {
                if self.running.contains(key) {
                    line = line.child(
                        status("running", "Running")
                            .size(px(8.))
                            .rounded(px(4.))
                            .bg(kit.c("running")),
                    );
                }
                if *restricted {
                    line = line.child(
                        status(
                            "restricted",
                            "Asks before risky actions (see its Macro settings)",
                        )
                        .child(frame::icon(kit, "lock", 14., "textDim")),
                    );
                }
                if *always_listening {
                    line = line.child(
                        status(
                            "listening",
                            "Listens for its triggers even when it isn't open",
                        )
                        .text_size(px(11.))
                        .text_color(kit.c("accent"))
                        .child(t("Always listening")),
                    );
                }
            }
        }
        let more = div()
            .id("more")
            .role(Role::Button)
            .aria_label(format!("{}: {name}", t("More actions")))
            .flex_none()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .hover(|s| s.bg(kit.c("hover")))
            .child(frame::icon(kit, "ellipsis", 16., "text"))
            .when(!menu_open, |d| {
                d.invisible().group_hover(group.clone(), |s| s.visible())
            })
            .on_click(cx.listener(move |shell, _, window, cx| {
                cx.stop_propagation();
                shell.library_action(&action, window, cx);
            }));
        let target = key.clone();
        let menu_target = target.clone();
        div()
            .id(group.clone())
            .group(group)
            .role(Role::Button)
            .aria_label(name)
            .h(px(row.height()))
            .w_full()
            .flex_none()
            .px(px(6.))
            .cursor(CursorStyle::PointingHand)
            .child(line.child(more))
            .on_click(cx.listener(move |shell, _, _, cx| {
                if folder {
                    if let Some(ui) = &mut shell.library {
                        ui.toggle(&target, &mut shell.collapsed_folders);
                        cx.notify();
                    }
                } else {
                    shell.open_macro(&target, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, e: &MouseDownEvent, window, cx| {
                    if folder {
                        shell.folder_menu(menu_target.clone(), e.position, window, cx);
                    } else {
                        shell.row_menu(menu_target.clone(), e.position, window, cx);
                    }
                    cx.notify();
                }),
            )
            .into_any_element()
    }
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
        ui.navigate(&shown, "down");
        assert_eq!(ui.selected.as_deref(), Some("a"));
        ui.navigate(&shown, "down");
        ui.navigate(&shown, "down");
        assert_eq!(ui.target(&shown), Some("b"));
        entries.push(entry("d", "Art", "Work"));
        let shown = rows(&entries, "", &collapsed);
        assert_eq!(ui.target(&shown), Some("b"));
        ui.navigate(&shown, "up");
        assert_eq!(ui.target(&shown), Some("d"));
        assert_eq!(ui.target(&shown[..2]), Some("a"));
    }

    #[test]
    fn searching_resets_navigation_and_scroll_and_opens_matching_folders() {
        let entries = [entry("a", "Alpha", "Work"), entry("b", "Box", "Games")];
        let mut ui = Ui::default();
        let all = ui.visible(&entries, &HashSet::new());
        ui.navigate(&all, "up");
        assert_eq!(ui.selected.as_deref(), Some("a"));
        ui.scroll.scroll_to(ListOffset {
            item_ix: 2,
            offset_in_item: px(3.),
        });
        ui.search(" GAMES ");
        assert!(ui.selected.is_none());
        let shown = ui.visible(&entries, &HashSet::from(["Games".to_owned()]));
        assert_eq!(ui.scroll.logical_scroll_top().item_ix, 0);
        assert_eq!(ui.scroll.logical_scroll_top().offset_in_item, px(0.));
        assert_eq!(ui.target(&shown), Some("b"));
        ui.search("zzz");
        let empty = rows(&entries, &ui.query, &HashSet::new());
        ui.navigate(&empty, "down");
        assert_eq!(ui.target(&empty), None);
    }

    #[test]
    fn reveal_uses_real_folder_heights_even_before_offscreen_rows_are_measured() {
        let entries = [
            entry("a", "A", ""),
            entry("b", "B", "Work"),
            entry("c", "C", "Work"),
            entry("d", "D", "Work"),
        ];
        let rows = rows(&entries, "", &HashSet::new());
        let top = ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        };
        assert!(reveal(&rows, 2, top, 110.).is_none());
        let bottom = reveal(&rows, 4, top, 130.).unwrap();
        assert_eq!(bottom.item_ix, 1);
        assert_eq!(bottom.offset_in_item, px(16.));
        assert!(reveal(&rows, 3, bottom, 130.).is_none());
        assert_eq!(reveal(&rows, 0, bottom, 130.).unwrap().item_ix, 0);
    }

    #[test]
    fn page_navigation_counts_folder_heights_but_only_selects_macros() {
        let entries = [
            entry("a", "Alpha", ""),
            entry("b", "Beta", "Work"),
            entry("c", "Gamma", "Work"),
            entry("d", "Delta", "Zebra"),
        ];
        let rows = rows(&entries, "", &HashSet::new());
        assert_eq!(destination(&rows, Some(0), true, 70.), Some(2));
        assert_eq!(destination(&rows, Some(0), true, 71.), Some(3));
        assert_eq!(destination(&rows, Some(5), false, 70.), Some(3));
        assert_eq!(destination(&rows, Some(3), false, 51.), Some(0));
        assert_eq!(destination(&rows, Some(0), false, 300.), Some(0));
        assert_eq!(destination(&rows, Some(5), true, 300.), Some(5));
        assert_eq!(destination(&rows[1..2], None, true, 300.), None);
    }

    #[test]
    fn large_library_keeps_the_same_rows_until_its_entries_change() {
        let mut ui = Ui::default();
        let entries: Vec<_> = (0..1024)
            .map(|n| entry(&n.to_string(), &format!("Test {n:04}"), ""))
            .collect();
        let collapsed = HashSet::new();
        let initial = ui.visible(&entries, &collapsed);
        assert_eq!(ui.scroll.item_count(), 1024);
        ui.navigate(&initial, "up");
        assert_eq!(ui.selected.as_deref(), Some("1023"));
        for _ in 0..120 {
            let shown = ui.visible(&entries, &collapsed);
            assert!(Rc::ptr_eq(&initial, &shown));
        }
        let mut updated = entries.clone();
        ui.entries_changed(&entries, &updated);
        assert!(Rc::ptr_eq(&initial, &ui.visible(&updated, &collapsed)));
        updated[0].restricted = true;
        updated[0].always_listen = true;
        ui.entries_changed(&entries, &updated);
        let revised = ui.visible(&updated, &collapsed);
        assert!(matches!(
            revised[0],
            Row::Macro {
                restricted: true,
                always_listening: true,
                ..
            }
        ));
        assert_eq!(ui.target(&revised), Some("1023"));
        ui.entries_changed(&updated, &updated[..1023]);
        let removed = ui.visible(&updated[..1023], &collapsed);
        assert!(ui.selected.is_none());
        assert_eq!(ui.target(&removed), Some("0"));
    }

    #[test]
    fn folder_collapse_survives_search_and_refresh_tracks_the_first_visible_id() {
        let mut entries = vec![
            entry("a", "Alpha", ""),
            entry("b", "Beta", "Work"),
            entry("c", "Gamma", "Work"),
        ];
        let mut ui = Ui::default();
        let mut collapsed = HashSet::new();
        ui.toggle("Work", &mut collapsed);
        assert_eq!(ui.visible(&entries, &collapsed).len(), 2);
        ui.search("work");
        let matches = ui.visible(&entries, &collapsed);
        assert_eq!(matches.len(), 3);
        ui.toggle("Work", &mut collapsed);
        ui.search("");
        assert_eq!(ui.visible(&entries, &collapsed).len(), 2);
        ui.toggle("Work", &mut collapsed);
        let all = ui.visible(&entries, &collapsed);
        assert_eq!(all.len(), 4);
        ui.scroll.scroll_to(ListOffset {
            item_ix: 2,
            offset_in_item: px(4.),
        });
        let old = entries.clone();
        entries.push(entry("d", "Aardvark", ""));
        ui.entries_changed(&old, &entries);
        let all = ui.visible(&entries, &collapsed);
        let anchor = ui.scroll.logical_scroll_top();
        assert_eq!(anchor.offset_in_item, px(4.));
        assert_eq!(all[anchor.item_ix].macro_id(), Some("b"));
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
