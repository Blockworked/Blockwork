//! Always-on-top overlay windows over every monitor, for the screen and
//! element pickers. Wayland gets a layer-shell surface per output (a
//! fullscreen window where the compositor lacks layer-shell, as on GNOME),
//! X11 one override-redirect window over the whole X screen, and Windows and
//! macOS a topmost pop-up per display.

use std::{rc::Rc, time::Duration};

use gpui::{
    App, AsyncApp, Bounds, Context, DisplayId, Pixels, Render, SharedString, TitlebarOptions,
    Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowHandle, WindowKind,
    WindowOptions, point, prelude::*, px, size,
};

/// A rectangle as x, y, width, height.
pub type Rect = (f64, f64, f64, f64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Wayland,
    X11,
    Windows,
    MacOs,
}

impl Backend {
    pub fn current(cx: &App) -> Self {
        if cfg!(windows) {
            Backend::Windows
        } else if cfg!(target_os = "macos") {
            Backend::MacOs
        } else if cx.compositor_name() == "Wayland" {
            Backend::Wayland
        } else {
            Backend::X11
        }
    }
}

/// How an overlay's points map to screen coordinates, the space the daemon's
/// capture and mouse blocks use: `(origin + local) * factor`. X11 and Windows
/// count native pixels; Wayland and macOS logical ones (factor 1), as
/// ScreenOverlay.toScreen does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mapping {
    pub origin: (f64, f64),
    pub factor: f64,
}

impl Default for Mapping {
    fn default() -> Self {
        Self {
            origin: (0.0, 0.0),
            factor: 1.0,
        }
    }
}

impl Mapping {
    pub fn new(backend: Backend, display_origin: (f64, f64), scale: f64) -> Self {
        match backend {
            Backend::X11 => Self {
                origin: (0.0, 0.0),
                factor: scale,
            },
            Backend::Windows => Self {
                origin: display_origin,
                factor: scale,
            },
            Backend::Wayland | Backend::MacOs => Self {
                origin: display_origin,
                factor: 1.0,
            },
        }
    }

    pub fn to_screen(&self, x: f64, y: f64) -> (f64, f64) {
        (
            (self.origin.0 + x) * self.factor,
            (self.origin.1 + y) * self.factor,
        )
    }

    pub fn to_local(&self, x: f64, y: f64) -> (f64, f64) {
        (
            x / self.factor - self.origin.0,
            y / self.factor - self.origin.1,
        )
    }
}

/// An output's logical origin on Wayland. GPUI divides the compositor's
/// (already logical) output position by the integer output scale, so put that
/// scale back: it is the mode size over GPUI's display size, and the mode is
/// the layer surface's logical size times its fractional scale.
pub fn wayland_origin(display: Rect, viewport: (f64, f64), scale: f64) -> (f64, f64) {
    let shown = display.2.max(display.3);
    let mode = viewport.0.max(viewport.1) * scale;
    let integer = if shown > 0.0 && mode > 0.0 {
        (mode / shown).round().max(1.0)
    } else {
        1.0
    };
    (display.0 * integer, display.1 * integer)
}

/// Native monitor rectangles in an X11 overlay's logical coordinates.
pub fn local_monitors(monitors: &[Rect], scale: f64) -> Vec<Rect> {
    monitors
        .iter()
        .map(|&(x, y, w, h)| (x / scale, y / scale, w / scale, h / scale))
        .collect()
}

/// A line's width in the app font, as GPUI will draw it.
pub fn text_width(window: &Window, text: &str, size: f32, bold: bool) -> f64 {
    let font = gpui::Font {
        family: blockstitch_gpui::FONT_FAMILY.into(),
        weight: if bold {
            gpui::FontWeight::BOLD
        } else {
            gpui::FontWeight::NORMAL
        },
        ..gpui::font(blockstitch_gpui::FONT_FAMILY)
    };
    let run = gpui::TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .layout_line(text, px(size), &[run], None);
    f64::from(f32::from(line.width)).ceil()
}

/// One overlay window: the display it covers, and on X11 the monitors in it.
#[derive(Debug, Clone)]
pub struct Target {
    pub index: usize,
    pub display: Option<DisplayId>,
    pub bounds: Bounds<Pixels>,
    /// Native pixels, X11 only: the window spans every monitor there.
    pub monitors: Vec<Rect>,
    pub backend: Backend,
    /// A fullscreen window standing in for layer-shell.
    pub fullscreen: bool,
}

/// What an overlay view knows about its window at render time.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub mapping: Mapping,
    pub size: (f64, f64),
    /// Where each monitor sits in the window: the instruction bar goes at
    /// the top middle of every one.
    pub panels: Vec<Rect>,
}

impl Target {
    pub fn surface(&self, window: &Window) -> Surface {
        let viewport = window.viewport_size();
        let size = (
            f64::from(f32::from(viewport.width)),
            f64::from(f32::from(viewport.height)),
        );
        let scale = f64::from(window.scale_factor());
        let b = self.bounds;
        let display = (
            f64::from(f32::from(b.origin.x)),
            f64::from(f32::from(b.origin.y)),
            f64::from(f32::from(b.size.width)),
            f64::from(f32::from(b.size.height)),
        );
        let origin = if self.backend == Backend::Wayland {
            wayland_origin(display, size, scale)
        } else {
            (display.0, display.1)
        };
        let panels = match self.backend {
            Backend::X11 if !self.monitors.is_empty() => local_monitors(&self.monitors, scale),
            _ => vec![(0.0, 0.0, size.0, size.1)],
        };
        Surface {
            mapping: Mapping::new(self.backend, origin, scale),
            size,
            panels,
        }
    }
}

/// The windows to open, one per display (one in all on X11).
pub fn targets(cx: &App) -> Vec<Target> {
    let backend = Backend::current(cx);
    let target = |index, display: Option<DisplayId>, bounds| Target {
        index,
        display,
        bounds,
        monitors: vec![],
        backend,
        fullscreen: false,
    };
    if backend == Backend::X11 {
        let bounds = cx
            .primary_display()
            .map(|d| d.bounds())
            .unwrap_or_else(|| Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0))));
        let mut one = target(0, cx.primary_display().map(|d| d.id()), bounds);
        one.monitors = x11::monitors();
        return vec![one];
    }
    let displays = cx.displays();
    if displays.is_empty() {
        return vec![target(0, None, Bounds::default())];
    }
    displays
        .iter()
        .enumerate()
        .map(|(i, d)| target(i, Some(d.id()), d.bounds()))
        .collect()
}

pub fn options(target: &Target, title: &str) -> WindowOptions {
    let mut options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(title.to_owned())),
            ..Default::default()
        }),
        focus: true,
        show: true,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: target.display,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("com.blockworked.Blockwork.GPUI".into()),
        window_decorations: Some(WindowDecorations::Client),
        window_bounds: Some(WindowBounds::Windowed(target.bounds)),
        kind: WindowKind::PopUp,
        ..Default::default()
    };
    match target.backend {
        #[cfg(target_os = "linux")]
        Backend::Wayland if !target.fullscreen => {
            use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
            options.kind = WindowKind::LayerShell(LayerShellOptions {
                namespace: "blockwork-overlay".into(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                // Over panels too, rather than beside them.
                exclusive_zone: Some(px(-1.0)),
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                ..Default::default()
            });
            // Zero lets the compositor size it to the output.
            options.window_bounds = Some(WindowBounds::Windowed(Bounds::new(
                target.bounds.origin,
                size(px(0.0), px(0.0)),
            )));
        }
        Backend::Wayland => options.kind = WindowKind::Normal,
        _ => {}
    }
    options
}

fn layer_shell_missing(error: &anyhow::Error) -> bool {
    #[cfg(target_os = "linux")]
    {
        error
            .downcast_ref::<gpui::layer_shell::LayerShellNotSupportedError>()
            .is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = error;
        false
    }
}

/// Builds an overlay's view for one target window.
pub type Build<V> = Rc<dyn Fn(Target, &mut Window, &mut Context<V>) -> V>;

/// Opens an overlay window per target, then hands the handles to `done`.
/// `titled` overlays skip layer-shell on Wayland: KWin lists layer surfaces
/// as untitled windows, and the daemon skips the overlay by its title.
pub fn open<V: Render + 'static>(
    cx: &mut App,
    title: &str,
    titled: bool,
    build: Build<V>,
    done: impl FnOnce(Vec<WindowHandle<V>>, &mut App) + 'static,
) {
    let mut targets = targets(cx);
    for target in &mut targets {
        target.fullscreen = titled && target.backend == Backend::Wayland;
    }
    let title = title.to_owned();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let mut handles = vec![];
        for mut target in targets {
            let mut opened = open_one(cx, &target, &title, build.clone()).await;
            if let Err(error) = &opened
                && layer_shell_missing(error)
            {
                target.fullscreen = true;
                opened = open_one(cx, &target, &title, build.clone()).await;
            }
            if target.fullscreen
                && let Ok(handle) = &opened
            {
                let _ = handle.update(cx, |_, window, _| window.toggle_fullscreen());
            }
            match opened {
                Ok(handle) => {
                    if target.backend == Backend::X11 {
                        focus_later(cx, handle);
                    }
                    handles.push(handle);
                }
                Err(error) => eprintln!("Could not open the overlay: {error}"),
            }
        }
        cx.update(|cx| done(handles, cx));
    })
    .detach();
}

async fn open_one<V: Render + 'static>(
    cx: &mut AsyncApp,
    target: &Target,
    title: &str,
    build: Build<V>,
) -> anyhow::Result<WindowHandle<V>> {
    let options = options(target, title);
    let target = target.clone();
    let task = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| build(target, window, cx))
        })
    });
    task.await
}

/// An override-redirect window only gets keys once focused by hand, and lands 2 px off.
fn focus_later<V: 'static>(cx: &mut AsyncApp, handle: WindowHandle<V>) {
    cx.spawn(async move |cx: &mut AsyncApp| {
        for wait in [30, 120, 300] {
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            let done = handle.update(cx, |_, window, _| {
                x11::focus(window) && window.is_window_active()
            });
            if done.unwrap_or(true) {
                break;
            }
        }
    })
    .detach();
}

/// Brings `window` back from minimized. KWin can ignore GPUI's X11 request
/// once an override-redirect overlay had focus, so X11 also asks as a pager.
pub fn activate(window: &mut Window) {
    window.activate_window();
    x11::activate(window);
}

/// Lets pointer events reach the window under a passive overlay.
pub fn ignore_pointer(window: &Window) {
    window.set_input_region(Some(&[]));
    x11::ignore_pointer(window);
}

/// Closes every window in `handles`.
pub fn close<V: 'static>(handles: &mut Vec<WindowHandle<V>>, cx: &mut App) {
    for handle in handles.drain(..) {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

#[cfg(target_os = "linux")]
mod x11 {
    use super::Rect;
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::{
        connection::Connection,
        protocol::{
            randr::ConnectionExt as _,
            shape::{ConnectionExt as _, SK, SO},
            xproto::{
                ClientMessageEvent, ClipOrdering, ConfigureWindowAux, ConnectionExt as _,
                EventMask, InputFocus,
            },
        },
    };

    fn id(window: &Window) -> Option<u32> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Xcb(h) => Some(h.window.get()),
            RawWindowHandle::Xlib(h) => Some(h.window as u32),
            _ => None,
        }
    }

    /// _NET_ACTIVE_WINDOW with the pager source, which window managers honour.
    pub fn activate(window: &Window) {
        let Some(id) = id(window) else {
            return;
        };
        let Ok((conn, screen)) = x11rb::connect(None) else {
            return;
        };
        let root = conn.setup().roots[screen].root;
        let Ok(atom) = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .map_err(|_| ())
            .and_then(|c| c.reply().map_err(|_| ()))
        else {
            return;
        };
        let message = ClientMessageEvent::new(32, id, atom.atom, [2, x11rb::CURRENT_TIME, 0, 0, 0]);
        let _ = conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            message,
        );
        let _ = conn.flush();
    }

    /// Every monitor on the X screen, in native pixels.
    pub fn monitors() -> Vec<Rect> {
        let Ok((conn, screen)) = x11rb::connect(None) else {
            return vec![];
        };
        let root = conn.setup().roots[screen].root;
        conn.randr_get_monitors(root, true)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| {
                r.monitors
                    .iter()
                    .map(|m| {
                        (
                            f64::from(m.x),
                            f64::from(m.y),
                            f64::from(m.width),
                            f64::from(m.height),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn focus(window: &Window) -> bool {
        let Some(id) = id(window) else {
            return false;
        };
        let Ok((conn, _)) = x11rb::connect(None) else {
            return false;
        };
        // GPUI nudges windows opened at 0,0 two pixels right. Wait for the
        // server to process both requests before dropping this connection,
        // or the overlay can keep that offset and miss keyboard input.
        let Ok(moved) = conn.configure_window(id, &ConfigureWindowAux::new().x(0).y(0)) else {
            return false;
        };
        let Ok(focused) = conn.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME) else {
            return false;
        };
        focused.check().is_ok() && moved.check().is_ok()
    }

    pub fn ignore_pointer(window: &Window) {
        let Some(id) = id(window) else {
            return;
        };
        let Ok((conn, _)) = x11rb::connect(None) else {
            return;
        };
        // The pinned GPUI X11 backend leaves set_input_region unimplemented.
        if let Ok(request) =
            conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[])
        {
            let _ = request.check();
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod x11 {
    use super::Rect;
    pub fn monitors() -> Vec<Rect> {
        vec![]
    }
    pub fn focus(_: &gpui::Window) -> bool {
        true
    }
    pub fn activate(_: &gpui::Window) {}
    pub fn ignore_pointer(_: &gpui::Window) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_points_follow_screen_overlay_to_screen() {
        // X11: native pixels from the X screen's origin.
        let x11 = Mapping::new(Backend::X11, (0.0, 0.0), 1.5);
        assert_eq!(x11.to_screen(100.0, 40.0), (150.0, 60.0));
        assert_eq!(x11.to_local(150.0, 60.0), (100.0, 40.0));
        // Windows: the monitor's native origin plus scaled local points.
        let win = Mapping::new(Backend::Windows, (1280.0, 0.0), 1.25);
        assert_eq!(win.to_screen(8.0, 16.0), (1610.0, 20.0));
        assert_eq!(win.to_local(1610.0, 20.0), (8.0, 16.0));
        // Wayland: logical points, whatever the scale.
        let wl = Mapping::new(Backend::Wayland, (1920.0, 0.0), 1.5);
        assert_eq!(wl.to_screen(10.0, 20.0), (1930.0, 20.0));
        assert_eq!(wl.to_local(1930.0, 20.0), (10.0, 20.0));
    }

    #[test]
    fn wayland_origin_undoes_the_integer_scale() {
        // Scale 1: GPUI's bounds are already right.
        assert_eq!(
            wayland_origin((1920.0, 0.0, 1920.0, 1080.0), (1920.0, 1080.0), 1.0),
            (1920.0, 0.0)
        );
        // 2560x1440 at 1.5: wl_output scale 2, logical size 1707x960, at x 1920.
        assert_eq!(
            wayland_origin((960.0, 0.0, 1280.0, 720.0), (1706.667, 960.0), 1.5),
            (1920.0, 0.0)
        );
        // Integer scale 2.
        assert_eq!(
            wayland_origin((960.0, 540.0, 1280.0, 720.0), (1280.0, 720.0), 2.0),
            (1920.0, 1080.0)
        );
        // Before the first configure the size may be zero.
        assert_eq!(
            wayland_origin((5.0, 6.0, 0.0, 0.0), (0.0, 0.0), 1.0),
            (5.0, 6.0)
        );
    }

    #[test]
    fn x11_monitors_scale_into_the_window() {
        let monitors = [(0.0, 0.0, 1920.0, 1080.0), (1920.0, 0.0, 3840.0, 2160.0)];
        assert_eq!(
            local_monitors(&monitors, 2.0),
            vec![(0.0, 0.0, 960.0, 540.0), (960.0, 0.0, 1920.0, 1080.0)]
        );
    }
}
