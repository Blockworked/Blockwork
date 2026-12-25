//! Linux screen access. X11 is read directly. Wayland has no common capture
//! API, so KWin's ScreenShot2 is tried first (KDE), then `grim` (wlroots
//! compositors), then the desktop portal's Screenshot (GNOME; slow, and may
//! ask for permission once).

use super::{Image, Rect, Shot};
use crate::flatpak::host_command;
use crate::macros::backend::{cursor_track, wayland_display, x11_cursor};
use std::sync::Mutex;
use std::time::Duration;

fn wayland() -> bool {
    wayland_display::is_wayland_session()
}

pub(super) fn capture() -> Result<Shot, String> {
    if !wayland() {
        return x11::capture();
    }
    let image = wayland_capture()?;
    let (origin, width) = match wayland_display::logical_desktop_bounds() {
        Some(b) if b.width > 0 => ((b.x as f64, b.y as f64), b.width as u32),
        _ => ((0.0, 0.0), image.width),
    };
    Ok(compositor_shot(image, origin, width))
}

/// Compositor images are in physical pixels. Use the coordinate space of
/// the client that selected the rectangle, which can differ under Xwayland.
fn compositor_shot(image: Image, origin: (f64, f64), desktop_width: u32) -> Shot {
    Shot {
        scale: image.width as f64 / desktop_width.max(1) as f64,
        image,
        origin,
        captured: std::time::Instant::now(),
    }
}

/// Set when `grim` has failed, so captures go straight to the portal for a
/// while instead of trying it every time.
static NO_GRIM: crate::backoff::Backoff =
    crate::backoff::Backoff::new(std::time::Duration::from_secs(30));

/// Area captures are a compositor round trip each, so pixel reads share one
/// desktop capture instead.
pub(super) const CHEAP_AREAS: bool = false;

/// Just the screen rectangle `rect`, when there's a faster way than
/// cropping a whole-desktop capture.
pub(super) fn capture_area(rect: Rect, native: bool) -> Option<Shot> {
    if !wayland() {
        return None;
    }
    let (x, y) = (rect.x.floor(), rect.y.floor());
    let (width, height) = (
        (rect.x + rect.width).ceil() - x,
        (rect.y + rect.height).ceil() - y,
    );
    if width < 1.0 || height < 1.0 {
        return None;
    }
    let image = kwin::area(x as i32, y as i32, width as u32, height as u32, native)?;
    let scale = image.width as f64 / width;
    Some(Shot {
        image,
        origin: (x, y),
        scale,
        captured: std::time::Instant::now(),
    })
}

/// One window alone, drawn by KWin even when it's covered (KDE only).
pub(super) fn capture_window(
    window: &crate::window::WindowRef,
    bounds: Rect,
    native: bool,
) -> Option<Shot> {
    if !wayland() || window.desktop != crate::window::DesktopKind::Kde {
        return None;
    }
    let image = kwin::window(&window.id, native)?;
    let scale = if bounds.width > 0.0 {
        image.width as f64 / bounds.width
    } else {
        1.0
    };
    Some(Shot {
        image,
        origin: (bounds.x, bounds.y),
        scale,
        captured: std::time::Instant::now(),
    })
}

fn wayland_capture() -> Result<Image, String> {
    if let Some(image) = kwin::workspace() {
        return Ok(image);
    }
    #[cfg(feature = "portal-stream")]
    {
        // One monitor of several can't stand in for the whole desktop.
        let desktop = wayland_display::logical_outputs()
            .filter(|outputs| outputs.len() == 1)
            .map(|outputs| outputs[0].bounds)
            .map(|b| (b.x, b.y, b.width, b.height));
        if let Some(image) = super::portal_stream::frame(desktop) {
            return Ok(image);
        }
    }
    if !NO_GRIM.waiting() {
        match grim() {
            Ok(image) => {
                NO_GRIM.succeeded();
                return Ok(image);
            }
            Err(_) => NO_GRIM.failed(),
        }
    }
    portal::screenshot()
}

fn grim() -> Result<Image, String> {
    let output = host_command("grim")
        .args(["-t", "ppm", "-"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    parse_ppm(&output.stdout)
}

/// Binary PPM (P6, 8-bit), as `grim -t ppm` writes it.
fn parse_ppm(data: &[u8]) -> Result<Image, String> {
    let mut fields = Vec::new();
    let mut i = 0;
    while fields.len() < 4 && i < data.len() {
        if data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
        } else if data[i].is_ascii_whitespace() {
            i += 1;
        } else {
            let start = i;
            while i < data.len() && !data[i].is_ascii_whitespace() {
                i += 1;
            }
            fields.push(String::from_utf8_lossy(&data[start..i]).into_owned());
        }
    }
    let bad = || "unexpected screenshot format".to_string();
    if fields.len() < 4 || fields[0] != "P6" || fields[3] != "255" {
        return Err(bad());
    }
    let width: u32 = fields[1].parse().map_err(|_| bad())?;
    let height: u32 = fields[2].parse().map_err(|_| bad())?;
    let pixels = data.get(i + 1..).ok_or_else(bad)?;
    if pixels.len() < width as usize * height as usize * 3 {
        return Err(bad());
    }
    let rgba = pixels
        .as_chunks::<3>()
        .0
        .iter()
        .take(width as usize * height as usize)
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    Ok(Image {
        width,
        height,
        rgba,
    })
}

mod kwin {
    use super::*;
    use std::collections::HashMap;
    use std::io::Read;
    use std::os::fd::AsFd;
    use zbus::zvariant::{Fd, OwnedValue, Value};

    /// Set when ScreenShot2 refused a call (not KDE, or a KWin that restricts
    /// it), so captures skip it for a while.
    static UNAVAILABLE: crate::backoff::Backoff =
        crate::backoff::Backoff::new(Duration::from_secs(30));

    pub(super) fn workspace() -> Option<Image> {
        capture("CaptureWorkspace", None, true)
    }

    /// `native` asks for every physical pixel; otherwise it's the logical size.
    pub(super) fn area(x: i32, y: i32, width: u32, height: u32, native: bool) -> Option<Image> {
        capture("CaptureArea", Some((x, y, width, height)), native)
    }

    /// The window's content, without its frame or what covers it.
    pub(super) fn window(id: &str, native: bool) -> Option<Image> {
        if UNAVAILABLE.waiting() {
            return None;
        }
        try_window(id, native)
            .and_then(|raw| raw.image())
            .inspect_err(|e| tracing::debug!("KWin CaptureWindow failed: {e}"))
            .ok()
    }

    /// KWin's answer: a `QImage::Format` and its pixels.
    struct Raw {
        format: u32,
        width: u32,
        height: u32,
        stride: u32,
        data: Vec<u8>,
    }

    impl Raw {
        fn read(reply: &zbus::Message, mut pixels: std::io::PipeReader) -> Result<Self, String> {
            let mut data = Vec::new();
            pixels.read_to_end(&mut data).map_err(|e| e.to_string())?;
            let results: HashMap<String, OwnedValue> =
                reply.body().deserialize().map_err(|e| e.to_string())?;
            let number = |key: &str| {
                results
                    .get(key)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or(format!("KWin's screenshot has no {key}"))
            };
            Ok(Raw {
                format: number("format")?,
                width: number("width")?,
                height: number("height")?,
                stride: number("stride")?,
                data,
            })
        }

        fn image(&self) -> Result<Image, String> {
            decode(
                self.format,
                self.width,
                self.height,
                self.stride,
                &self.data,
            )
        }
    }

    fn try_window(id: &str, native: bool) -> Result<Raw, String> {
        let _runtime = crate::dbus::enter();
        let connection = crate::kwin::connection()?;
        let (read, write) = std::io::pipe().map_err(|e| e.to_string())?;
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("native-resolution", native.into());
        options.insert("include-decoration", false.into());
        options.insert("include-shadow", false.into());
        let fd = Fd::from(write.as_fd());
        let reply = connection
            .call_method(
                Some("org.kde.KWin"),
                "/org/kde/KWin/ScreenShot2",
                Some("org.kde.KWin.ScreenShot2"),
                "CaptureWindow",
                &(id, &options, &fd),
            )
            .map_err(|e| e.to_string())?;
        drop(fd);
        drop(write);
        Raw::read(&reply, read)
    }

    fn capture(method: &str, area: Option<(i32, i32, u32, u32)>, native: bool) -> Option<Image> {
        if UNAVAILABLE.waiting() {
            return None;
        }
        match try_capture(method, area, native).and_then(|raw| raw.image()) {
            Ok(image) => {
                UNAVAILABLE.succeeded();
                Some(image)
            }
            Err(e) => {
                tracing::debug!("KWin {method} failed: {e}");
                None
            }
        }
    }

    fn try_capture(
        method: &str,
        area: Option<(i32, i32, u32, u32)>,
        native: bool,
    ) -> Result<Raw, String> {
        let _runtime = crate::dbus::enter();
        let connection = crate::kwin::connection()?;
        let (read, write) = std::io::pipe().map_err(|e| e.to_string())?;
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("native-resolution", native.into());
        // Blockwork may run inside the window it's watching (blockwork-ffi).
        options.insert("hide-caller-windows", false.into());
        let fd = Fd::from(write.as_fd());
        let (dest, path, iface) = (
            Some("org.kde.KWin"),
            "/org/kde/KWin/ScreenShot2",
            Some("org.kde.KWin.ScreenShot2"),
        );
        let reply = match area {
            Some((x, y, w, h)) => {
                connection.call_method(dest, path, iface, method, &(x, y, w, h, &options, &fd))
            }
            None => connection.call_method(dest, path, iface, method, &(&options, &fd)),
        }
        .map_err(|e| {
            if matches!(e, zbus::Error::MethodError(..)) {
                UNAVAILABLE.failed();
            }
            e.to_string()
        })?;
        // KWin writes the pixels after replying; closing our end ends the read.
        drop(fd);
        drop(write);
        Raw::read(&reply, read)
    }

    /// Reads part of each monitor and prints only its format and value range.
    #[cfg(test)]
    #[test]
    #[ignore = "reads the real screen: needs a KDE Wayland session"]
    fn each_monitor_arrives_as_plain_8_bit() {
        let outputs = wayland_display::logical_outputs().expect("no Wayland outputs");
        for output in outputs {
            let b = &output.bounds;
            let (width, height) = (b.width.min(640), b.height.min(480));
            let (x, y) = (b.x + (b.width - width) / 2, b.y + (b.height - height) / 2);
            let area = Some((x, y, width as u32, height as u32));
            let raw = try_capture("CaptureArea", area, true).unwrap();
            let image = raw.image().unwrap();
            print!(
                "monitor at {},{}: QImage format {}, {}x{}, {} bytes a row",
                b.x, b.y, raw.format, raw.width, raw.height, raw.stride
            );
            for (channel, name) in ["red", "green", "blue"].iter().enumerate() {
                let values = || image.rgba.iter().skip(channel).step_by(4).copied();
                let count = values().count() as f64;
                print!(
                    ", {name} {} to {} (mean {:.0}, {:.1}% at 255)",
                    values().min().unwrap(),
                    values().max().unwrap(),
                    values().map(f64::from).sum::<f64>() / count,
                    values().filter(|v| *v == 255).count() as f64 / count * 100.0
                );
            }
            println!();
        }
    }

    /// Raw QImage pixels to RGBA. Alpha is dropped: the desktop is opaque.
    pub(super) fn decode(
        format: u32,
        width: u32,
        height: u32,
        stride: u32,
        data: &[u8],
    ) -> Result<Image, String> {
        // QImage::Format_RGB32/ARGB32/ARGB32_Premultiplied are BGRA bytes on
        // little-endian; RGBX8888/RGBA8888/RGBA8888_Premultiplied are RGBA.
        let bgra = match format {
            4..=6 => true,
            16..=18 => false,
            _ => return Err(format!("unsupported KWin screenshot format {format}")),
        };
        let (row, stride) = (width as usize * 4, stride as usize);
        if stride < row || data.len() < stride * (height as usize - 1) + row {
            return Err("KWin's screenshot was cut short".into());
        }
        let mut rgba = Vec::with_capacity(row * height as usize);
        for y in 0..height as usize {
            for p in data[y * stride..y * stride + row].as_chunks::<4>().0.iter() {
                let [r, g, b] = if bgra {
                    [p[2], p[1], p[0]]
                } else {
                    [p[0], p[1], p[2]]
                };
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        Ok(Image {
            width,
            height,
            rgba,
        })
    }

    #[cfg(test)]
    #[test]
    fn decodes_raw_qimages() {
        // 2x1 with 4 bytes of row padding.
        let data = [10, 20, 30, 128, 40, 50, 60, 255, 0, 0, 0, 0];
        let rgba = decode(18, 2, 1, 12, &data).unwrap();
        assert_eq!(
            (rgba.pixel(0, 0), rgba.pixel(1, 0)),
            ([10, 20, 30], [40, 50, 60])
        );
        let bgra = decode(6, 2, 1, 12, &data).unwrap();
        assert_eq!(bgra.pixel(0, 0), [30, 20, 10]);
        assert_eq!(bgra.rgba[3], 255);
        assert!(decode(18, 2, 2, 12, &data).is_err());
        assert!(decode(1, 2, 1, 12, &data).is_err());
    }
}

mod portal {
    use super::*;
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};

    /// One portal request at a time; each can show a permission prompt.
    static BUSY: Mutex<()> = Mutex::new(());

    pub(super) fn screenshot() -> Result<Image, String> {
        let _busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        let _runtime = crate::dbus::enter();
        let unavailable =
            |e: zbus::Error| format!("couldn't take a screenshot through the desktop portal: {e}");
        let connection = zbus::blocking::Connection::session().map_err(unavailable)?;
        let token = format!("blockwork{}", uuid::Uuid::new_v4().simple());
        let sender = connection
            .unique_name()
            .map(|n| n.trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        // Subscribe before asking, so a fast answer isn't missed.
        let request = zbus::blocking::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            path.as_str(),
            "org.freedesktop.portal.Request",
        )
        .map_err(unavailable)?;
        let responses = request.receive_signal("Response").map_err(unavailable)?;
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("handle_token", token.as_str().into());
        options.insert("interactive", false.into());
        options.insert("modal", false.into());
        connection
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.Screenshot"),
                "Screenshot",
                &("", options),
            )
            .map_err(unavailable)?;

        // The first request may wait on a permission prompt, so allow a while.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut responses = responses;
            let _ = tx.send(responses.next());
        });
        let message = rx
            .recv_timeout(Duration::from_secs(60))
            .map_err(|_| "the screenshot request timed out".to_string())?
            .ok_or("the desktop portal closed the screenshot request")?;
        let (code, results): (u32, HashMap<String, OwnedValue>) = message
            .body()
            .deserialize()
            .map_err(|e| format!("unexpected portal answer: {e}"))?;
        if code != 0 {
            return Err("screen capture was denied; allow Blockwork to take screenshots in your desktop's settings".into());
        }
        let uri: String = results
            .get("uri")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .ok_or("the portal didn't return a screenshot")?;
        let file = uri
            .strip_prefix("file://")
            .ok_or("the portal returned an unexpected screenshot location")?;
        let file = percent_decode(file);
        let bytes = std::fs::read(&file).map_err(|e| format!("couldn't read the screenshot: {e}"));
        // The portal saves into the user's pictures; don't leave copies behind.
        let _ = std::fs::remove_file(&file);
        Image::from_png(&bytes?)
    }

    fn percent_decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && i + 2 < bytes.len()
                && let Ok(byte) = u8::from_str_radix(&text[i + 1..i + 3], 16)
            {
                out.push(byte);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[cfg(test)]
    #[test]
    fn decodes_file_uris() {
        assert_eq!(
            percent_decode("/home/a%20b/Screenshot.png"),
            "/home/a b/Screenshot.png"
        );
    }
}

mod x11 {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::errors::ReplyError;
    use x11rb::protocol::ErrorKind;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};

    pub(super) fn capture() -> Result<Shot, String> {
        if let Some(image) = crate::screen::x11_damage::capture() {
            return Ok(Shot {
                image,
                origin: (0.0, 0.0),
                scale: 1.0,
                captured: std::time::Instant::now(),
            });
        }
        let (conn, screen) =
            x11rb::connect(None).map_err(|e| format!("couldn't connect to the X server: {e}"))?;
        let root = &conn.setup().roots[screen];
        let (width, height) = (root.width_in_pixels, root.height_in_pixels);
        let reply = match conn
            .get_image(ImageFormat::Z_PIXMAP, root.root, 0, 0, width, height, !0)
            .map_err(|e| e.to_string())?
            .reply()
        {
            Ok(reply) => reply,
            // Rootless Xwayland can reject GetImage on the root with BadMatch.
            // The daemon may have only DISPLAY, so check the X server itself
            // before asking the compositor for the desktop.
            Err(ReplyError::X11Error(e))
                if e.error_kind == ErrorKind::Match
                    && conn
                        .query_extension(b"XWAYLAND")
                        .ok()
                        .and_then(|cookie| cookie.reply().ok())
                        .is_some_and(|ext| ext.present) =>
            {
                return Ok(compositor_shot(
                    wayland_capture()?,
                    (0.0, 0.0),
                    width.into(),
                ));
            }
            Err(e) => return Err(format!("couldn't capture the screen: {e}")),
        };
        if reply.data.len() < width as usize * height as usize * 4 {
            return Err(format!("unsupported X11 screen depth {}", reply.depth));
        }
        // 24/32-bit ZPixmap is BGRX in memory.
        let rgba = reply
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], 255])
            .collect();
        Ok(Shot {
            image: Image {
                width: width as u32,
                height: height as u32,
                rgba,
            },
            origin: (0.0, 0.0),
            scale: 1.0,
            captured: std::time::Instant::now(),
        })
    }

    pub(super) fn monitors() -> Vec<Rect> {
        let Ok((conn, screen)) = x11rb::connect(None) else {
            return Vec::new();
        };
        let root = &conn.setup().roots[screen];
        let monitors = conn
            .randr_get_monitors(root.root, true)
            .ok()
            .and_then(|c| c.reply().ok());
        match monitors {
            Some(reply) if !reply.monitors.is_empty() => reply
                .monitors
                .iter()
                .map(|m| Rect {
                    x: m.x as f64,
                    y: m.y as f64,
                    width: m.width as f64,
                    height: m.height as f64,
                })
                .collect(),
            _ => vec![Rect {
                x: 0.0,
                y: 0.0,
                width: root.width_in_pixels as f64,
                height: root.height_in_pixels as f64,
            }],
        }
    }
}

pub(super) fn monitors() -> Vec<Rect> {
    if !wayland() {
        return x11::monitors();
    }
    wayland_display::logical_outputs()
        .map(|outputs| {
            outputs
                .iter()
                .map(|o| Rect {
                    x: o.bounds.x as f64,
                    y: o.bounds.y as f64,
                    width: o.bounds.width as f64,
                    height: o.bounds.height as f64,
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn cursor() -> Result<(i32, i32), String> {
    if !wayland() {
        return x11_cursor::query_cursor_pos()
            .ok_or_else(|| "couldn't read the cursor position".to_string());
    }
    let env = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if env("HYPRLAND_INSTANCE_SIGNATURE") {
        // "123, 456"
        let out = run("hyprctl", &["cursorpos"])?;
        let mut parts = out.split(',').map(|p| p.trim().parse::<f64>());
        if let (Some(Ok(x)), Some(Ok(y))) = (parts.next(), parts.next()) {
            return Ok((x.round() as i32, y.round() as i32));
        }
    }
    if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"))
        && let Ok(out) = run("kdotool", &["getmouselocation"])
    {
        // "x:123 y:456 screen:0 window:{...}"
        let field = |name: &str| {
            out.split_whitespace()
                .find_map(|w| w.strip_prefix(name)?.parse::<f64>().ok())
        };
        if let (Some(x), Some(y)) = (field("x:"), field("y:")) {
            return Ok((x.round() as i32, y.round() as i32));
        }
    }
    // Elsewhere only Blockwork's own estimate exists (exact after a move).
    cursor_track::current().ok_or_else(|| {
        "this desktop doesn't share the cursor position; move the mouse with a block first"
            .to_string()
    })
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = if program == "kdotool" {
        crate::kwin::kdotool(args)
    } else {
        host_command(program).args(args).output()
    }
    .map_err(|e| format!("couldn't run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} failed"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xwayland_selection_uses_root_coordinates_for_compositor_pixels() {
        let shot = compositor_shot(Image::new(300, 150), (0.0, 0.0), 200);
        assert_eq!(shot.to_image(20.0, 10.0), (30, 15));
        let region = shot.region(20.0, 10.0, 60.0, 50.0).unwrap();
        assert_eq!((region.width, region.height), (90, 75));
    }

    #[test]
    fn parses_binary_ppm() {
        let mut data = b"P6\n# grim\n2 1\n255\n".to_vec();
        data.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let image = parse_ppm(&data).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.pixel(1, 0), [4, 5, 6]);
        assert!(parse_ppm(b"P3\n1 1\n255\n").is_err());
    }
}
