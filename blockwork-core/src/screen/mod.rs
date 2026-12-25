//! Reading the screen: pixel colors, image search and OCR, plus cursor and
//! monitor geometry.
//!
//! Every coordinate here is a *screen coordinate*: the same space the Move
//! mouse block's absolute mode uses (logical pixels on scaled displays,
//! except on Windows, where the daemon is DPI aware and they're physical).
//! Captures can be denser than that (physical pixels), so a [`Shot`] keeps
//! its origin and scale to map between the two.

mod damage;
mod find;
#[cfg(any(test, all(target_os = "linux", feature = "portal-stream")))]
mod hdr;
#[cfg(any(test, all(target_os = "linux", feature = "portal-stream")))]
mod held_stream;
pub mod image;
pub mod latest;
mod ocr;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(all(target_os = "linux", feature = "portal-stream"))]
mod portal_stream;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11_damage;

pub use find::{Match, find, find_all, find_detail};
pub use image::Image;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod platform {
    use super::{Rect, Shot};
    const MSG: &str = "reading the screen isn't supported on this platform";
    pub(super) const CHEAP_AREAS: bool = false;
    pub(super) fn capture() -> Result<Shot, String> {
        Err(MSG.into())
    }
    pub(super) fn capture_area(_: Rect, _native: bool) -> Option<Shot> {
        None
    }
    pub(super) fn monitors() -> Vec<Rect> {
        Vec::new()
    }
    pub(super) fn cursor() -> Result<(i32, i32), String> {
        Err(MSG.into())
    }
}

/// A rectangle in screen coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One capture of the whole desktop.
pub struct Shot {
    pub image: Image,
    /// Screen coordinates of the image's top-left pixel.
    pub origin: (f64, f64),
    /// Image pixels per screen unit (2 on a Retina display, 1.5 at 150%).
    pub scale: f64,
    /// When this frame was taken. A frame that is old by the time it is
    /// matched is a stale screen, not a screen that happens to look like that.
    pub captured: Instant,
}

impl Shot {
    /// The image pixel under screen point (`x`, `y`).
    pub fn to_image(&self, x: f64, y: f64) -> (i64, i64) {
        (
            ((x - self.origin.0) * self.scale).floor() as i64,
            ((y - self.origin.1) * self.scale).floor() as i64,
        )
    }

    /// The screen point at the middle of image pixel (`px`, `py`).
    pub fn to_screen(&self, px: f64, py: f64) -> (f64, f64) {
        (
            self.origin.0 + px / self.scale,
            self.origin.1 + py / self.scale,
        )
    }

    /// The part of the image under a screen rectangle, clipped to the image.
    pub fn region(&self, x: f64, y: f64, width: f64, height: f64) -> Result<Image, String> {
        self.crop(Rect {
            x,
            y,
            width,
            height,
        })
        .map(|shot| shot.image)
    }

    /// The part of this shot under a screen rectangle, clipped to the image,
    /// keeping the mapping back to screen coordinates.
    pub fn crop(&self, rect: Rect) -> Result<Shot, String> {
        let Rect {
            x,
            y,
            width,
            height,
        } = rect;
        let (x0, y0) = self.to_image(x, y);
        let (x1, y1) = self.to_image(x + width, y + height);
        let clip = |v: i64, max: u32| v.clamp(0, max as i64) as u32;
        let (x0, x1) = (
            clip(x0, self.image.width),
            clip(x1.max(x0 + 1), self.image.width),
        );
        let (y0, y1) = (
            clip(y0, self.image.height),
            clip(y1.max(y0 + 1), self.image.height),
        );
        if x1 <= x0 || y1 <= y0 {
            return Err(format!("the region {x},{y} {width}x{height} is off screen"));
        }
        Ok(Shot {
            image: self.image.crop(x0, y0, x1 - x0, y1 - y0),
            origin: self.to_screen(x0 as f64, y0 as f64),
            scale: self.scale,
            captured: self.captured,
        })
    }

    /// The screen point at the middle of the image.
    pub fn center(&self) -> (f64, f64) {
        self.to_screen(
            self.image.width as f64 / 2.0,
            self.image.height as f64 / 2.0,
        )
    }

    /// How long ago this frame was captured.
    pub fn age(&self) -> Duration {
        self.captured.elapsed()
    }
}

/// How long a capture is reused, so one expression reading several pixels
/// takes one screenshot.
const REUSE_FOR: Duration = Duration::from_millis(60);

/// How old a frame may be when a block matches against it. A live capture is
/// at most [`REUSE_FOR`] old, so anything past this means the screen stopped
/// being captured (a frozen or replayed source) rather than that it matched.
pub const MAX_FRAME_AGE: Duration = Duration::from_millis(2000);

static LAST: Mutex<Option<(Instant, Arc<Shot>)>> = Mutex::new(None);

/// Where captures come from. Normally the desktop, so a block reads what is
/// on screen now. A test installs its own source and vision works against
/// fixed frames instead.
pub trait FrameSource: Send + Sync {
    fn shot(&self) -> Result<Shot, String>;

    /// Whether this source still owns input focus, when it can verify that.
    fn focused(&self) -> Result<bool, String> {
        Err("This capture source cannot verify window focus".into())
    }
}

thread_local! {
    /// This thread's capture source (a test's fixed frames), if any. Thread
    /// local like [`SOURCE`] so one test can't change what another reads.
    static INSTALLED: std::cell::RefCell<Option<Arc<dyn FrameSource>>> =
        const { std::cell::RefCell::new(None) };
}

/// Installs a capture source for the calling thread, returning what it
/// replaced. `None` puts the desktop back. The source is asked for a frame on
/// every capture. Macro strands started here inherit the source.
pub fn set_frame_source(source: Option<Arc<dyn FrameSource>>) -> Option<Arc<dyn FrameSource>> {
    INSTALLED.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), source))
}

pub(crate) fn installed_source() -> Option<Arc<dyn FrameSource>> {
    INSTALLED.with(|slot| slot.borrow().clone())
}

thread_local! {
    /// The window this strand reads the screen from (`InWindow` in the
    /// background), so covered or off-screen windows still read right.
    static SOURCE: std::cell::RefCell<Option<crate::window::WindowRef>> = const { std::cell::RefCell::new(None) };
}

/// Makes this thread's screen reading come from one window alone, or with
/// `None`, from the desktop again. Returns what it replaces.
pub fn set_capture_source(
    window: Option<crate::window::WindowRef>,
) -> Option<crate::window::WindowRef> {
    SOURCE.with(|s| std::mem::replace(&mut *s.borrow_mut(), window))
}

/// The capture source window's contents, when this thread has one and the
/// desktop can draw it alone. Otherwise the desktop is read as usual,
/// which sees whatever covers the window.
fn source_shot() -> Option<Shot> {
    let window = SOURCE.with(|s| s.borrow().clone())?;
    capture_resolved(&window, true).ok().map(|(_, shot)| shot)
}

/// Captures only the selected window. A desktop screenshot is never used.
pub fn capture_window_only(window: &crate::window::WindowRef) -> Result<Shot, String> {
    capture_resolved(window, true).map(|(_, shot)| shot)
}

pub(crate) fn capture_resolved(
    window: &crate::window::WindowRef,
    native: bool,
) -> Result<(Rect, Shot), String> {
    let bounds = crate::window::bounds_of(window)?;
    #[cfg(target_os = "linux")]
    let shot = linux::capture_window(window, bounds, native);
    #[cfg(windows)]
    let shot = windows::capture_window(window, bounds, native);
    #[cfg(target_os = "macos")]
    let shot = macos::capture_window(window, bounds, native);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    let shot: Option<Shot> = {
        let _ = native;
        None
    };
    shot.map(|shot| (bounds, shot))
        .ok_or_else(|| "Couldn't capture the resolved window".into())
}

/// The current screen contents (reused for a few ms).
pub fn capture() -> Result<Arc<Shot>, String> {
    if let Some(source) = installed_source() {
        return Ok(Arc::new(source.shot()?));
    }
    if let Some(shot) = source_shot() {
        return Ok(Arc::new(shot));
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, shot)) = last.as_ref()
        && at.elapsed() < REUSE_FOR
    {
        return Ok(Arc::clone(shot));
    }
    let shot = Arc::new(platform::capture()?);
    *last = Some((Instant::now(), Arc::clone(&shot)));
    Ok(shot)
}

/// A fresh capture, ignoring the reuse window (the screen picker wants
/// what's there now).
pub fn capture_fresh() -> Result<Arc<Shot>, String> {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    capture()
}

/// What's under a screen rectangle: captured on its own where that's cheap,
/// otherwise cut from the shared desktop capture.
fn area(rect: Rect) -> Result<Shot, String> {
    if installed_source().is_some() {
        return capture()?.crop(rect);
    }
    if let Some(shot) = source_shot() {
        return shot.crop(rect);
    }
    if platform::CHEAP_AREAS
        && let Some(shot) = platform::capture_area(rect, true)
    {
        return Ok(shot);
    }
    capture()?.crop(rect)
}

/// The color at screen point (`x`, `y`) as `#rrggbb`.
pub fn pixel_color(x: f64, y: f64) -> Result<String, String> {
    let shot = area(Rect {
        x,
        y,
        width: 1.0,
        height: 1.0,
    })
    .map_err(|_| format!("{x},{y} is off screen"))?;
    let (px, py) = shot.to_image(x, y);
    if px < 0 || py < 0 || px >= shot.image.width as i64 || py >= shot.image.height as i64 {
        return Err(format!("{x},{y} is off screen"));
    }
    Ok(hex(shot.image.pixel(px as u32, py as u32)))
}

/// The average color of a screen rectangle as `#rrggbb`.
pub fn average_color(x: f64, y: f64, width: f64, height: f64) -> Result<String, String> {
    let region = area(Rect {
        x,
        y,
        width: width.max(1.0),
        height: height.max(1.0),
    })?
    .image;
    let mut sum = [0u64; 3];
    for px in region.rgba.as_chunks::<4>().0.iter() {
        for c in 0..3 {
            sum[c] += px[c] as u64;
        }
    }
    let n = (region.width as u64 * region.height as u64).max(1);
    Ok(hex([
        (sum[0] / n) as u8,
        (sum[1] / n) as u8,
        (sum[2] / n) as u8,
    ]))
}

/// Text read from a screen rectangle; an empty rectangle reads the whole screen.
pub fn read_text(x: f64, y: f64, width: f64, height: f64) -> Result<String, String> {
    let image = if width <= 0.0 || height <= 0.0 {
        capture()?.image.clone()
    } else {
        area(Rect {
            x,
            y,
            width,
            height,
        })?
        .image
    };
    ocr::read(&image)
}

/// Where `needle` is on screen (the screen point at its middle), if it is.
/// `tolerance` is 0-100: how different the pixels may be, in percent.
pub fn find_image(needle: &Image, tolerance: f64) -> Result<Option<(f64, f64)>, String> {
    find_image_in(needle, tolerance, None)
}

/// [`find_image`] within a screen rectangle (`None` for the whole screen).
pub fn find_image_in(
    needle: &Image,
    tolerance: f64,
    region: Option<Rect>,
) -> Result<Option<(f64, f64)>, String> {
    let shot = search_area(region)?;
    Ok(find(&shot.image, needle, tolerance).map(|(px, py)| middle(&shot, needle, px, py)))
}

/// [`find_image_in`] with the match detail: where its middle is and how
/// different its pixels are (0-255 per channel, on average).
pub fn find_image_in_detail(
    needle: &Image,
    tolerance: f64,
    region: Option<Rect>,
) -> Result<Option<ScreenMatch>, String> {
    let shot = search_area(region)?;
    Ok(find_detail(&shot.image, needle, tolerance).map(|m| {
        let (x, y) = middle(&shot, needle, m.x, m.y);
        ScreenMatch { x, y, diff: m.diff }
    }))
}

/// One place an image is on screen: the screen point at its middle, and
/// how different its pixels are (0-255 per channel, on average).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenMatch {
    pub x: f64,
    pub y: f64,
    pub diff: f64,
}

/// Every place `needle` is on screen, or in `region` of it, in reading
/// order: rows top to bottom, each left to right.
pub fn find_image_all(
    needle: &Image,
    tolerance: f64,
    region: Option<Rect>,
) -> Result<Vec<ScreenMatch>, String> {
    let shot = search_area(region)?;
    let mut matches = find_all(&shot.image, needle, tolerance);
    find::reading_order(&mut matches, needle.height);
    Ok(matches
        .into_iter()
        .map(|m| {
            let (x, y) = middle(&shot, needle, m.x, m.y);
            ScreenMatch { x, y, diff: m.diff }
        })
        .collect())
}

/// Best image block match, including common changes in display scale, and the
/// age of the frame it looked in so a caller can refuse a stale screen. The
/// age comes back even when nothing matched: a frozen frame makes "not there"
/// indistinguishable from a real miss.
pub(crate) fn find_scaled_image_in(
    needle: &Image,
    tolerance: f64,
    region: Option<Rect>,
) -> Result<(Option<(f64, f64)>, Duration), String> {
    let shot = search_area(region)?;
    let age = shot.age();
    Ok((
        find::find_scaled(&shot.image, needle, tolerance).map(|m| {
            let (x, y) = m.center();
            shot.to_screen(x, y)
        }),
        age,
    ))
}

/// [`find_scaled_image_in`] polled by one wait: keeps the frame and answer of
/// its last poll and searches only where the screen changed since. Damage is
/// per wait, since other blocks capture between its polls.
#[derive(Default)]
pub(crate) struct ImageWait {
    last: Option<(Arc<Shot>, Option<find::ScaledMatch>)>,
}

impl ImageWait {
    /// Same answer as [`find_scaled_image_in`]. Pass the same needle,
    /// tolerance and region on every poll.
    pub(crate) fn find(
        &mut self,
        needle: &Image,
        tolerance: f64,
        region: Option<Rect>,
    ) -> Result<(Option<(f64, f64)>, Duration), String> {
        let shot = search_area(region)?;
        let age = shot.age();
        let hit = match self.last.take() {
            Some((previous, last))
                if previous.origin == shot.origin && previous.scale == shot.scale =>
            {
                let damage = if Arc::ptr_eq(&previous, &shot) {
                    damage::Damage::none(shot.image.width, shot.image.height)
                } else {
                    damage::diff(&previous.image, &shot.image)
                };
                find::find_scaled_in_damage(&shot.image, needle, tolerance, &damage, last)
            }
            _ => find::find_scaled(&shot.image, needle, tolerance),
        };
        let at = hit.as_ref().map(|m| {
            let (x, y) = m.center();
            shot.to_screen(x, y)
        });
        self.last = Some((shot, hit));
        Ok((at, age))
    }
}

/// All image block matches at the original or a different display scale, and
/// the age of the frame they were found in.
pub(crate) fn find_scaled_image_all(
    needle: &Image,
    tolerance: f64,
    region: Option<Rect>,
) -> Result<(Vec<ScreenMatch>, Duration), String> {
    let shot = search_area(region)?;
    let age = shot.age();
    Ok((
        find::find_all_scaled(&shot.image, needle, tolerance)
            .into_iter()
            .map(|m| {
                let (px, py) = m.center();
                let (x, y) = shot.to_screen(px, py);
                ScreenMatch {
                    x,
                    y,
                    diff: m.hit.diff,
                }
            })
            .collect(),
        age,
    ))
}

/// The screen point of the first pixel within `tolerance` percent of
/// `color` (see [`color_distance`]), on screen or in `region` of it, reading
/// rows top to bottom.
pub fn find_color(
    color: [u8; 3],
    tolerance: f64,
    region: Option<Rect>,
) -> Result<Option<(f64, f64)>, String> {
    let shot = search_area(region)?;
    Ok(first_color(&shot.image, color, tolerance)
        .map(|(px, py)| shot.to_screen(px as f64 + 0.5, py as f64 + 0.5)))
}

/// The image pixel of the first match, in reading order.
fn first_color(image: &Image, color: [u8; 3], tolerance: f64) -> Option<(u32, u32)> {
    let width = image.width.max(1) as usize;
    image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .position(|px| color_distance([px[0], px[1], px[2]], color) <= tolerance)
        .map(|i| ((i % width) as u32, (i / width) as u32))
}

fn search_area(region: Option<Rect>) -> Result<Arc<Shot>, String> {
    match region {
        Some(rect) => area(rect).map(Arc::new),
        None => capture(),
    }
}

/// The screen point at the middle of `needle` placed at image pixel (`px`, `py`).
fn middle(shot: &Shot, needle: &Image, px: u32, py: u32) -> (f64, f64) {
    shot.to_screen(
        px as f64 + needle.width as f64 / 2.0,
        py as f64 + needle.height as f64 / 2.0,
    )
}

/// What's inside a matching window right now (the active window when
/// `pattern` is empty). Anything covering the window is captured too.
pub fn capture_window(pattern: &str, by: crate::window::MatchBy) -> Result<Shot, String> {
    window_shot(pattern, by, true)
}

/// [`capture_window`], but where it's cheaper the image may be at the
/// window's logical size instead of every physical pixel: plenty for a
/// detector, and a quarter of the work on a 2x screen.
pub fn capture_window_small(pattern: &str, by: crate::window::MatchBy) -> Result<Shot, String> {
    window_shot(pattern, by, false)
}

fn window_shot(pattern: &str, by: crate::window::MatchBy, native: bool) -> Result<Shot, String> {
    let bounds = window_bounds(pattern, by)?;
    if let Some(shot) = platform::capture_area(bounds, native) {
        return Ok(shot);
    }
    capture()?
        .crop(bounds)
        .map_err(|_| "the window is off screen".to_string())
}

/// How long a window lookup is reused: aiming captures the same window many
/// times a second, and each lookup is a compositor round trip.
const BOUNDS_TTL: std::time::Duration = std::time::Duration::from_millis(500);

fn window_bounds(pattern: &str, by: crate::window::MatchBy) -> Result<Rect, String> {
    use std::time::Instant;
    static LAST: Mutex<Option<(String, crate::window::MatchBy, Rect, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, b, rect, at)) = &*last
        && p == pattern
        && *b == by
        && at.elapsed() < BOUNDS_TTL
    {
        return Ok(*rect);
    }
    let rect = crate::window::bounds(pattern, by)?;
    *last = Some((pattern.to_string(), by, rect, Instant::now()));
    Ok(rect)
}

/// Every monitor, in screen coordinates.
pub fn monitors() -> Vec<Rect> {
    platform::monitors()
}

/// The box around every monitor.
pub fn desktop() -> Result<Rect, String> {
    let monitors = monitors();
    let first = monitors.first().ok_or("couldn't find any monitors")?;
    let (mut x0, mut y0, mut x1, mut y1) = (
        first.x,
        first.y,
        first.x + first.width,
        first.y + first.height,
    );
    for m in &monitors[1..] {
        x0 = x0.min(m.x);
        y0 = y0.min(m.y);
        x1 = x1.max(m.x + m.width);
        y1 = y1.max(m.y + m.height);
    }
    Ok(Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

thread_local! {
    /// The window this strand's coordinates count from (`UseCoordinates`),
    /// with the last place it was seen and when.
    static ORIGIN: std::cell::RefCell<Option<Origin>> = const { std::cell::RefCell::new(None) };
}

struct Origin {
    target: OriginTarget,
    seen: Option<(Instant, (f64, f64))>,
}

enum OriginTarget {
    Pattern(String, crate::window::MatchBy),
    /// A window found once (`InWindow`), followed by its id.
    Window(crate::window::WindowRef),
}

/// A strand's origin as it was, to put back with [`restore_origin`].
pub struct SavedOrigin(Option<Origin>);

/// Makes this thread's coordinates count from a resolved window until
/// [`restore_origin`] puts the old origin back.
pub fn set_origin_window(window: crate::window::WindowRef) -> SavedOrigin {
    ORIGIN.with(|o| {
        SavedOrigin(o.borrow_mut().replace(Origin {
            target: OriginTarget::Window(window),
            seen: None,
        }))
    })
}

/// Swaps in a pattern origin (or the screen's with `None`), keeping the old one.
pub fn swap_origin(window: Option<(String, crate::window::MatchBy)>) -> SavedOrigin {
    ORIGIN.with(|o| {
        SavedOrigin(std::mem::replace(
            &mut *o.borrow_mut(),
            window.map(|(pattern, by)| Origin {
                target: OriginTarget::Pattern(pattern, by),
                seen: None,
            }),
        ))
    })
}

pub fn restore_origin(saved: SavedOrigin) {
    ORIGIN.with(|o| *o.borrow_mut() = saved.0);
}

/// How long a window's position is reused before asking again.
const ORIGIN_FOR: Duration = Duration::from_millis(250);

/// Makes this thread's coordinates count from a window's top left, or
/// with `None`, from the screen's.
pub fn set_origin(window: Option<(String, crate::window::MatchBy)>) {
    ORIGIN.with(|o| {
        *o.borrow_mut() = window.map(|(pattern, by)| Origin {
            target: OriginTarget::Pattern(pattern, by),
            seen: None,
        })
    });
}

/// The screen point this thread's coordinates count from.
pub fn origin() -> Result<(f64, f64), String> {
    ORIGIN.with(|o| {
        let mut o = o.borrow_mut();
        let Some(origin) = o.as_mut() else {
            return Ok((0.0, 0.0));
        };
        if let Some((at, point)) = origin.seen
            && at.elapsed() < ORIGIN_FOR
        {
            return Ok(point);
        }
        let bounds = match &origin.target {
            OriginTarget::Pattern(pattern, by) => crate::window::bounds(pattern, *by)?,
            OriginTarget::Window(window) => crate::window::bounds_of(window)?,
        };
        let point = (bounds.x, bounds.y);
        origin.seen = Some((Instant::now(), point));
        Ok(point)
    })
}

/// A rectangle in this thread's coordinates, moved to screen coordinates.
pub fn from_origin(rect: Rect) -> Result<Rect, String> {
    let (ox, oy) = origin()?;
    Ok(Rect {
        x: rect.x + ox,
        y: rect.y + oy,
        ..rect
    })
}

/// The mouse cursor's screen position.
pub fn cursor() -> Result<(i32, i32), String> {
    platform::cursor()
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Parses `#rgb`, `#rrggbb` (the `#` is optional) or `r,g,b`.
pub fn parse_color(text: &str) -> Result<[u8; 3], String> {
    let text = text.trim();
    let bad = || format!("'{text}' isn't a color (use #rrggbb)");
    if text.contains(',') {
        let parts: Vec<u8> = text
            .split(',')
            .map(|p| p.trim().parse::<u8>())
            .collect::<Result<_, _>>()
            .map_err(|_| bad())?;
        return <[u8; 3]>::try_from(parts).map_err(|_| bad());
    }
    let digits = text.trim_start_matches('#');
    let channel = |s: &str| u8::from_str_radix(s, 16).map_err(|_| bad());
    match digits.len() {
        6 => Ok([
            channel(&digits[0..2])?,
            channel(&digits[2..4])?,
            channel(&digits[4..6])?,
        ]),
        3 => {
            let one = |i: usize| channel(&digits[i..i + 1]).map(|v| v * 17);
            Ok([one(0)?, one(1)?, one(2)?])
        }
        _ => Err(bad()),
    }
}

/// How far apart two colors are, 0 (same) to 100 (black vs white).
pub fn color_distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    let sq: f64 = (0..3).map(|i| (a[i] as f64 - b[i] as f64).powi(2)).sum();
    sq.sqrt() / (3.0f64 * 255.0 * 255.0).sqrt() * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires the two colored windows of the isolated KWin fixture"]
    fn kde_latest_frames_capture_the_resolved_window() {
        use crate::screen::latest::{CaptureOptions, LatestFrames, Watermark};
        use crate::window::{MatchBy, resolve};

        for (title, expected) in [
            ("Blockwork focus fixture A", [0x32_u8, 0x64, 0x6f]),
            ("Blockwork focus fixture B", [0xa4_u8, 0x5f, 0x32]),
        ] {
            let check_pixels = |image: &Image| {
                let offset = ((image.height / 2 * image.width + image.width / 2) * 4) as usize;
                let center = &image.rgba[offset..offset + 3];
                assert!(
                    center
                        .iter()
                        .zip(expected)
                        .all(|(actual, expected)| actual.abs_diff(expected) <= 5),
                    "{title}: expected {expected:?} at the center, got {center:?}"
                );
            };
            let window = resolve(title, MatchBy::Exact).unwrap();
            let bounds = crate::window::bounds_of(&window).unwrap();
            let after_time = Instant::now();
            let frames =
                LatestFrames::for_window(window.clone(), CaptureOptions::default()).unwrap();
            let deadline = after_time + Duration::from_secs(2);
            let mut watermark = Watermark {
                after_time: Some(after_time),
                ..Default::default()
            };
            for _ in 0..2 {
                let frame = frames
                    .wait(watermark, Duration::from_millis(300), deadline, || false)
                    .unwrap_or_else(|error| panic!("{title}: {error:?}"));
                assert_eq!(frame.meta.geometry.window, bounds);
                let image = &frame.shot.image;
                check_pixels(image);
                assert_eq!(frame.meta.geometry.scale, image.width as f64 / bounds.width);
                assert!(frame.meta.started > after_time);
                println!(
                    "{title}: {}x{} frame {} capture {:.1} ms",
                    image.width,
                    image.height,
                    frame.meta.key.sequence,
                    (frame.meta.finished - frame.meta.started).as_secs_f64() * 1000.0
                );
                watermark.after = Some(frame.meta.key);
            }
            let (native_bounds, native) = capture_resolved(&window, true).unwrap();
            assert_eq!(native_bounds, bounds);
            assert!(native.scale >= 1.0);
            check_pixels(&native.image);
            println!(
                "{title}: native {}x{} at scale {:.2}",
                native.image.width, native.image.height, native.scale
            );

            let region = Rect {
                x: 20.0,
                y: 10.0,
                width: 50.0,
                height: 30.0,
            };
            let options = CaptureOptions {
                region: Some(region),
                ..Default::default()
            };
            let cropped = LatestFrames::for_window(window, options)
                .unwrap()
                .wait(
                    Watermark::default(),
                    Duration::from_millis(300),
                    Instant::now() + Duration::from_secs(2),
                    || false,
                )
                .unwrap();
            let geometry = cropped.meta.geometry;
            assert_eq!(geometry.window, bounds);
            assert_eq!(
                geometry.crop,
                Rect {
                    x: bounds.x + region.x,
                    y: bounds.y + region.y,
                    ..region
                }
            );
            assert_eq!(
                geometry.image_size,
                (
                    (region.width * geometry.scale).round() as u32,
                    (region.height * geometry.scale).round() as u32
                )
            );
            check_pixels(&cropped.shot.image);
            println!(
                "{title}: crop {:?} at scale {:.2}",
                geometry.image_size, geometry.scale
            );
        }
    }

    #[test]
    fn first_color_reads_rows_in_order() {
        let mut rgba = vec![0u8; 3 * 2 * 4];
        // (2, 0) is near red, (1, 1) is exactly red.
        rgba[2 * 4..2 * 4 + 3].copy_from_slice(&[250, 5, 0]);
        rgba[(3 + 1) * 4..(3 + 1) * 4 + 3].copy_from_slice(&[255, 0, 0]);
        let image = Image {
            width: 3,
            height: 2,
            rgba,
        };
        assert_eq!(first_color(&image, [255, 0, 0], 0.0), Some((1, 1)));
        assert_eq!(first_color(&image, [255, 0, 0], 5.0), Some((2, 0)));
        assert_eq!(first_color(&image, [0, 0, 255], 5.0), None);
    }

    #[test]
    fn colors_parse_and_compare() {
        assert_eq!(parse_color("#ff8000"), Ok([255, 128, 0]));
        assert_eq!(parse_color("f80"), Ok([255, 136, 0]));
        assert_eq!(parse_color(" 1, 2, 3 "), Ok([1, 2, 3]));
        assert!(parse_color("red").is_err());
        assert_eq!(hex([255, 128, 0]), "#ff8000");
        assert_eq!(color_distance([0, 0, 0], [0, 0, 0]), 0.0);
        assert!((color_distance([0, 0, 0], [255, 255, 255]) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn shots_map_between_screen_and_image_pixels() {
        let shot = Shot {
            image: Image::new(300, 150),
            origin: (-100.0, 0.0),
            scale: 1.5,
            captured: Instant::now(),
        };
        assert_eq!(shot.to_image(-100.0, 0.0), (0, 0));
        assert_eq!(shot.to_image(0.0, 10.0), (150, 15));
        assert_eq!(shot.to_screen(150.0, 15.0), (0.0, 10.0));
        let region = shot.region(0.0, 0.0, 20.0, 10.0).unwrap();
        assert_eq!((region.width, region.height), (30, 15));
        assert!(shot.region(500.0, 500.0, 10.0, 10.0).is_err());
        // A crop hanging off the left edge starts at the image edge.
        let crop = shot
            .crop(Rect {
                x: -120.0,
                y: 10.0,
                width: 40.0,
                height: 20.0,
            })
            .unwrap();
        assert_eq!(crop.origin, (-100.0, 10.0));
        assert_eq!((crop.image.width, crop.image.height), (30, 30));
        assert_eq!(crop.center(), (-90.0, 20.0));
    }

    /// A 40x30 frame with a 4x4 red patch at (20, 10).
    fn probe_image() -> Image {
        let mut image = Image::new(40, 30);
        for y in 10..14 {
            for x in 20..24 {
                let i = ((y * image.width + x) * 4) as usize;
                image.rgba[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        image
    }

    /// Fixed frames of a chosen age, in place of the desktop.
    struct Fixed(Duration);

    impl FrameSource for Fixed {
        fn shot(&self) -> Result<Shot, String> {
            Ok(Shot {
                image: probe_image(),
                origin: (0.0, 0.0),
                scale: 1.0,
                captured: Instant::now() - self.0,
            })
        }
    }

    #[test]
    fn a_frame_source_replaces_the_desktop() {
        let replaced = set_frame_source(Some(Arc::new(Fixed(Duration::ZERO))));
        assert!(replaced.is_none(), "nothing was installed yet");
        let needle = probe_image().crop(20, 10, 4, 4);
        // Both the region path and the whole-screen path read the source.
        assert_eq!(
            find_image_in(&needle, 0.0, None).unwrap(),
            Some((22.0, 12.0))
        );
        assert_eq!(
            find_image_in(
                &needle,
                0.0,
                Some(Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 40.0,
                    height: 30.0,
                })
            )
            .unwrap(),
            Some((22.0, 12.0))
        );
        assert_eq!(pixel_color(21.0, 11.0).unwrap(), "#ff0000");
        set_frame_source(None);
    }

    #[test]
    fn a_frame_carries_the_age_of_its_capture() {
        set_frame_source(Some(Arc::new(Fixed(Duration::from_secs(10)))));
        let needle = probe_image().crop(20, 10, 4, 4);
        let (at, age) = find_scaled_image_in(&needle, 0.0, None).unwrap();
        assert!(at.is_some(), "the frame still contains the needle");
        assert!(age > MAX_FRAME_AGE, "and is old enough to refuse: {age:?}");
        set_frame_source(None);
    }
}

/// Real-desktop checks; run by hand with `--ignored` on a desktop session.
#[cfg(test)]
mod live {
    #[test]
    #[ignore]
    fn reads_the_real_screen() {
        let started = std::time::Instant::now();
        let shot = super::capture().unwrap();
        eprintln!(
            "capture {}x{} scale {} origin {:?} in {:?}",
            shot.image.width,
            shot.image.height,
            shot.scale,
            shot.origin,
            started.elapsed()
        );
        eprintln!("monitors {:?}", super::monitors());
        eprintln!("cursor {:?}", super::cursor());
        eprintln!("pixel {:?}", super::pixel_color(10.0, 10.0));
        if let Ok(path) = std::env::var("BLOCKWORK_TEST_OCR_CROP") {
            std::fs::write(
                path,
                shot.region(0.0, 0.0, 600.0, 120.0)
                    .unwrap()
                    .to_png()
                    .unwrap(),
            )
            .unwrap();
        }
        let needle = shot.region(20.0, 4.0, 90.0, 24.0).unwrap();
        let started = std::time::Instant::now();
        eprintln!(
            "find {:?} in {:?}",
            super::find_image(&needle, 5.0),
            started.elapsed()
        );
        let started = std::time::Instant::now();
        eprintln!(
            "text {:?} in {:?}",
            super::read_text(0.0, 0.0, 600.0, 120.0),
            started.elapsed()
        );
    }
}

/// Window checks against a test window titled `$BW_LIVE_WINDOW`; run by hand
/// with `--ignored`.
#[cfg(test)]
mod live_window {
    use crate::window::MatchBy;

    fn title() -> String {
        std::env::var("BW_LIVE_WINDOW").expect("set BW_LIVE_WINDOW to a test window's title")
    }

    /// Deterministic colors and text from scripts/macos/test-window.swift.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires the native fixture and the example color detector"]
    fn fixture_screen_blocks_and_detection_agree_on_coordinates() {
        use crate::detect::Detector;
        let title = title();
        let shot = super::capture_window_small(&title, MatchBy::Title).unwrap();
        let center = (
            shot.origin.0 + 320.0,
            shot.origin.1 + shot.image.height as f64 / shot.scale - 220.0,
        );
        assert_eq!(super::pixel_color(center.0, center.1).unwrap(), "#ff0000");
        assert_eq!(
            super::average_color(center.0 - 10.0, center.1 - 10.0, 20.0, 20.0).unwrap(),
            "#ff0000"
        );
        let mut needle = super::Image::new(16, 16);
        for pixel in needle.rgba.as_chunks_mut::<4>().0.iter_mut() {
            pixel.copy_from_slice(&[255, 0, 0, 255]);
        }
        let at = super::find(&shot.image, &needle, 0.0).expect("red marker must be searchable");
        let at = shot.to_screen(at.0 as f64, at.1 as f64);
        assert!(
            (at.0 - (center.0 - 40.0)).abs() <= 1.0,
            "{at:?}, {center:?}"
        );
        assert!(
            (at.1 - (center.1 - 40.0)).abs() <= 1.0,
            "{at:?}, {center:?}"
        );
        let text = super::read_text(shot.origin.0, shot.origin.1, 640.0, 150.0).unwrap();
        assert!(
            text.contains("BLOCKWORK MACOS 12345"),
            "Vision returned {text:?}"
        );
        let url = std::env::var("BLOCKWORK_TEST_DETECTOR").expect("set BLOCKWORK_TEST_DETECTOR");
        let found = crate::detect::http::HttpDetector::new(&url)
            .unwrap()
            .detect(&shot.image)
            .unwrap();
        assert!(
            found.iter().filter(|d| d.label == "player").any(|d| {
                let detected = shot.to_screen(d.center().0, d.center().1);
                (detected.0 - center.0).abs() <= 1.0
                    && (detected.1 - center.1).abs() <= 1.0
                    && (d.w / shot.scale - 80.0).abs() <= 1.0
                    && (d.h / shot.scale - 80.0).abs() <= 1.0
            }),
            "detections {found:?} must include the 80x80 marker centered at {center:?}"
        );
    }

    #[test]
    #[ignore]
    fn window_bounds() {
        let started = std::time::Instant::now();
        eprintln!(
            "bounds {:?} in {:?}",
            crate::window::bounds(&title(), MatchBy::Title),
            started.elapsed()
        );
    }

    #[test]
    #[ignore]
    fn window_capture_rate() {
        let title = title();
        for _ in 0..10 {
            let started = std::time::Instant::now();
            let shot = super::capture_window(&title, MatchBy::Title).unwrap();
            eprintln!(
                "capture_window {}x{} origin {:?} scale {} in {:?}",
                shot.image.width,
                shot.image.height,
                shot.origin,
                shot.scale,
                started.elapsed()
            );
        }
        // Where pure red sits, to check the crop against a centered red marker.
        let shot = super::capture_window(&title, MatchBy::Title).unwrap();
        let (w, h) = (shot.image.width, shot.image.height);
        let red: Vec<(u32, u32)> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| shot.image.pixel(x, y) == [255, 0, 0])
            .collect();
        if let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
            red.iter().map(|p| p.0).min(),
            red.iter().map(|p| p.0).max(),
            red.iter().map(|p| p.1).min(),
            red.iter().map(|p| p.1).max(),
        ) {
            let marker = shot.to_screen((x0 + x1 + 1) as f64 / 2.0, (y0 + y1 + 1) as f64 / 2.0);
            eprintln!(
                "red marker center {marker:?}, window center {:?}",
                shot.center()
            );
        }
    }
}
