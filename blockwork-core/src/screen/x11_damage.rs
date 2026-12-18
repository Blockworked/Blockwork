//! X11 desktop captures that re-read only what the server reports as changed
//! (DAMAGE on the root window), patching a kept copy of the last frame.
//!
//! Some drivers and compositors under-report damage, so a full read once a
//! second checks the patched copy, and any change it missed turns damage
//! tracking off for the rest of the session.

use super::Image;
use super::damage::{Area, diff};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::xfixes::{ConnectionExt as _, Region};
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, Rectangle, Window};
use x11rb::rust_connection::RustConnection;

/// How often a full read checks the patched frame.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// More changed rectangles than this are read as their bounding box.
const MAX_RECTS: usize = 64;

enum State {
    Untried,
    /// Unsupported here, or the server missed a change.
    Off,
    On(Box<Tracker>),
}

static STATE: Mutex<State> = Mutex::new(State::Untried);

/// The whole root window as RGBA, or `None` to capture the usual way.
pub(super) fn capture() -> Option<Image> {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(*state, State::Untried) {
        *state = Tracker::new().map_or(State::Off, |t| State::On(Box::new(t)));
        if let State::On(tracker) = &*state {
            return Some(tracker.image.clone());
        }
    }
    let State::On(tracker) = &mut *state else {
        return None;
    };
    match tracker.next() {
        Ok(Some(image)) => Some(image),
        // Damage missed a change: never trust it again this session.
        Ok(None) => {
            *state = State::Off;
            None
        }
        // A dropped connection or a resized screen: start over next time.
        Err(_) => {
            *state = State::Untried;
            None
        }
    }
}

struct Tracker {
    conn: RustConnection,
    root: Window,
    damage: u32,
    region: Region,
    image: Image,
    checked: Instant,
}

impl Tracker {
    fn new() -> Option<Tracker> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots[screen].root;
        // Rootless Xwayland can't read the root; the caller goes to Wayland.
        let xwayland = conn
            .query_extension(b"XWAYLAND")
            .ok()?
            .reply()
            .ok()?
            .present;
        if xwayland {
            return None;
        }
        conn.damage_query_version(1, 1).ok()?.reply().ok()?;
        conn.xfixes_query_version(5, 0).ok()?.reply().ok()?;
        let region = conn.generate_id().ok()?;
        conn.xfixes_create_region(region, &[]).ok()?.check().ok()?;
        let damage = conn.generate_id().ok()?;
        conn.damage_create(damage, root, ReportLevel::NON_EMPTY)
            .ok()?
            .check()
            .ok()?;
        let image = read(&conn, root, None)?;
        Some(Tracker {
            conn,
            root,
            damage,
            region,
            image,
            checked: Instant::now(),
        })
    }

    /// The next frame, or `None` when the check found a change damage missed.
    fn next(&mut self) -> Result<Option<Image>, String> {
        let changed = self.take_damage()?;
        for area in &changed {
            let part = read(&self.conn, self.root, Some(*area)).ok_or("couldn't read a change")?;
            patch(&mut self.image, &part, *area);
        }
        if self.checked.elapsed() >= CHECK_EVERY {
            self.checked = Instant::now();
            let geometry = self
                .conn
                .get_geometry(self.root)
                .map_err(|e| e.to_string())?
                .reply()
                .map_err(|e| e.to_string())?;
            if (u32::from(geometry.width), u32::from(geometry.height))
                != (self.image.width, self.image.height)
            {
                return Err("the screen size changed".into());
            }
            let full = read(&self.conn, self.root, None).ok_or("couldn't read the screen")?;
            // Changes after the subtract above are in `full` but not yet in
            // the copy; only a difference outside them is a miss.
            let since = self.take_damage()?;
            let missed = diff(&self.image, &full)
                .areas
                .iter()
                .any(|a| !since.iter().any(|s| s.intersects(a)));
            self.image = full;
            if missed {
                return Ok(None);
            }
        }
        Ok(Some(self.image.clone()))
    }

    /// Changed areas since the last call, clipped to the frame.
    fn take_damage(&self) -> Result<Vec<Area>, String> {
        let conn = &self.conn;
        // NonEmpty sends one event per cycle; nothing reads them.
        while let Ok(Some(_)) = conn.poll_for_event() {}
        conn.damage_subtract(self.damage, 0u32, self.region)
            .map_err(|e| e.to_string())?;
        let reply = conn
            .xfixes_fetch_region(self.region)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        let rects = if reply.rectangles.len() > MAX_RECTS {
            vec![reply.extents]
        } else {
            reply.rectangles
        };
        Ok(rects
            .iter()
            .filter_map(|r| clip(r, self.image.width, self.image.height))
            .collect())
    }
}

fn clip(r: &Rectangle, width: u32, height: u32) -> Option<Area> {
    let (x0, y0) = (i32::from(r.x).max(0) as u32, i32::from(r.y).max(0) as u32);
    let x1 = (i32::from(r.x) + i32::from(r.width)).clamp(0, width as i32) as u32;
    let y1 = (i32::from(r.y) + i32::from(r.height)).clamp(0, height as i32) as u32;
    (x1 > x0 && y1 > y0).then_some(Area {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// `area` of the root window (all of it for `None`) as RGBA.
fn read(conn: &RustConnection, root: Window, area: Option<Area>) -> Option<Image> {
    let area = match area {
        Some(area) => area,
        None => {
            let geometry = conn.get_geometry(root).ok()?.reply().ok()?;
            Area {
                x: 0,
                y: 0,
                width: geometry.width.into(),
                height: geometry.height.into(),
            }
        }
    };
    let reply = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            root,
            area.x as i16,
            area.y as i16,
            area.width as u16,
            area.height as u16,
            !0,
        )
        .ok()?
        .reply()
        .ok()?;
    if reply.data.len() < area.width as usize * area.height as usize * 4 {
        return None;
    }
    // 24/32-bit ZPixmap is BGRX in memory.
    let rgba = reply
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], 255])
        .collect();
    Some(Image {
        width: area.width,
        height: area.height,
        rgba,
    })
}

fn patch(image: &mut Image, part: &Image, at: Area) {
    let row = part.width as usize * 4;
    for y in 0..part.height as usize {
        let to = ((at.y as usize + y) * image.width as usize + at.x as usize) * 4;
        image.rgba[to..to + row].copy_from_slice(&part.rgba[y * row..(y + 1) * row]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_clipped_to_the_frame() {
        let r = Rectangle {
            x: -10,
            y: 5,
            width: 30,
            height: 400,
        };
        assert_eq!(
            clip(&r, 100, 50),
            Some(Area {
                x: 0,
                y: 5,
                width: 20,
                height: 45
            })
        );
        let off = Rectangle {
            x: 120,
            y: 0,
            width: 5,
            height: 5,
        };
        assert_eq!(clip(&off, 100, 50), None);
    }

    #[test]
    fn a_patch_lands_where_it_changed() {
        let mut image = Image::new(8, 4);
        let mut part = Image::new(2, 2);
        part.rgba.fill(7);
        let at = Area {
            x: 3,
            y: 1,
            width: 2,
            height: 2,
        };
        patch(&mut image, &part, at);
        assert_eq!(image.pixel(3, 1), [7, 7, 7]);
        assert_eq!(image.pixel(4, 2), [7, 7, 7]);
        assert_eq!(image.pixel(2, 1), [0, 0, 0]);
        assert_eq!(image.pixel(5, 2), [0, 0, 0]);
    }
}
