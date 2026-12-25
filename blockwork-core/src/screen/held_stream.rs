//! What a held screen stream keeps and when it may be used, apart from
//! PipeWire and the portal so it can be tested without a desktop.

use super::Image;
use super::damage::Area;
use super::hdr::{Color, Converter};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// x, y, width and height in logical pixels.
pub type Bounds = (i32, i32, i32, i32);

/// How long an unused share stays open.
const IDLE: Duration = Duration::from_secs(30);
/// How long to leave a stream alone after it failed.
const RETRY: Duration = Duration::from_secs(60);

/// Why a stream ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// Nobody read it for a while.
    Idle,
    /// The user said no, or stopped sharing. Asking again would nag.
    Refused,
    /// The monitor's place, size or shape is no longer what was shared.
    Changed,
    /// It can't stand in for the desktop.
    Unusable(String),
    Failed(String),
}

impl std::fmt::Display for Ended {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ended::Idle => f.write_str("nothing used it"),
            Ended::Refused => f.write_str("sharing was refused or stopped"),
            Ended::Changed => f.write_str("the monitor layout changed"),
            Ended::Unusable(why) | Ended::Failed(why) => f.write_str(why),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Off,
    /// Asking the portal, or streaming.
    On,
    RetryAt(Instant),
    GaveUp,
}

/// A stream's frame layout. A pixel is a little-endian `u32` with red, green
/// and blue at `shifts`, `bits` wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub shifts: [u32; 3],
    pub bits: u32,
    pub color: Color,
}

/// One buffer from the stream.
pub struct Incoming<'a> {
    pub bytes: &'a [u8],
    pub stride: usize,
    pub seq: Option<u64>,
    /// Frames are missing before this one, or its header says it's damaged.
    pub gap: bool,
    /// What changed since the frame before. `None` when unknown.
    pub damage: Option<Vec<Area>>,
}

pub struct Held {
    status: Status,
    /// The monitor's place, once the portal says.
    place: Option<Bounds>,
    /// The stream has stood in for the desktop at least once.
    matched: bool,
    /// The portal gave a token, so opening it again shows no dialog.
    restorable: bool,
    last_used: Instant,
    release: Option<Ended>,
    layout: Option<Layout>,
    /// Set when the pixels aren't sRGB bytes.
    converter: Option<Converter>,
    streaming: bool,
    image: Option<Arc<Image>>,
    seq: Option<u64>,
}

impl Held {
    pub fn new(now: Instant) -> Self {
        Held {
            status: Status::Off,
            place: None,
            matched: false,
            restorable: false,
            last_used: now,
            release: None,
            layout: None,
            converter: None,
            streaming: false,
            image: None,
            seq: None,
        }
    }

    /// The newest frame when the stream covers all of `desktop`, which is
    /// `None` when one monitor can't. The second value asks the caller to
    /// start the stream.
    pub fn take(&mut self, desktop: Option<Bounds>, now: Instant) -> (Option<Arc<Image>>, bool) {
        let Some(desktop) = desktop else {
            if self.status == Status::On {
                self.release.get_or_insert(Ended::Changed);
            }
            return (None, false);
        };
        self.last_used = now;
        match self.status {
            Status::GaveUp => return (None, false),
            Status::RetryAt(at) if now < at => return (None, false),
            Status::Off | Status::RetryAt(_) => {
                self.status = Status::On;
                return (None, true);
            }
            Status::On => {}
        }
        let Some(place) = self.place else {
            return (None, false);
        };
        if place != desktop {
            let ended = if self.matched {
                Ended::Changed
            } else {
                Ended::Unusable("the shared monitor isn't the whole desktop".into())
            };
            self.release.get_or_insert(ended);
            return (None, false);
        }
        self.matched = true;
        (self.image.clone().filter(|i| fits(i, desktop)), false)
    }

    /// Whether the next start is expected to skip the dialog.
    pub fn set_restorable(&mut self, restorable: bool) {
        self.restorable = restorable;
    }

    pub fn opened(&mut self, place: Bounds) {
        self.place = Some(place);
    }

    /// Why the stream should end now, if it should.
    pub fn should_end(&mut self, now: Instant) -> Option<Ended> {
        // Without a token, letting go would bring the dialog back.
        let idle = self.restorable && now.duration_since(self.last_used) >= IDLE;
        self.release.take().or(idle.then_some(Ended::Idle))
    }

    pub fn ended(&mut self, why: &Ended, now: Instant) {
        let status = match why {
            Ended::Idle => Status::Off,
            Ended::Changed | Ended::Failed(_) if self.restorable => Status::RetryAt(now + RETRY),
            _ => Status::GaveUp,
        };
        *self = Held {
            status,
            restorable: self.restorable,
            ..Held::new(now)
        };
    }

    /// The compositor pauses a stream it isn't drawing, so the kept frame may
    /// be old. The first frame after it is copied whole.
    pub fn set_streaming(&mut self, streaming: bool) {
        self.streaming = streaming;
        if !streaming {
            self.forget();
        }
    }

    /// A new format starts over from a full frame. A new size means the
    /// monitor changed, and its place along with it.
    pub fn set_layout(&mut self, layout: Result<Layout, String>) {
        self.forget();
        match layout {
            Ok(layout) => {
                let size = |l: Layout| (l.width, l.height);
                if self.layout.is_some_and(|old| size(old) != size(layout)) {
                    self.release.get_or_insert(Ended::Changed);
                }
                if self.layout.map(|old| (old.color, old.bits)) != Some((layout.color, layout.bits))
                {
                    self.converter = Converter::new(layout.color, layout.bits);
                }
                self.layout = Some(layout);
            }
            Err(why) => {
                self.layout = None;
                self.release.get_or_insert(Ended::Unusable(why));
            }
        }
    }

    pub fn layout(&self) -> Option<Layout> {
        self.layout
    }

    /// Drops the kept frame, whose contents are no longer known.
    pub fn forget(&mut self) {
        self.image = None;
        self.seq = None;
    }

    /// Copies what changed into the kept frame, or all of it when frames are
    /// missing in between. A frame that can't be read drops the kept one, so
    /// an old picture never passes for the current one.
    pub fn frame(&mut self, mut frame: Incoming) {
        let Some(layout) = self.layout.filter(|_| self.streaming) else {
            return self.forget();
        };
        let (width, height) = (layout.width, layout.height);
        let follows = !frame.gap
            && matches!((self.seq, frame.seq), (Some(last), Some(seq)) if seq == last.wrapping_add(1));
        let kept = self
            .image
            .take()
            .filter(|i| follows && (i.width, i.height) == (width, height));
        self.seq = frame.seq;
        let areas = match (&kept, frame.damage.take()) {
            (Some(_), Some(areas)) if !areas.is_empty() => areas,
            _ => vec![Area {
                x: 0,
                y: 0,
                width,
                height,
            }],
        };
        let mut image = kept.unwrap_or_else(|| Arc::new(Image::new(width, height)));
        let pixels = Arc::make_mut(&mut image);
        if areas
            .into_iter()
            .all(|area| copy(&frame, layout, self.converter.as_ref(), pixels, area))
        {
            self.image = Some(image);
        } else {
            self.forget();
        }
    }
}

/// Whether the frame has the desktop's shape. A rotated or half-changed
/// monitor doesn't.
fn fits(image: &Image, (_, _, width, height): Bounds) -> bool {
    let (x, y) = (
        f64::from(image.width) / f64::from(width),
        f64::from(image.height) / f64::from(height),
    );
    width > 0 && height > 0 && (x - y).abs() <= 0.01 * x
}

/// The part of a damage rectangle inside the frame.
pub fn clip((x, y, w, h): (i32, i32, u32, u32), width: u32, height: u32) -> Option<Area> {
    let (x0, y0) = (x.max(0) as u32, y.max(0) as u32);
    let x1 = (i64::from(x) + i64::from(w)).clamp(0, width.into()) as u32;
    let y1 = (i64::from(y) + i64::from(h)).clamp(0, height.into()) as u32;
    (x1 > x0 && y1 > y0).then(|| Area {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// Copies `area` into `image` as sRGB. False when the buffer is too short.
fn copy(
    frame: &Incoming,
    layout: Layout,
    converter: Option<&Converter>,
    image: &mut Image,
    area: Area,
) -> bool {
    let width = image.width as usize;
    if frame.stride < width * 4 {
        return false;
    }
    let mask = (1 << layout.bits) - 1;
    // Neighbours are often the same, which saves converting them again.
    let mut last = (0, [0, 0, 0, 255]);
    if let Some(converter) = converter {
        let [r, g, b] = converter.pixel([0; 3]);
        last.1 = [r, g, b, 255];
    }
    for y in area.y as usize..(area.y + area.height) as usize {
        let from = y * frame.stride + area.x as usize * 4;
        let Some(row) = frame.bytes.get(from..from + area.width as usize * 4) else {
            return false;
        };
        let to = (y * width + area.x as usize) * 4;
        let pixels = image.rgba[to..to + row.len()]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(row.as_chunks::<4>().0);
        if let Some(converter) = converter {
            for (d, s) in pixels {
                let word = u32::from_le_bytes(*s);
                if word != last.0 {
                    let values = layout.shifts.map(|shift| (word >> shift & mask) as usize);
                    let [r, g, b] = converter.pixel(values);
                    last = (word, [r, g, b, 255]);
                }
                *d = last.1;
            }
        } else {
            let [r, g, b] = layout.shifts;
            for (d, s) in pixels {
                let word = u32::from_le_bytes(*s);
                *d = [(word >> r) as u8, (word >> g) as u8, (word >> b) as u8, 255];
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::hdr::{Primaries, Transfer};
    use super::*;

    const DESKTOP: Bounds = (0, 0, 4, 2);
    const BGR: Layout = Layout {
        width: 4,
        height: 2,
        shifts: [16, 8, 0],
        bits: 8,
        color: Color::SRGB,
    };
    const STRIDE: usize = 20;

    fn pixels(color: [u8; 3]) -> Vec<u8> {
        let [r, g, b] = color;
        let mut bytes = Vec::new();
        for _ in 0..2 {
            bytes.extend([b, g, r, 0].repeat(4));
            bytes.extend([9; 4]);
        }
        bytes
    }

    fn frame(bytes: &[u8], seq: u64, damage: Option<Vec<Area>>) -> Incoming<'_> {
        Incoming {
            bytes,
            stride: STRIDE,
            seq: Some(seq),
            gap: false,
            damage,
        }
    }

    fn corner() -> Option<Vec<Area>> {
        Some(vec![Area {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        }])
    }

    /// A stream that is open, streaming and has shown red.
    fn open(now: Instant) -> Held {
        let mut held = Held::new(now);
        assert_eq!(held.take(Some(DESKTOP), now), (None, true));
        held.set_restorable(true);
        held.opened(DESKTOP);
        held.set_layout(Ok(BGR));
        held.set_streaming(true);
        held.frame(frame(&pixels([255, 0, 0]), 1, None));
        held
    }

    fn shown(held: &mut Held, now: Instant) -> Option<[[u8; 3]; 2]> {
        let (image, start) = held.take(Some(DESKTOP), now);
        assert!(!start);
        image.map(|i| [i.pixel(0, 0), i.pixel(3, 1)])
    }

    #[test]
    fn damage_is_clipped_to_the_frame() {
        assert_eq!(
            clip((-4, 2, 10, 100), 20, 10),
            Some(Area {
                x: 0,
                y: 2,
                width: 6,
                height: 8
            })
        );
        assert_eq!(clip((25, 0, 4, 4), 20, 10), None);
    }

    #[test]
    fn only_damage_is_copied_until_a_frame_is_missing() {
        const RED: [u8; 3] = [255, 0, 0];
        const BLUE: [u8; 3] = [0, 0, 255];
        const GREEN: [u8; 3] = [0, 255, 0];
        let now = Instant::now();
        let mut held = open(now);
        assert_eq!(shown(&mut held, now), Some([RED, RED]));
        held.frame(frame(&pixels(BLUE), 2, corner()));
        assert_eq!(shown(&mut held, now), Some([BLUE, RED]));
        // Frame 3 never came, so its damage is unknown.
        held.frame(frame(&pixels(GREEN), 4, corner()));
        assert_eq!(shown(&mut held, now), Some([GREEN, GREEN]));
        held.frame(Incoming {
            gap: true,
            ..frame(&pixels(RED), 5, corner())
        });
        assert_eq!(shown(&mut held, now), Some([RED, RED]));
        // No header: nothing says what came before.
        held.frame(Incoming {
            seq: None,
            ..frame(&pixels(BLUE), 0, corner())
        });
        assert_eq!(shown(&mut held, now), Some([BLUE, BLUE]));
    }

    #[test]
    fn a_reader_keeps_its_frame_while_the_next_one_arrives() {
        let now = Instant::now();
        let mut held = open(now);
        let first = held.take(Some(DESKTOP), now).0.unwrap();
        held.frame(frame(&pixels([0, 0, 255]), 2, corner()));
        assert_eq!(first.pixel(0, 0), [255, 0, 0]);
    }

    #[test]
    fn an_unreadable_frame_or_a_pause_drops_the_old_picture() {
        let now = Instant::now();
        let mut held = open(now);
        held.frame(frame(&pixels([0, 0, 255])[..30], 2, None));
        assert_eq!(shown(&mut held, now), None);
        held.frame(frame(&pixels([0, 0, 255]), 3, corner()));
        assert_eq!(shown(&mut held, now), Some([[0, 0, 255]; 2]));

        held.set_streaming(false);
        assert_eq!(shown(&mut held, now), None);
        held.set_streaming(true);
        assert_eq!(shown(&mut held, now), None);
        held.frame(frame(&pixels([0, 255, 0]), 4, corner()));
        assert_eq!(shown(&mut held, now), Some([[0, 255, 0]; 2]));

        held.frame(Incoming {
            stride: 8,
            ..frame(&pixels([0, 0, 255]), 5, None)
        });
        assert_eq!(shown(&mut held, now), None);
        assert_eq!(held.should_end(now), None);
    }

    #[test]
    fn a_resize_ends_the_stream_and_it_opens_again_later() {
        let now = Instant::now();
        let mut held = open(now);
        // The same size in another format carries on.
        held.set_layout(Ok(Layout {
            shifts: [0, 8, 16],
            ..BGR
        }));
        assert_eq!(held.should_end(now), None);
        let wider = Layout { width: 8, ..BGR };
        held.set_layout(Ok(wider));
        assert_eq!(held.layout(), Some(wider));
        assert_eq!(shown(&mut held, now), None);
        assert_eq!(held.should_end(now), Some(Ended::Changed));
        held.ended(&Ended::Changed, now);
        assert_eq!(held.take(Some(DESKTOP), now), (None, false));
        assert_eq!(held.take(Some(DESKTOP), now + RETRY), (None, true));
    }

    #[test]
    fn a_rotated_frame_is_not_used() {
        let now = Instant::now();
        let mut held = open(now);
        held.set_layout(Ok(Layout {
            width: 2,
            height: 4,
            ..BGR
        }));
        held.frame(Incoming {
            stride: 8,
            ..frame(&[0; 32], 2, None)
        });
        assert!(held.image.is_some());
        assert_eq!(shown(&mut held, now), None);
    }

    #[test]
    fn a_refused_or_stopped_share_is_not_asked_for_again() {
        let now = Instant::now();
        let later = now + RETRY * 100;
        let hdr = Ended::Unusable("HDR".into());
        for why in [Ended::Refused, hdr] {
            let mut held = open(now);
            held.ended(&why, now);
            assert_eq!(held.take(Some(DESKTOP), later), (None, false), "{why:?}");
        }
        // A failure is tried again only when that needs no dialog.
        for (restorable, start) in [(true, true), (false, false)] {
            let mut held = open(now);
            held.set_restorable(restorable);
            held.ended(&Ended::Failed("gone".into()), now);
            assert_eq!(held.take(Some(DESKTOP), now), (None, false));
            assert_eq!(held.take(Some(DESKTOP), later), (None, start));
        }
    }

    #[test]
    fn an_unused_share_closes_only_if_it_can_come_back_quietly() {
        let now = Instant::now();
        let mut held = open(now);
        assert_eq!(held.should_end(now + IDLE / 2), None);
        assert!(shown(&mut held, now + IDLE / 2).is_some());
        assert_eq!(held.should_end(now + IDLE), None);
        assert_eq!(held.should_end(now + IDLE * 2), Some(Ended::Idle));
        held.set_restorable(false);
        assert_eq!(held.should_end(now + IDLE * 2), None);
        held.set_restorable(true);
        held.ended(&Ended::Idle, now);
        assert_eq!(held.take(Some(DESKTOP), now), (None, true));
    }

    #[test]
    fn one_monitor_of_several_never_opens_a_share() {
        let now = Instant::now();
        let mut held = Held::new(now);
        assert_eq!(held.take(None, now), (None, false));
        assert_eq!(held.status, Status::Off);
        // A second monitor plugged in later ends it.
        let mut held = open(now);
        assert_eq!(held.take(None, now), (None, false));
        assert_eq!(held.should_end(now), Some(Ended::Changed));
        // Sharing something other than the desktop is a dead end.
        let mut held = Held::new(now);
        assert!(held.take(Some(DESKTOP), now).1);
        held.opened((0, 0, 2, 2));
        assert_eq!(held.take(Some(DESKTOP), now), (None, false));
        assert!(matches!(held.should_end(now), Some(Ended::Unusable(_))));
    }

    const HDR: Layout = Layout {
        width: 4,
        height: 2,
        shifts: [20, 10, 0],
        bits: 10,
        color: Color {
            transfer: Transfer::Pq,
            primaries: Primaries::Bt2020,
            limited: false,
        },
    };

    #[test]
    fn hdr_frames_become_srgb() {
        let now = Instant::now();
        let mut held = open(now);
        // Turning HDR on keeps the size, so the stream carries on.
        held.set_layout(Ok(HDR));
        assert_eq!(held.should_end(now), None);
        assert_eq!(shown(&mut held, now), None);
        // SDR white with the two spare bits set, then half of it.
        let white = (3 << 30 | 594 << 20 | 594 << 10 | 594_u32).to_le_bytes();
        let grey = (438 << 20 | 438 << 10 | 438_u32).to_le_bytes();
        let row = [white, grey, grey, white, [9; 4]].concat();
        held.frame(frame(&row.repeat(2), 1, None));
        let (image, _) = held.take(Some(DESKTOP), now);
        let image = image.unwrap();
        assert_eq!(image.pixel(0, 0), [255; 3]);
        assert!(image.pixel(1, 1).iter().all(|c| c.abs_diff(128) <= 1));
        assert_eq!(image.pixel(3, 1), [255; 3]);
        // And turning it off goes back to plain bytes.
        held.set_layout(Ok(BGR));
        held.frame(frame(&pixels([200, 100, 50]), 2, None));
        assert_eq!(shown(&mut held, now), Some([[200, 100, 50]; 2]));
    }

    #[test]
    #[ignore = "timing: needs optimized code and a quiet computer"]
    fn time_a_laptop_sized_frame() {
        let (width, height) = (2560, 1600);
        let size = Layout {
            width,
            height,
            ..BGR
        };
        let hlg = Color {
            transfer: Transfer::Hlg,
            ..HDR.color
        };
        // Noise is the worst case: no two neighbours are the same.
        let mut seed = 1_u32;
        let noise: Vec<u8> = (0..width * height)
            .flat_map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                seed.to_le_bytes()
            })
            .collect();
        // A desktop is mostly flat: runs of 16 equal pixels.
        let flat: Vec<u8> = noise
            .as_chunks::<4>()
            .0
            .iter()
            .step_by(16)
            .flat_map(|pixel| pixel.repeat(16))
            .collect();
        let damage = Area {
            x: 100,
            y: 100,
            width: 200,
            height: 100,
        };
        for (name, layout) in [
            ("8-bit sRGB", size),
            (
                "10-bit PQ",
                Layout {
                    width,
                    height,
                    ..HDR
                },
            ),
            (
                "10-bit HLG",
                Layout {
                    width,
                    height,
                    color: hlg,
                    ..HDR
                },
            ),
        ] {
            let mut held = Held::new(Instant::now());
            held.set_streaming(true);
            held.set_layout(Ok(layout));
            let mut seq = 0;
            for (content, bytes) in [("noise", &noise), ("flat", &flat)] {
                for (part, damage) in [("full", None), ("200x100", Some(vec![damage]))] {
                    let mut times: Vec<f64> = (0..15)
                        .map(|_| {
                            seq += 1;
                            let incoming = Incoming {
                                bytes,
                                stride: width as usize * 4,
                                seq: Some(seq),
                                gap: false,
                                damage: damage.clone(),
                            };
                            let started = Instant::now();
                            held.frame(incoming);
                            started.elapsed().as_secs_f64() * 1000.0
                        })
                        .collect();
                    times.sort_by(f64::total_cmp);
                    println!("{name}, {content}, {part}: {:.3} ms", times[7]);
                }
            }
        }
    }
}
