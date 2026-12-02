//! Render and recognize mechanical signs in the relay viewport.

use blockwork_core::detect::{Detection, Detector};
use blockwork_core::screen::Image;

pub(super) const WIDTH: u16 = 256;
pub(super) const HEIGHT: u16 = 144;
const CELL: usize = 4;
const SIZE: usize = 5 * CELL;
const INK: [u8; 4] = [232, 215, 168, 255];
const PANEL: [u8; 4] = [25, 24, 36, 255];
const SLOTS: [(usize, usize); 2] = [(25, 21), (206, 21)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sign {
    Iris,
    Shield,
    Barrier,
    Junction,
    Raised,
    FarEnd,
    Docked,
    Rail,
}

impl Sign {
    const ALL: [Self; 8] = [
        Self::Iris,
        Self::Shield,
        Self::Barrier,
        Self::Junction,
        Self::Raised,
        Self::FarEnd,
        Self::Docked,
        Self::Rail,
    ];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Iris => "iris warning",
            Self::Shield => "shield deployed",
            Self::Barrier => "collapsed rail",
            Self::Junction => "switch point",
            Self::Raised => "lift at upper rail",
            Self::FarEnd => "lift at far end",
            Self::Docked => "cargo docked",
            Self::Rail => "rail clear",
        }
    }

    const fn glyph(self) -> [u8; 5] {
        match self {
            Self::Iris => [0b00100, 0b01110, 0b11111, 0b01110, 0b00100],
            Self::Shield => [0b11111, 0b10001, 0b10101, 0b10001, 0b01110],
            Self::Barrier => [0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
            Self::Junction => [0b00100, 0b00100, 0b00111, 0b00100, 0b00100],
            Self::Raised => [0b00100, 0b01010, 0b10001, 0b00000, 0b11111],
            Self::FarEnd => [0b11111, 0b00000, 0b10001, 0b01010, 0b00100],
            Self::Docked => [0b01110, 0b10001, 0b10101, 0b10001, 0b01110],
            Self::Rail => [0b01010, 0b00101, 0b11111, 0b10100, 0b01010],
        }
    }
}

pub(super) struct SignDetector;

impl Detector for SignDetector {
    fn detect(&self, image: &Image) -> Result<Vec<Detection>, String> {
        if image.width != u32::from(WIDTH) || image.height != u32::from(HEIGHT) {
            return Err(format!("Relay expects a {WIDTH} by {HEIGHT} viewport"));
        }
        let pixels = image.rgba.as_chunks::<4>().0;
        let mut detections = Vec::new();
        for (slot, (x, y)) in SLOTS.into_iter().enumerate() {
            let mut glyph = [0; 5];
            for (row, pattern) in glyph.iter_mut().enumerate() {
                for col in 0..5 {
                    let pixel = pixels[(y + row * CELL + CELL / 2) * usize::from(WIDTH)
                        + x
                        + col * CELL
                        + CELL / 2];
                    if pixel[0] > 175 && pixel[1] > 150 && pixel[2] < 200 {
                        *pattern |= 1 << (4 - col);
                    }
                }
            }
            if let Some(sign) = Sign::ALL.into_iter().find(|sign| sign.glyph() == glyph) {
                detections.push(Detection {
                    x: x as f64,
                    y: y as f64,
                    w: SIZE as f64,
                    h: SIZE as f64,
                    label: sign.label().into(),
                    score: if slot == 0 { 1.0 } else { 0.9 },
                    id: None,
                });
            }
        }
        Ok(detections)
    }
}

pub(super) struct View {
    pub(super) travel: f64,
    pub(super) elevation: f64,
    pub(super) junction: f64,
    pub(super) dock: f64,
    pub(super) upper: f64,
    pub(super) hazard: Option<Sign>,
    pub(super) route: Sign,
    pub(super) decoy: bool,
    pub(super) closed: bool,
}

impl View {
    pub(super) fn image(&self) -> Image {
        let mut pixels = Vec::with_capacity(usize::from(WIDTH) * usize::from(HEIGHT) * 4);
        let travel = self.travel.round() as i32;
        let camera = travel - 22;
        let junction = self.junction.round() as i32;
        let dock = self.dock.round() as i32;
        let upper = self.upper.round() as i32;
        let carriage = self.elevation.round() as i32;
        for y in 0..i32::from(HEIGHT) {
            for x in 0..i32::from(WIDTH) {
                let world_x = x + camera * 2;
                let wall = (world_x.div_euclid(12) + y / 9) % 2 == 0;
                let main = y - 116;
                let bypass = main + upper;
                let rail_x = world_x / 2 - 18;
                let in_shaft = (rail_x - junction).abs() <= 1 || (rail_x - dock).abs() <= 1;
                let has_rail = (main.abs() <= 2 && (0..=dock).contains(&rail_x))
                    || (bypass.abs() <= 2 && (junction..=dock).contains(&rail_x))
                    || (in_shaft && (-upper..=0).contains(&main));
                let rockfall = self.closed
                    && (junction + 1..=junction + 6).contains(&rail_x)
                    && main.abs() <= 9;
                let in_carriage = (68..=94).contains(&x) && (main + carriage + 7).abs() <= 7;
                let color = if y < 58 {
                    PANEL
                } else if in_carriage {
                    if !(72..=90).contains(&x) {
                        [187, 97, 53, 255]
                    } else {
                        [216, 151, 80, 255]
                    }
                } else if rockfall {
                    [151, 61, 77, 255]
                } else if has_rail {
                    [84, 114, 121, 255]
                } else if wall {
                    [61, 48, 60, 255]
                } else {
                    [69, 56, 65, 255]
                };
                pixels.extend(color);
            }
        }
        let mut image = Image {
            width: WIDTH.into(),
            height: HEIGHT.into(),
            rgba: pixels,
        };
        if let Some(hazard) = self.hazard {
            paint(&mut image, SLOTS[0], hazard.glyph());
        } else if self.decoy {
            let mut preview = Sign::Iris.glyph();
            preview[4] = 0;
            paint(&mut image, SLOTS[0], preview);
        }
        paint(&mut image, SLOTS[1], self.route.glyph());
        image
    }
}

fn paint(image: &mut Image, (x, y): (usize, usize), glyph: [u8; 5]) {
    let pixels = image.rgba.as_chunks_mut::<4>().0;
    for (row, pattern) in glyph.into_iter().enumerate() {
        for col in 0..5 {
            if pattern & (1 << (4 - col)) == 0 {
                continue;
            }
            for dy in 0..CELL {
                let start = (y + row * CELL + dy) * usize::from(WIDTH) + x + col * CELL;
                pixels[start..start + CELL].fill(INK);
            }
        }
    }
}
