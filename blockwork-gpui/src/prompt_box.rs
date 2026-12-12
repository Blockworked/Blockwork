//! Window options for the prompt's small boxes (tooltips and menus): always
//! on top and frameless. A Wayland layer-shell surface where the compositor
//! has one (KDE, sway), else a pop-up window. The overlay windows' shared
//! helper can replace this once it lands.

use gpui::{
    App, Bounds, DisplayId, Pixels, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowKind, WindowOptions, point, px, size,
};

/// Space between a box and the screen's edge, as PromptWindow.qml keeps.
pub const MARGIN: f64 = 16.0;

/// Where a box goes on a screen `area` (x, y, w, h), for a `w` x `h` box
/// at `place`; `at` is the mouse spot for "Mouse". Stays on the screen.
pub fn place(
    place: &str,
    at: (Option<f64>, Option<f64>),
    area: (f64, f64, f64, f64),
    w: f64,
    h: f64,
) -> (f64, f64) {
    let (ax, ay, aw, ah) = area;
    let (x, y) = match place {
        "TopLeft" => (ax + MARGIN, ay + MARGIN),
        "TopRight" => (ax + aw - w - MARGIN, ay + MARGIN),
        "BottomLeft" => (ax + MARGIN, ay + ah - h - MARGIN),
        "BottomRight" => (ax + aw - w - MARGIN, ay + ah - h - MARGIN),
        "Center" => (ax + (aw - w) / 2.0, ay + (ah - h) / 2.0),
        _ => (at.0.unwrap_or(ax + MARGIN), at.1.unwrap_or(ay + MARGIN)),
    };
    (
        x.min(ax + aw - w).max(ax).round(),
        y.min(ay + ah - h).max(ay).round(),
    )
}

/// The screen holding `at` (else the first), with its bounds.
fn screen(cx: &App, at: (Option<f64>, Option<f64>)) -> Option<(DisplayId, Bounds<Pixels>)> {
    let displays = cx.displays();
    let inside = |b: &Bounds<Pixels>| match at {
        (Some(x), Some(y)) => b.contains(&point(px(x as f32), px(y as f32))),
        _ => false,
    };
    displays
        .iter()
        .find(|d| inside(&d.bounds()))
        .or(displays.first())
        .map(|d| (d.id(), d.bounds()))
}

fn area(b: Bounds<Pixels>) -> (f64, f64, f64, f64) {
    let f = |p: Pixels| f64::from(f32::from(p));
    (
        f(b.origin.x),
        f(b.origin.y),
        f(b.size.width),
        f(b.size.height),
    )
}

fn on_wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Options to try in order for a box `w` x `h`: a tooltip takes no keyboard.
pub fn options(
    cx: &App,
    title: &str,
    place_name: &str,
    at: (Option<f64>, Option<f64>),
    w: f64,
    h: f64,
    tooltip: bool,
) -> Vec<WindowOptions> {
    let screen = screen(cx, at);
    let area = screen
        .map(|s| area(s.1))
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0));
    let (x, y) = place(place_name, at, area, w, h);
    let base = || WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..Default::default()
        }),
        focus: !tooltip,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: screen.map(|s| s.0),
        app_id: Some("com.blockworked.Blockwork.GPUI".into()),
        window_background: WindowBackgroundAppearance::Opaque,
        window_decorations: Some(WindowDecorations::Client),
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(x as f32), px(y as f32)),
            size: size(px(w as f32), px(h as f32)),
        })),
        ..Default::default()
    };
    let mut out = vec![];
    #[cfg(target_os = "linux")]
    if on_wayland() {
        use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
        let (left, top) = (x - area.0, y - area.1);
        let (right, bottom) = (area.0 + area.2 - x - w, area.1 + area.3 - y - h);
        let (anchor, margin) = match place_name {
            "Center" => (Anchor::empty(), (0.0, 0.0, 0.0, 0.0)),
            "TopRight" => (Anchor::TOP | Anchor::RIGHT, (top, right, 0.0, 0.0)),
            "BottomLeft" => (Anchor::BOTTOM | Anchor::LEFT, (0.0, 0.0, bottom, left)),
            "BottomRight" => (Anchor::BOTTOM | Anchor::RIGHT, (0.0, right, bottom, 0.0)),
            _ => (Anchor::TOP | Anchor::LEFT, (top, 0.0, 0.0, left)),
        };
        out.push(WindowOptions {
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: if tooltip {
                    "blockwork-tooltip"
                } else {
                    "blockwork-menu"
                }
                .into(),
                layer: Layer::Overlay,
                anchor,
                margin: Some((
                    px(margin.0 as f32),
                    px(margin.1 as f32),
                    px(margin.2 as f32),
                    px(margin.3 as f32),
                )),
                keyboard_interactivity: if tooltip {
                    KeyboardInteractivity::None
                } else {
                    KeyboardInteractivity::OnDemand
                },
                ..Default::default()
            }),
            ..base()
        });
    }
    // Wayland without layer-shell (GNOME): a plain frameless window the
    // daemon finds by title to move; elsewhere an always-on-top pop-up.
    out.push(WindowOptions {
        kind: if on_wayland() {
            WindowKind::Normal
        } else {
            WindowKind::PopUp
        },
        ..base()
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_go_by_the_mouse_or_a_corner_and_stay_on_screen() {
        let area = (0.0, 0.0, 1000.0, 800.0);
        assert_eq!(
            place("Mouse", (Some(100.0), Some(50.0)), area, 200.0, 40.0),
            (100.0, 50.0)
        );
        assert_eq!(
            place("Mouse", (Some(950.0), Some(790.0)), area, 200.0, 40.0),
            (800.0, 760.0)
        );
        assert_eq!(
            place("Mouse", (None, None), area, 200.0, 40.0),
            (16.0, 16.0)
        );
        assert_eq!(
            place("TopRight", (None, None), area, 200.0, 40.0),
            (784.0, 16.0)
        );
        assert_eq!(
            place("BottomLeft", (None, None), area, 200.0, 40.0),
            (16.0, 744.0)
        );
        assert_eq!(
            place("BottomRight", (None, None), area, 200.0, 40.0),
            (784.0, 744.0)
        );
        assert_eq!(
            place("Center", (None, None), area, 200.0, 41.0),
            (400.0, 380.0)
        );
        let second = (1000.0, 0.0, 800.0, 600.0);
        assert_eq!(
            place("TopLeft", (None, None), second, 100.0, 40.0),
            (1016.0, 16.0)
        );
    }
}
