//! The client-side window frame on Linux: shadow, rounded outline, resize
//! grips, the title bar's drag area and the window buttons (Main.qml,
//! PageHeader.qml, WindowControls.qml).

use std::{rc::Rc, sync::Arc};

use blockstitch_gpui::{controls::Kit, paint_list, scene::Item};
use gpui::{
    AnyElement, BoxShadow, CursorStyle, Decorations, Image, ImageFormat, MouseButton, Pixels,
    Point, ResizeEdge, Size, Tiling, Window, WindowControlArea, canvas, div, img, point,
    prelude::*, px,
};

/// Room for the shadow around a restored window (Main.qml `shadowPadding`).
pub const SHADOW: f32 = 18.0;
const RADIUS: f32 = 10.0;
/// Resize grips reach this far into the frame.
const GRIP: f32 = 7.0;
pub const HEADER: f32 = 52.0;

/// The edge a press at `pos` resizes, in a window of `size` whose frame sits
/// `inset` in from its edges. The top edge inside the frame belongs to the
/// title bar, except at the corners.
pub fn resize_edge(pos: Point<Pixels>, size: Size<Pixels>, inset: Pixels) -> Option<ResizeEdge> {
    let grip = inset + px(GRIP);
    let corner = inset + px(GRIP * 2.0);
    let left = pos.x < grip;
    let right = pos.x > size.width - grip;
    let top = pos.y < inset;
    let bottom = pos.y > size.height - grip;
    let near_left = pos.x < corner;
    let near_right = pos.x > size.width - corner;
    let near_top = pos.y < corner;
    let near_bottom = pos.y > size.height - corner;
    Some(match () {
        _ if (top || left) && near_top && near_left => ResizeEdge::TopLeft,
        _ if (top || right) && near_top && near_right => ResizeEdge::TopRight,
        _ if (bottom || left) && near_bottom && near_left => ResizeEdge::BottomLeft,
        _ if (bottom || right) && near_bottom && near_right => ResizeEdge::BottomRight,
        _ if top => ResizeEdge::Top,
        _ if bottom => ResizeEdge::Bottom,
        _ if left => ResizeEdge::Left,
        _ if right => ResizeEdge::Right,
        _ => return None,
    })
}

fn cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

/// The radius page parts at the window's corners need, so they stay inside
/// the rounded outline (GPUI clips children to rectangles).
pub fn corner(window: &Window) -> Pixels {
    match window.window_decorations() {
        Decorations::Client { tiling } if !window.is_maximized() && !tiling.is_tiled() => {
            px(RADIUS - 1.0)
        }
        _ => px(0.0),
    }
}

/// AppDialog's dim inset: Main.qml's `shadowMargin` and `cornerRadius`.
pub fn dim_inset(window: &Window) -> (f64, f64) {
    match window.window_decorations() {
        Decorations::Client { tiling } if !window.is_maximized() && !tiling.is_tiled() => {
            (f64::from(SHADOW), f64::from(RADIUS))
        }
        _ => (0.0, 0.0),
    }
}

/// Whether the shell draws its own frame and window buttons.
pub fn client(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { .. })
}

/// Wraps the page in the frame; server decorations get the page as is.
pub fn frame(content: AnyElement, kit: &Kit, window: &mut Window) -> AnyElement {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return div()
            .size_full()
            .bg(kit.c("window"))
            .child(content)
            .into_any_element();
    };
    let restored = !window.is_maximized() && !tiling.is_tiled();
    let inset = if restored { px(SHADOW) } else { px(0.0) };
    window.set_client_inset(inset);
    let rounded = |side: Tiling| restored && !side.is_tiled();
    let body = div()
        .size_full()
        .overflow_hidden()
        .bg(kit.c("window"))
        .when(rounded(tiling), |d| {
            d.rounded(px(RADIUS)).shadow(vec![BoxShadow {
                color: gpui::black().opacity(0.35),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(SHADOW / 1.5),
                spread_radius: px(0.0),
                inset: false,
            }])
        })
        .child(content)
        // Main.qml draws the outline over the page rather than around it.
        .when(rounded(tiling), |d| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(kit.c("border")),
            )
        });
    div()
        .id("window-frame")
        .size_full()
        .when(restored, |d| d.p(inset))
        .child(body)
        .when(restored, |d| {
            d.child(
                canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                    move |_, hitbox, window, _| {
                        let size = window.window_bounds().get_bounds().size;
                        if let Some(edge) = resize_edge(window.mouse_position(), size, inset) {
                            window.set_cursor_style(cursor(edge), &hitbox);
                        }
                    },
                )
                .size_full()
                .absolute()
                .top_0()
                .left_0(),
            )
            .on_mouse_move(|_, window, _| window.refresh())
            .capture_any_mouse_down(move |e, window, cx| {
                if e.button != MouseButton::Left {
                    return;
                }
                let size = window.window_bounds().get_bounds().size;
                if let Some(edge) = resize_edge(e.position, size, inset) {
                    window.start_window_resize(edge);
                    cx.stop_propagation();
                }
            })
        })
        .into_any_element()
}

/// Makes `bar` the title bar: dragging moves the window, a double click
/// maximizes or restores it, and a right click opens the window menu.
pub fn title_bar(
    bar: gpui::Stateful<gpui::Div>,
    moving: Rc<std::cell::Cell<bool>>,
) -> gpui::Stateful<gpui::Div> {
    let (down, up, out) = (moving.clone(), moving.clone(), moving.clone());
    bar.window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, move |_, _, _| down.set(true))
        .on_mouse_up(MouseButton::Left, move |_, _, _| up.set(false))
        .on_mouse_down_out(move |_, _, _| out.set(false))
        .on_mouse_move(move |_, window, _| {
            if moving.replace(false) {
                window.start_window_move();
            }
        })
        .on_click(|e, window, _| {
            if e.click_count() == 2 {
                window.zoom_window();
            }
        })
        .on_mouse_down(MouseButton::Right, |e, window, _| {
            window.show_window_menu(e.position)
        })
}

/// A Lucide icon at `size` in the token or color `tone`.
pub fn icon(kit: &Kit, name: &str, size: f32, tone: &str) -> AnyElement {
    let color = if tone.starts_with('#') {
        tone.to_owned()
    } else {
        kit.painter().c(tone)
    };
    let item = Item::Icon {
        x: 0.0,
        y: 0.0,
        w: f64::from(size),
        h: f64::from(size),
        name: name.into(),
        body: kit.icons.body(name).into(),
        color,
        stroke_width: 2.0,
        filled: false,
        opacity: 1.0,
        rotation: 0.0,
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            paint_list(std::slice::from_ref(&item), bounds.origin, window, cx)
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}

/// The app icon the title bar shows (PageHeader.qml's logo).
pub fn logo(window: &Window) -> AnyElement {
    const SIZE: f32 = 20.0;
    let pixels = (SIZE * window.scale_factor()).round().max(1.0) as u32;
    img(logo_at(pixels))
        .size(px(SIZE))
        .mr(px(2.0))
        .flex_none()
        .into_any_element()
}

/// The 512 px icon resized once per device size: GPUI samples images without
/// mipmaps, so drawing it straight at 20 px aliases its edges.
fn logo_at(pixels: u32) -> Arc<Image> {
    thread_local! {
        static SIZED: std::cell::RefCell<std::collections::HashMap<u32, Arc<Image>>> =
            Default::default();
    }
    const SOURCE: &[u8] = include_bytes!("../../res/icons/blockwork.png");
    SIZED.with_borrow_mut(|sized| {
        sized
            .entry(pixels)
            .or_insert_with(|| {
                let bytes = image::load_from_memory(SOURCE)
                    .ok()
                    .and_then(|icon| {
                        let small = icon.resize_exact(
                            pixels,
                            pixels,
                            image::imageops::FilterType::Lanczos3,
                        );
                        let mut png = std::io::Cursor::new(Vec::new());
                        small.write_to(&mut png, image::ImageFormat::Png).ok()?;
                        Some(png.into_inner())
                    })
                    .unwrap_or_else(|| SOURCE.to_vec());
                Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
            })
            .clone()
    })
}

/// Minimize, maximize or restore, and close (WindowControls.qml).
pub fn window_buttons(kit: &Kit, window: &Window) -> AnyElement {
    let maximized = window.is_maximized();
    let hover = kit.c("hover");
    let button = |id: &'static str, name: &'static str, close: bool, area| {
        // WindowControls.qml's labels, read out by screen readers.
        let label = match id {
            "minimize" => "Minimize",
            "close" => "Close",
            _ if maximized => "Restore",
            _ => "Maximize",
        };
        div()
            .id(id)
            .role(gpui::Role::Button)
            .aria_label(label)
            .size(px(34.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .cursor(CursorStyle::PointingHand)
            .window_control_area(area)
            .hover(move |s| {
                s.bg(if close {
                    blockstitch_gpui::color("#e5484d", 1.0)
                } else {
                    hover
                })
            })
            .child(icon(kit, name, 16.0, "text"))
    };
    div()
        .flex()
        .flex_none()
        .gap(px(4.0))
        .child(
            button("minimize", "minus", false, WindowControlArea::Min)
                .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            button(
                "maximize",
                if maximized { "copy" } else { "square" },
                false,
                WindowControlArea::Max,
            )
            .on_click(|_, window, _| window.zoom_window()),
        )
        .child(
            button("close", "x", true, WindowControlArea::Close)
                .on_click(|_, window, _| window.remove_window()),
        )
        .into_any_element()
}

/// Blockwork's Lucide set, which Qt adds to blockstitch's icons.
const BLOCKWORK_ICONS: &str = include_str!("../../blockwork-qt/qml/Lucide/Icons.qml");

/// Icons the shell uses that neither set has.
const EXTRA_ICONS: [(&str, &str); 1] = [(
    "activity",
    r#"<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>"#,
)];

/// Blockwork's icon bodies by name, parsed from the generated Icons.qml.
pub fn blockwork_icons() -> Vec<(String, String)> {
    let mut icons: Vec<(String, String)> = BLOCKWORK_ICONS
        .lines()
        .filter_map(|line| {
            let line = line.trim().trim_end_matches(',');
            let (name, body) = line.split_once(": ")?;
            let name: String = serde_json::from_str(name).ok()?;
            let body: String = serde_json::from_str(body).ok()?;
            Some((name, body))
        })
        .collect();
    icons.extend(
        EXTRA_ICONS
            .iter()
            .map(|(name, body)| ((*name).to_owned(), (*body).to_owned())),
    );
    icons
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn grips_match_the_qt_frame() {
        let window = size(px(1000.0), px(800.0));
        let inset = px(SHADOW);
        let at = |x: f32, y: f32| resize_edge(point(px(x), px(y)), window, inset);
        // The shadow resizes on every side, the top included.
        assert_eq!(at(500.0, 4.0), Some(ResizeEdge::Top));
        // Inside the frame the top belongs to the title bar...
        assert_eq!(at(500.0, 20.0), None);
        // ...but its corners and the other sides have 7 px grips.
        assert_eq!(at(20.0, 20.0), Some(ResizeEdge::TopLeft));
        assert_eq!(at(980.0, 30.0), Some(ResizeEdge::TopRight));
        assert_eq!(at(20.0, 400.0), Some(ResizeEdge::Left));
        assert_eq!(at(30.0, 400.0), None);
        assert_eq!(at(500.0, 778.0), Some(ResizeEdge::Bottom));
        assert_eq!(at(990.0, 790.0), Some(ResizeEdge::BottomRight));
        assert_eq!(at(500.0, 400.0), None);
    }

    #[test]
    fn a_maximized_window_keeps_only_thin_edges() {
        let window = size(px(1000.0), px(800.0));
        let at = |x: f32, y: f32| resize_edge(point(px(x), px(y)), window, px(0.0));
        assert_eq!(at(500.0, 2.0), None);
        assert_eq!(at(3.0, 400.0), Some(ResizeEdge::Left));
    }

    #[test]
    fn blockwork_icons_parse_from_the_qml_set() {
        let icons = blockwork_icons();
        assert!(icons.len() > 100);
        let body = |name: &str| {
            icons
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, b)| b.clone())
        };
        assert!(
            body("battery-charging")
                .unwrap()
                .starts_with("<path d=\"m11 7")
        );
        assert!(body("activity").is_some());
    }
}
