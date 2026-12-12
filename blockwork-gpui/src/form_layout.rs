//! Where a macro form's parts go, as MacroFormLayout.qml's GridLayout and
//! MacroFormControl.qml's implicit sizes place them. Pure maths over a
//! text measurer, so the prompt and the window designer can share it.

use crate::prompt_form::{Form, Node, percent, pixels, weight};

/// Gaps between a layout's parts.
pub const SPACING: f64 = 10.0;
pub const TAB_BAR: f64 = 40.0;
pub const LIST_ROW: f64 = 34.0;
pub const LIST_ROW_TALL: f64 = 48.0;
pub const TABLE_ROW: f64 = 30.0;
pub const SPLIT_HANDLE: f64 = 6.0;
pub const SLIDER: f64 = 40.0;
/// LucideIcon's implicit size, what a RowLayout gives it whatever its width.
pub const ICON: f64 = 18.0;

/// Text and control sizes the layout needs.
pub trait Metrics {
    /// A Text's natural width and one-line height.
    fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64);
    /// A word-wrapped Text's height at `width`.
    fn wrapped(&self, text: &str, size: f64, weight: u16, width: f64) -> f64;
    fn button(&self, text: &str, icon: &str) -> (f64, f64);
    fn check(&self, text: &str) -> (f64, f64);
    fn field(&self) -> (f64, f64);
    fn combo(&self, options: &[String]) -> (f64, f64);
}

/// A part's box inside its layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    /// Index into the nodes given to [`arrange`].
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Report text sizes and weights by kind.
pub fn text_style(kind: &str) -> (f64, u16) {
    match kind {
        // QML sets bold, then `font.weight: Font.Normal` wins.
        "heading" => (22.0, 400),
        "subheading" => (16.0, 600),
        "caption" => (12.0, 400),
        _ => (14.0, 400),
    }
}

/// Parts as wide as their content unless their size says otherwise.
pub fn content_width(kind: &str) -> bool {
    matches!(kind, "button" | "check" | "icon")
}

pub fn is_layout(kind: &str) -> bool {
    matches!(kind, "row" | "column" | "grid" | "group")
}

/// Field kinds whose control takes the spare height.
pub fn tall(kind: &str) -> bool {
    matches!(kind, "multiline" | "list" | "table" | "table-input")
}

/// The grid's column count for a layout part.
pub fn columns(form: &Form, node: &Node) -> usize {
    match node.kind.as_str() {
        "row" => node
            .children
            .iter()
            .filter(|c| form.visible(c))
            .count()
            .max(1),
        "grid" => node.columns.filter(|&c| c > 0).unwrap_or(2) as usize,
        _ => 1,
    }
}

/// The children a part lays out as its body.
pub fn framed(node: &Node) -> bool {
    node.style == "card" || node.style == "panel"
}

/// Height of a layout part's caption row at `width`, 0 when it has none.
pub fn layout_header(form: &Form, node: &Node, m: &dyn Metrics, width: f64) -> f64 {
    let caption = form.label(node);
    let icon = form.text(node, "icon");
    if caption.is_empty() && icon.is_empty() {
        return 0.0;
    }
    let weight = if node.kind == "group" { 700 } else { 400 };
    let text_w = (width - if icon.is_empty() { 0.0 } else { ICON + 6.0 }).max(0.0);
    let text = if caption.is_empty() {
        0.0
    } else {
        m.wrapped(&caption, 13.0, weight, text_w)
    };
    text.max(if icon.is_empty() { 0.0 } else { ICON })
}

/// Height of a field's caption row at `width`, 0 when it has none.
pub fn field_header(form: &Form, node: &Node, m: &dyn Metrics, width: f64) -> f64 {
    let caption = form.label(node);
    let icon = form.text(node, "icon");
    if node.kind == "progress" || (caption.is_empty() && icon.is_empty()) {
        return 0.0;
    }
    let text_w = (width - if icon.is_empty() { 0.0 } else { ICON + 6.0 }).max(0.0);
    let text = if caption.is_empty() {
        m.text("", 13.0, 400).1
    } else {
        m.wrapped(&caption, 13.0, 400, text_w)
    };
    text.max(if icon.is_empty() { 0.0 } else { ICON })
}

fn table_height(m: &dyn Metrics, rows: usize) -> f64 {
    let header = m.text("Hg", 13.0, 700).1;
    header + 4.0 + (rows.saturating_sub(1) as f64 * TABLE_ROW).min(280.0)
}

/// A field's control height, before any spare height.
pub fn field_control_height(form: &Form, node: &Node, m: &dyn Metrics) -> f64 {
    use crate::prompt_form::{chart_numbers, image_data, list_items, table_rows, value_rows};
    match node.kind.as_str() {
        "text" => m.field().1,
        "choice" => m.combo(&form.options(node)).1,
        "slider" => SLIDER,
        "progress" => m.text("Hg", 13.0, 400).1 + 6.0 + 8.0,
        "table" => table_height(m, value_rows(&form.value(node)).len()),
        "table-input" => table_height(m, table_rows(&form.text(node, "data")).len()),
        "chart" => {
            if chart_numbers(&form.value(node)).is_empty() {
                0.0
            } else {
                110.0
            }
        }
        "list" => {
            let items = list_items(&form.text(node, "data"));
            (items.len() as f64 * LIST_ROW).min(280.0)
        }
        "multiline" => 110.0,
        "file" | "folder" => m.field().1.max(m.button("Browse\u{2026}", "").1),
        "image" => {
            if image_data(&form.value(node)).is_some() {
                150.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// A part's implicit width.
pub fn implicit_width(form: &Form, node: &Node, m: &dyn Metrics) -> f64 {
    let caption = form.label(node);
    let icon = form.text(node, "icon");
    let icon_w = |size: f64, gap: f64| if icon.is_empty() { 0.0 } else { size + gap };
    match node.kind.as_str() {
        k if is_layout(k) => {
            let head = if caption.is_empty() {
                0.0
            } else {
                m.text(&caption, 13.0, 400).0
            } + icon_w(ICON, 6.0);
            let nodes: Vec<&Node> = node.children.iter().collect();
            let body = grid_implicit_width(form, &nodes, columns(form, node), m)
                + if framed(node) { 20.0 } else { 0.0 };
            head.max(body)
        }
        "scroll" | "split" => {
            let nodes: Vec<&Node> = node.children.iter().collect();
            grid_implicit_width(form, &nodes, 1, m)
        }
        "tabs" => 0.0,
        "spacer" | "divider" => 0.0,
        "button" => m.button(&caption, &icon).0,
        "check" => m.check(&caption).0,
        "icon" => 20.0,
        "note" | "heading" | "subheading" | "body" | "caption" => {
            let (size, weight) = text_style(&node.kind);
            m.text(&caption, size, weight).0 + icon_w(ICON, 8.0)
        }
        _ => {
            let head = if node.kind == "progress" {
                0.0
            } else {
                m.text(&caption, 13.0, 400).0 + icon_w(ICON, 6.0)
            };
            let control = match node.kind.as_str() {
                "text" => m.field().0,
                "choice" => m.combo(&form.options(node)).0,
                "slider" => 200.0,
                "progress" => 116.0,
                "file" | "folder" => m.field().0 + 5.0 + m.button("Browse\u{2026}", "").0,
                "multiline" => m.field().0,
                _ => 0.0,
            };
            head.max(control)
        }
    }
}

/// A part's implicit height when it is `width` wide.
pub fn implicit_height(form: &Form, node: &Node, m: &dyn Metrics, width: f64) -> f64 {
    let caption = form.label(node);
    let icon = form.text(node, "icon");
    match node.kind.as_str() {
        k if is_layout(k) => {
            let head = layout_header(form, node, m, width);
            let inset = if framed(node) { 20.0 } else { 0.0 };
            let nodes: Vec<&Node> = node.children.iter().collect();
            let body = arrange(
                form,
                &nodes,
                columns(form, node),
                m,
                (width - inset).max(0.0),
                None,
                0.0,
            )
            .1;
            if head > 0.0 {
                head + 8.0 + body + inset
            } else {
                body + inset
            }
        }
        "split" => 260.0,
        "scroll" => {
            let nodes: Vec<&Node> = node.children.iter().collect();
            arrange(form, &nodes, 1, m, width, None, 0.0).1.min(280.0)
        }
        "tabs" => {
            let page = current_tab(form, node)
                .map(|i| tab_page_nodes(form, node, i))
                .unwrap_or_default();
            TAB_BAR + SPACING + arrange(form, &page, 1, m, width, None, 0.0).1
        }
        "spacer" => 12.0,
        "button" => m.button(&caption, &icon).1,
        "check" => m.check(&caption).1,
        "icon" => 20.0,
        "divider" => 1.0,
        "note" | "heading" | "subheading" | "body" | "caption" => {
            let (size, weight) = text_style(&node.kind);
            let icon_size = if node.kind == "heading" { 20.0 } else { 15.0 };
            let text_w = (width
                - if icon.is_empty() {
                    0.0
                } else {
                    icon_size + 8.0
                })
            .max(0.0);
            let text = if caption.is_empty() {
                m.text("", size, weight).1
            } else {
                m.wrapped(&caption, size, weight, text_w)
            };
            text.max(if icon.is_empty() { 0.0 } else { ICON })
        }
        _ => {
            let head = field_header(form, node, m, width);
            let control = field_control_height(form, node, m);
            if head > 0.0 {
                head + 5.0 + control
            } else {
                control
            }
        }
    }
}

/// A tabs part's current page as a child index: the chosen one while it
/// shows, else the first shown.
/// Where a tabs part keeps its page: its ID, else its path in the form
/// ("0.2"), so parts without an ID each keep their own.
pub fn tab_key(form: &Form, node: &Node) -> String {
    if !node.id.is_empty() {
        return node.id.clone();
    }
    fn find(nodes: &[Node], target: &Node, path: &mut Vec<usize>) -> bool {
        for (i, n) in nodes.iter().enumerate() {
            path.push(i);
            if std::ptr::eq(n, target) || find(&n.children, target, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = vec![];
    if !find(&form.request.controls, node, &mut path) {
        return String::new();
    }
    path.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

pub fn current_tab(form: &Form, node: &Node) -> Option<usize> {
    let shown = |i: &usize| node.children.get(*i).is_some_and(|c| form.visible(c));
    form.tabs
        .get(&tab_key(form, node))
        .copied()
        .filter(shown)
        .or_else(|| (0..node.children.len()).find(shown))
}

/// What a tab page (a child index) shows: a group's children, else the page.
pub fn tab_page_nodes<'a>(form: &Form, node: &'a Node, index: usize) -> Vec<&'a Node> {
    match node.children.get(index).filter(|c| form.visible(c)) {
        Some(page) if page.kind == "group" => page.children.iter().collect(),
        Some(page) => vec![page],
        None => vec![],
    }
}

fn grid_implicit_width(form: &Form, nodes: &[&Node], columns: usize, m: &dyn Metrics) -> f64 {
    let visible: Vec<&&Node> = nodes.iter().filter(|n| form.visible(n)).collect();
    let mut widths = vec![0.0f64; columns.max(1)];
    for (i, node) in visible.iter().enumerate() {
        let axes = form.axes(node);
        let w = if pixels(&axes.w) >= 0.0 {
            pixels(&axes.w)
        } else {
            implicit_width(form, node, m)
        };
        let c = i % widths.len();
        widths[c] = widths[c].max(w);
    }
    let used = visible.len().min(widths.len());
    widths.iter().take(used).sum::<f64>() + SPACING * used.saturating_sub(1) as f64
}

/// One track (column or row) of a grid: preferred size, whether it fills, its cap.
#[derive(Debug, Clone, Copy)]
struct Track {
    pref: f64,
    fill: bool,
    max: f64,
}

/// Sizes tracks into `avail`: filling tracks share spare room in proportion
/// to their preferred sizes, as Qt Quick Layouts do (all of them when none
/// fills); tight room shrinks them.
fn distribute(tracks: &[Track], avail: f64, spacing: f64) -> Vec<f64> {
    let n = tracks.len();
    if n == 0 {
        return vec![];
    }
    let room = (avail - spacing * (n - 1) as f64).max(0.0);
    let mut sizes: Vec<f64> = tracks.iter().map(|t| t.pref.min(t.max)).collect();
    let used: f64 = sizes.iter().sum();
    if used > room {
        let fill: f64 = (0..n).filter(|&i| tracks[i].fill).map(|i| sizes[i]).sum();
        let over = used - room;
        if fill >= over && fill > 0.0 {
            for i in (0..n).filter(|&i| tracks[i].fill) {
                sizes[i] -= over * sizes[i] / fill;
            }
        } else {
            let scale = if used > 0.0 { room / used } else { 0.0 };
            sizes.iter_mut().for_each(|s| *s *= scale);
        }
        return sizes;
    }
    let mut spare = room - used;
    // With nothing to fill, Qt grows every track (their parts stay put).
    let any_fill = tracks.iter().any(|t| t.fill);
    let tracks: Vec<Track> = tracks
        .iter()
        .map(|t| Track {
            fill: t.fill || !any_fill,
            max: if any_fill { t.max } else { f64::INFINITY },
            ..*t
        })
        .collect();
    let mut open: Vec<usize> = (0..n).filter(|&i| tracks[i].fill).collect();
    while spare > 0.01 && !open.is_empty() {
        let total: f64 = open.iter().map(|&i| tracks[i].pref.max(0.0)).sum();
        let share = |i: usize| {
            if total > 0.0 {
                tracks[i].pref.max(0.0) / total
            } else {
                1.0 / open.len() as f64
            }
        };
        let mut given = 0.0;
        let mut capped = vec![];
        for &i in &open {
            let want = spare * share(i);
            let room_left = tracks[i].max - sizes[i];
            let add = want.min(room_left);
            sizes[i] += add;
            given += add;
            if add < want {
                capped.push(i);
            }
        }
        spare -= given;
        if capped.is_empty() {
            break;
        }
        open.retain(|i| !capped.contains(i));
    }
    sizes
}

/// Places `nodes` in a grid `columns` wide within `width`. With `height`,
/// filling rows share the spare height; `height_base` is what percent and
/// weighted heights measure. Returns the cells and the grid's height.
pub fn arrange(
    form: &Form,
    nodes: &[&Node],
    columns: usize,
    m: &dyn Metrics,
    width: f64,
    height: Option<f64>,
    height_base: f64,
) -> (Vec<Cell>, f64) {
    let columns = columns.max(1);
    let all_axes: Vec<_> = nodes.iter().map(|n| form.axes(n)).collect();
    let w_total: f64 = all_axes
        .iter()
        .map(|a| weight(&a.w))
        .filter(|&w| w > 0.0)
        .sum();
    let h_total: f64 = all_axes
        .iter()
        .map(|a| weight(&a.h))
        .filter(|&w| w > 0.0)
        .sum();
    let visible: Vec<usize> = (0..nodes.len())
        .filter(|&i| form.visible(nodes[i]))
        .collect();
    if visible.is_empty() {
        return (vec![], 0.0);
    }
    struct Item {
        index: usize,
        pref_w: f64,
        max_w: f64,
        fill_w: bool,
        fill_h: bool,
    }
    let items: Vec<Item> = visible
        .iter()
        .map(|&i| {
            let a = &all_axes[i];
            let (p, px_, wt) = (percent(&a.w), pixels(&a.w), weight(&a.w));
            let pref_w = if px_ >= 0.0 {
                px_
            } else if p >= 0.0 {
                width * p / 100.0
            } else if wt > 0.0 && w_total > 0.0 {
                width * wt / w_total
            } else {
                implicit_width(form, nodes[i], m)
            };
            let fill_w = a.w == "fill"
                || p >= 0.0
                || wt > 0.0
                || (a.w.is_empty() && !content_width(&nodes[i].kind));
            let fill_h = a.h == "fill"
                || percent(&a.h) >= 0.0
                || weight(&a.h) > 0.0
                || (a.h.is_empty() && nodes[i].kind == "scroll");
            Item {
                index: i,
                pref_w,
                max_w: if p >= 0.0 {
                    width * p / 100.0
                } else {
                    f64::INFINITY
                },
                fill_w,
                fill_h,
            }
        })
        .collect();
    let used_columns = columns.min(items.len());
    let col_tracks: Vec<Track> = (0..used_columns)
        .map(|c| {
            let in_col = items.iter().skip(c).step_by(columns);
            let mut t = Track {
                pref: 0.0,
                fill: false,
                max: 0.0,
            };
            for it in in_col {
                t.pref = t.pref.max(it.pref_w);
                t.fill |= it.fill_w;
                t.max = t.max.max(if it.fill_w { it.max_w } else { it.pref_w });
            }
            t
        })
        .collect();
    let col_w = distribute(&col_tracks, width, SPACING);
    let mut col_x = vec![0.0; used_columns];
    for c in 1..used_columns {
        col_x[c] = col_x[c - 1] + col_w[c - 1] + SPACING;
    }
    // Widths, then preferred heights at those widths.
    let mut cells: Vec<(f64, f64, f64, f64, bool)> = vec![]; // x, w, pref_h, max_h, fill_h
    for (k, it) in items.iter().enumerate() {
        let c = k % columns;
        let w = if it.fill_w {
            col_w[c].min(it.max_w)
        } else {
            it.pref_w.min(col_w[c])
        };
        let a = &all_axes[it.index];
        let (p, px_, wt) = (percent(&a.h), pixels(&a.h), weight(&a.h));
        let pref_h = if px_ >= 0.0 {
            px_
        } else if p >= 0.0 {
            height_base * p / 100.0
        } else if wt > 0.0 && h_total > 0.0 {
            height_base * wt / h_total
        } else {
            implicit_height(form, nodes[it.index], m, w)
        };
        let max_h = if p >= 0.0 {
            height_base * p / 100.0
        } else {
            f64::INFINITY
        };
        cells.push((col_x[c], w, pref_h, max_h, it.fill_h));
    }
    let rows = items.len().div_ceil(columns);
    let row_tracks: Vec<Track> = (0..rows)
        .map(|r| {
            let mut t = Track {
                pref: 0.0,
                fill: false,
                max: 0.0,
            };
            for cell in cells.iter().skip(r * columns).take(columns) {
                t.pref = t.pref.max(cell.2.min(cell.3));
                t.fill |= cell.4;
                t.max = t.max.max(if cell.4 { cell.3 } else { cell.2 });
            }
            t
        })
        .collect();
    let implicit: f64 =
        row_tracks.iter().map(|t| t.pref).sum::<f64>() + SPACING * (rows - 1) as f64;
    let row_h = match height {
        Some(h) if h > implicit => distribute(&row_tracks, h, SPACING),
        _ => row_tracks.iter().map(|t| t.pref).collect(),
    };
    let mut y = 0.0;
    let mut out = vec![];
    for r in 0..rows {
        for (k, cell) in cells.iter().enumerate().skip(r * columns).take(columns) {
            let h = if cell.4 {
                row_h[r].min(cell.3)
            } else {
                cell.2.min(row_h[r])
            };
            out.push(Cell {
                index: items[k].index,
                x: cell.0,
                y,
                w: cell.1,
                h,
            });
        }
        y += row_h[r] + SPACING;
    }
    (out, implicit.max(y - SPACING))
}

/// Whether any top-level part asks for height (`hasFillHeight`).
pub fn has_fill_height(form: &Form, nodes: &[&Node]) -> bool {
    nodes.iter().any(|n| {
        let a = form.axes(n);
        a.h == "fill" || percent(&a.h) >= 0.0 || weight(&a.h) > 0.0
    })
}

/// Pane widths of a split part `width` wide; one pane takes what is left.
pub fn split_widths(form: &Form, node: &Node, m: &dyn Metrics, width: f64) -> Vec<f64> {
    let panes = &node.children;
    if panes.is_empty() {
        return vec![];
    }
    let total: f64 = panes
        .iter()
        .map(|c| weight(&form.axes(c).w))
        .filter(|&w| w > 0.0)
        .sum();
    let fills: Vec<bool> = panes
        .iter()
        .map(|c| {
            let a = form.axes(c);
            a.w == "fill" || percent(&a.w) >= 0.0 || weight(&a.w) > 0.0 || a.w.is_empty()
        })
        .collect();
    let fill = fills.iter().position(|&f| f).unwrap_or(panes.len() - 1);
    let mut widths: Vec<f64> = panes
        .iter()
        .map(|c| {
            let a = form.axes(c);
            let (p, px_, wt) = (percent(&a.w), pixels(&a.w), weight(&a.w));
            if px_ >= 0.0 {
                px_
            } else if p >= 0.0 {
                (width * p / 100.0).max(80.0)
            } else if wt > 0.0 && total > 0.0 {
                (width * wt / total).max(80.0)
            } else {
                implicit_width(form, c, m).max(80.0)
            }
        })
        .collect();
    let handles = SPLIT_HANDLE * (panes.len() - 1) as f64;
    let others: f64 = (0..panes.len())
        .filter(|&i| i != fill)
        .map(|i| widths[i])
        .sum();
    widths[fill] = (width - handles - others).max(80.0);
    widths
}

/// Width and height of a plain dialog's or form's window (PromptWindow.qml).
pub fn form_window_size(form: &Form, m: &dyn Metrics) -> (f64, f64) {
    let width = form
        .size
        .map(|s| s.0)
        .or(form.request.width)
        .unwrap_or(440.0);
    if let Some((_, h)) = form.size {
        return (width, h);
    }
    if let Some(h) = form.request.height {
        return (width, h);
    }
    let inner = (width - 40.0).max(0.0);
    let body = form.body();
    let controls = arrange(form, &body, 1, m, inner, None, 0.0).1;
    let footer = footer_height(form, m, inner);
    let implicit = controls + if footer > 0.0 { footer + 12.0 } else { 0.0 };
    let needs = if has_fill_height(form, &body) {
        360.0
    } else {
        0.0
    };
    (width, (implicit + 40.0).max(120.0).max(needs).min(640.0))
}

/// Footer buttons flowing right to left in rows `width` wide.
pub fn footer_rows(form: &Form, m: &dyn Metrics, width: f64) -> Vec<Vec<(usize, f64, f64)>> {
    let mut rows: Vec<Vec<(usize, f64, f64)>> = vec![];
    let mut used = 0.0;
    for (i, node) in form.footer().iter().enumerate() {
        let (w, h) = m.button(&form.label(node), &form.text(node, "icon"));
        if rows.is_empty() || (used + 8.0 + w > width && !rows.last().unwrap().is_empty()) {
            rows.push(vec![]);
            used = -8.0;
        }
        used += 8.0 + w;
        rows.last_mut().unwrap().push((i, w, h));
    }
    rows
}

pub fn footer_height(form: &Form, m: &dyn Metrics, width: f64) -> f64 {
    let rows = footer_rows(form, m, width);
    if rows.is_empty() {
        return 0.0;
    }
    rows.iter()
        .map(|r| r.iter().map(|b| b.2).fold(0.0, f64::max))
        .sum::<f64>()
        + 8.0 * (rows.len() - 1) as f64
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::prompt_form::Request;
    use serde_json::json;

    /// 7 px per character, 17 px lines, 34 px controls.
    pub struct Fake;
    impl Metrics for Fake {
        fn text(&self, text: &str, size: f64, _: u16) -> (f64, f64) {
            (text.chars().count() as f64 * size / 2.0, size + 4.0)
        }
        fn wrapped(&self, text: &str, size: f64, weight: u16, width: f64) -> f64 {
            let (w, h) = self.text(text, size, weight);
            (w / width.max(1.0)).ceil().max(1.0) * h
        }
        fn button(&self, text: &str, _: &str) -> (f64, f64) {
            (text.chars().count() as f64 * 7.0 + 32.0, 34.0)
        }
        fn check(&self, text: &str) -> (f64, f64) {
            (text.chars().count() as f64 * 7.0 + 30.0, 28.0)
        }
        fn field(&self) -> (f64, f64) {
            (200.0, 34.0)
        }
        fn combo(&self, _: &[String]) -> (f64, f64) {
            (140.0, 34.0)
        }
    }

    pub fn form(controls: serde_json::Value) -> Form {
        Form::new(Request::parse(
            &json!({"kind": "window", "title": "", "message": "", "controls": controls})
                .to_string(),
        ))
    }

    #[test]
    fn a_column_stacks_parts_full_width_and_buttons_at_their_size() {
        let f = form(json!([
            {"id": "a", "kind": "text", "label": "Name"},
            {"id": "b", "kind": "button", "label": "Go"},
            {"id": "c", "kind": "check", "label": "On"}
        ]));
        let nodes: Vec<&Node> = f.request.controls.iter().collect();
        let (cells, h) = arrange(&f, &nodes, 1, &Fake, 400.0, None, 0.0);
        assert_eq!(cells[0].w, 400.0);
        // Caption 17 + 5 + field 34.
        assert_eq!(cells[0].h, 56.0);
        assert_eq!(cells[1].w, 46.0);
        assert_eq!(cells[1].y, 66.0);
        assert_eq!(cells[2].y, 110.0);
        assert_eq!(h, 138.0);
    }

    #[test]
    fn hidden_parts_take_no_room() {
        let mut f = form(json!([
            {"id": "a", "kind": "spacer"},
            {"id": "b", "kind": "spacer"}
        ]));
        f.apply(&[json!({"controls": {"a": {"visible": false}}})]);
        let nodes: Vec<&Node> = f.request.controls.iter().collect();
        let (cells, h) = arrange(&f, &nodes, 1, &Fake, 300.0, None, 0.0);
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].index, 1);
        assert_eq!(h, 12.0);
    }

    #[test]
    fn a_row_shares_width_by_weight_and_percent() {
        let f = form(json!([{"id": "r", "kind": "row", "label": "", "children": [
            {"id": "a", "kind": "spacer", "size": "w:1*"},
            {"id": "b", "kind": "spacer", "size": "w:3*"}
        ]}]));
        let row = &f.request.controls[0];
        let nodes: Vec<&Node> = row.children.iter().collect();
        let (cells, _) = arrange(&f, &nodes, columns(&f, row), &Fake, 410.0, None, 0.0);
        // Weights split the whole width, then shrink by the gap.
        assert_eq!(cells[0].w, 100.0);
        assert_eq!(cells[1].w, 300.0);
        assert_eq!(cells[1].x, 110.0);
        let f = form(json!([
            {"id": "a", "kind": "spacer", "size": "w:25%"},
            {"id": "b", "kind": "spacer", "size": "w:220"}
        ]));
        let nodes: Vec<&Node> = f.request.controls.iter().collect();
        let (cells, _) = arrange(&f, &nodes, 1, &Fake, 400.0, None, 0.0);
        assert_eq!(cells[0].w, 100.0);
        // A fixed width does not fill.
        assert_eq!(cells[1].w, 220.0);
    }

    #[test]
    fn filling_rows_take_the_spare_height() {
        let f = form(json!([
            {"id": "a", "kind": "multiline", "label": "", "size": "h:fill"},
            {"id": "b", "kind": "spacer"},
            {"id": "c", "kind": "spacer", "size": "h:25%"}
        ]));
        let nodes: Vec<&Node> = f.request.controls.iter().collect();
        assert!(has_fill_height(&f, &nodes));
        let (cells, h) = arrange(&f, &nodes, 1, &Fake, 400.0, Some(500.0), 400.0);
        assert_eq!(cells[2].h, 100.0);
        assert_eq!(cells[1].h, 12.0);
        assert_eq!(cells[0].h, 500.0 - 20.0 - 12.0 - 100.0);
        assert_eq!(h, 500.0);
    }

    #[test]
    fn spare_height_spreads_over_rows_when_none_fills() {
        let f = form(json!([
            {"id": "a", "kind": "spacer", "size": "h:30"},
            {"id": "b", "kind": "spacer", "size": "h:10"}
        ]));
        let nodes: Vec<&Node> = f.request.controls.iter().collect();
        let (cells, _) = arrange(&f, &nodes, 1, &Fake, 100.0, Some(90.0), 90.0);
        // 40 spare: 30 to the first row, 10 to the second; parts keep their size.
        assert_eq!(cells[0].h, 30.0);
        assert_eq!(cells[1].y, 30.0 + 30.0 + 10.0);
        assert_eq!(cells[1].h, 10.0);
    }

    #[test]
    fn tabs_without_ids_keep_their_page_by_path() {
        let mut f = form(
            json!([{"id": "g", "kind": "group", "label": "", "children": [
            {"id": "", "kind": "tabs", "label": "", "children": [
                {"id": "p1", "kind": "note", "label": "One"},
                {"id": "p2", "kind": "note", "label": "Two"}]}]}]),
        );
        let key = tab_key(&f, &f.request.controls[0].children[0]);
        assert_eq!(key, "0.0");
        f.tabs.insert(key, 1);
        assert_eq!(current_tab(&f, &f.request.controls[0].children[0]), Some(1));
    }

    #[test]
    fn layouts_add_caption_frame_and_children() {
        let f = form(
            json!([{"id": "g", "kind": "group", "label": "Box", "style": "card",
            "children": [{"id": "s", "kind": "spacer"}, {"id": "t", "kind": "spacer"}]}]),
        );
        // Caption 17 + 8 + frame 20 + 12 + 10 + 12.
        assert_eq!(
            implicit_height(&f, &f.request.controls[0], &Fake, 300.0),
            79.0
        );
        let tabs = form(
            json!([{"id": "t", "kind": "tabs", "label": "", "children": [
                {"id": "p1", "kind": "group", "label": "One", "children": [{"id": "x", "kind": "spacer"}]},
                {"id": "p2", "kind": "note", "label": "Two"}
            ]}]),
        );
        let node = &tabs.request.controls[0];
        assert_eq!(implicit_height(&tabs, node, &Fake, 300.0), 62.0);
        assert_eq!(tab_page_nodes(&tabs, node, 1)[0].id, "p2");
        assert!(tab_page_nodes(&tabs, node, 2).is_empty());
        // The chosen page sizes the part; a hidden one falls back to the first shown.
        let mut tabs = tabs;
        tabs.tabs.insert("t".into(), 1);
        let node = tabs.request.controls[0].clone();
        assert_eq!(current_tab(&tabs, &node), Some(1));
        assert_eq!(
            implicit_height(&tabs, &node, &Fake, 300.0),
            40.0 + 10.0 + 18.0
        );
        tabs.apply(&[json!({"controls": {"p2": {"visible": false}}})]);
        assert_eq!(current_tab(&tabs, &node), Some(0));
    }

    #[test]
    fn a_hidden_tab_hands_over_to_the_page_in_its_place() {
        let mut tabs = form(
            json!([{"id": "t", "kind": "tabs", "label": "", "children": [
                {"id": "a", "kind": "note", "label": "A"},
                {"id": "b", "kind": "note", "label": "B"},
                {"id": "c", "kind": "note", "label": "C"}
            ]}]),
        );
        let node = tabs.request.controls[0].clone();
        tabs.tabs.insert("t".into(), 1);
        tabs.apply(&[json!({"controls": {"b": {"visible": false}}})]);
        assert_eq!(current_tab(&tabs, &node), Some(2));
        // Showing a page before it keeps the current one.
        tabs.apply(&[json!({"controls": {"b": {"visible": true}}})]);
        assert_eq!(current_tab(&tabs, &node), Some(2));
        tabs.apply(&[json!({"controls": {"c": {"visible": false}}})]);
        assert_eq!(current_tab(&tabs, &node), Some(1));
    }

    #[test]
    fn a_split_gives_the_first_filling_pane_the_rest() {
        let f = form(
            json!([{"id": "s", "kind": "split", "label": "", "children": [
                {"id": "a", "kind": "spacer", "size": "w:120"},
                {"id": "b", "kind": "spacer"},
                {"id": "c", "kind": "spacer", "size": "w:25%"}
            ]}]),
        );
        let widths = split_widths(&f, &f.request.controls[0], &Fake, 412.0);
        assert_eq!(widths, [120.0, 412.0 - 12.0 - 120.0 - 103.0, 103.0]);
    }

    #[test]
    fn the_window_fits_its_form_within_limits() {
        let f = form(json!([{"id": "a", "kind": "note", "label": "Hi"},
            {"id": "b", "kind": "button", "label": "OK", "close": true}]));
        // 18 note + 12 + 34 footer + 40, at least 120.
        assert_eq!(form_window_size(&f, &Fake), (440.0, 120.0));
        let mut tall_form =
            form(json!([{"id": "a", "kind": "multiline", "label": "", "size": "h:fill"}]));
        assert_eq!(form_window_size(&tall_form, &Fake).1, 360.0);
        tall_form.request.width = Some(600.0);
        tall_form.size = Some((700.0, 500.0));
        assert_eq!(form_window_size(&tall_form, &Fake), (700.0, 500.0));
        let many: Vec<_> = (0..40)
            .map(|i| json!({"id": format!("n{i}"), "kind": "note", "label": "x"}))
            .collect();
        assert_eq!(form_window_size(&form(json!(many)), &Fake).1, 640.0);
    }

    #[test]
    fn footer_buttons_wrap_into_rows() {
        let f = form(json!([
            {"id": "a", "kind": "button", "label": "aaaaaaaaaa"},
            {"id": "b", "kind": "button", "label": "bbbbbbbbbb"},
            {"id": "c", "kind": "button", "label": "cccccccccc"}
        ]));
        let rows = footer_rows(&f, &Fake, 220.0);
        assert_eq!(rows.len(), 2);
        assert_eq!(footer_height(&f, &Fake, 220.0), 76.0);
        assert_eq!(footer_rows(&f, &Fake, 400.0).len(), 1);
    }
}
