//! Turns HDR and wide color screen pixels into the 8-bit sRGB that image
//! matching, colors and detectors expect.
//!
//! SDR white becomes 255. Anything brighter, or outside sRGB's colors, is
//! clipped per channel, so normal desktop content keeps its exact colors.

/// The brightness of SDR white in PQ and HLG, from ITU-R BT.2408. PipeWire
/// has no field for a desktop's own value.
const REFERENCE_WHITE_NITS: f64 = 203.0;
/// PQ's brightest value, from SMPTE ST 2084.
const PQ_PEAK_NITS: f64 = 10_000.0;
/// HLG's nominal display and its system gamma, from ITU-R BT.2100.
const HLG_PEAK_NITS: f64 = 1000.0;
const HLG_GAMMA: f64 = 1.2;

/// Linear BT.2020 to linear BT.709, from ITU-R BT.2087.
const BT2020_TO_BT709: [[f32; 3]; 3] = [
    [1.6605, -0.5876, -0.0728],
    [-0.1246, 1.1329, -0.0083],
    [-0.0182, -0.1006, 1.1187],
];

/// Fine enough that every sRGB value survives a round trip.
const ENCODE_STEPS: f32 = 16_383.0;
const GLOW_STEPS: f32 = 4095.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transfer {
    /// sRGB, and the SDR curves that screens show the same way.
    Srgb,
    Pq,
    Hlg,
    /// 1.0 is SDR white.
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Primaries {
    Bt709,
    Bt2020,
}

/// How a picture's numbers stand for colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub transfer: Transfer,
    pub primaries: Primaries,
    /// Black and white are 16 and 235 (of 255) instead of the ends.
    pub limited: bool,
}

impl Color {
    pub const SRGB: Color = Color {
        transfer: Transfer::Srgb,
        primaries: Primaries::Bt709,
        limited: false,
    };
}

/// Lookup tables for one kind of picture.
pub struct Converter {
    /// Channel value to light, where 1.0 is SDR white.
    decode: Vec<f32>,
    /// Light from 0 to SDR white, to sRGB.
    encode: Vec<u8>,
    wide: bool,
    glow: Option<Glow>,
}

/// HLG brightens a pixel by its luminance: weights, and the gain by its root.
struct Glow {
    weights: [f32; 3],
    gain: Vec<f32>,
}

impl Converter {
    /// `None` when `bits` per channel of `color` are sRGB bytes already.
    pub fn new(color: Color, bits: u32) -> Option<Self> {
        if bits == 8 && color == Color::SRGB {
            return None;
        }
        let top = f64::from((1u32 << bits) - 1);
        let (black, white) = if color.limited {
            let unit = f64::from(1u32 << (bits - 8));
            (16.0 * unit, 235.0 * unit)
        } else {
            (0.0, top)
        };
        let decode = (0..=top as u32)
            .map(|value| {
                let signal = ((f64::from(value) - black) / (white - black)).clamp(0.0, 1.0);
                light(color.transfer, signal) as f32
            })
            .collect();
        let encode = (0..=ENCODE_STEPS as u32)
            .map(|step| (srgb(f64::from(step) / f64::from(ENCODE_STEPS)) * 255.0).round() as u8)
            .collect();
        let glow = (color.transfer == Transfer::Hlg).then(|| Glow {
            weights: match color.primaries {
                Primaries::Bt709 => [0.2126, 0.7152, 0.0722],
                Primaries::Bt2020 => [0.2627, 0.6780, 0.0593],
            },
            gain: (0..=GLOW_STEPS as u32)
                .map(|step| {
                    let luminance = (f64::from(step) / f64::from(GLOW_STEPS)).powi(2);
                    (luminance.powf(HLG_GAMMA - 1.0) * HLG_PEAK_NITS / REFERENCE_WHITE_NITS) as f32
                })
                .collect(),
        });
        Some(Converter {
            decode,
            encode,
            wide: color.primaries == Primaries::Bt2020,
            glow,
        })
    }

    /// One pixel's red, green and blue values, which must fit in the bits
    /// this was made for.
    pub fn pixel(&self, values: [usize; 3]) -> [u8; 3] {
        self.show(values.map(|value| self.decode[value]))
    }

    fn show(&self, mut rgb: [f32; 3]) -> [u8; 3] {
        let dot = |a: &[f32; 3], b: &[f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        if let Some(glow) = &self.glow {
            let step = dot(&glow.weights, &rgb).sqrt() * GLOW_STEPS + 0.5;
            let gain = glow.gain[(step as usize).min(glow.gain.len() - 1)];
            rgb = rgb.map(|c| c * gain);
        }
        if self.wide {
            rgb = BT2020_TO_BT709.map(|row| dot(&row, &rgb));
        }
        rgb.map(|c| {
            let step = c.clamp(0.0, 1.0) * ENCODE_STEPS + 0.5;
            self.encode[(step as usize).min(self.encode.len() - 1)]
        })
    }
}

/// A signal from 0 to 1 as light, where 1.0 is SDR white. HLG still needs
/// its gain.
fn light(transfer: Transfer, signal: f64) -> f64 {
    match transfer {
        Transfer::Linear => signal,
        Transfer::Srgb if signal <= 0.04045 => signal / 12.92,
        Transfer::Srgb => ((signal + 0.055) / 1.055).powf(2.4),
        Transfer::Pq => {
            // The constants of SMPTE ST 2084.
            let (m1, m2) = (2610.0 / 16_384.0, 2523.0 / 4096.0 * 128.0);
            let (c1, c2, c3) = (
                3424.0 / 4096.0,
                2413.0 / 4096.0 * 32.0,
                2392.0 / 4096.0 * 32.0,
            );
            let root = signal.powf(1.0 / m2);
            let nits = PQ_PEAK_NITS * ((root - c1).max(0.0) / (c2 - c3 * root)).powf(1.0 / m1);
            nits / REFERENCE_WHITE_NITS
        }
        // The constants of ITU-R BT.2100.
        Transfer::Hlg if signal <= 0.5 => signal * signal / 3.0,
        Transfer::Hlg => (((signal - 0.559_910_73) / 0.178_832_77).exp() + 0.284_668_92) / 12.0,
    }
}

fn srgb(light: f64) -> f64 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converter(transfer: Transfer, primaries: Primaries) -> Converter {
        let color = Color {
            transfer,
            primaries,
            limited: false,
        };
        Converter::new(color, 10).unwrap()
    }

    fn grey(converter: &Converter, value: usize) -> u8 {
        let [r, g, b] = converter.pixel([value; 3]);
        assert!(r.abs_diff(g) <= 1 && g.abs_diff(b) <= 1, "{r} {g} {b}");
        g
    }

    /// The nits of a PQ or HLG signal before SDR white is taken into account.
    fn nits(transfer: Transfer, signal: f64) -> f64 {
        let light = light(transfer, signal);
        if transfer == Transfer::Hlg {
            HLG_PEAK_NITS * light.powf(HLG_GAMMA)
        } else {
            light * REFERENCE_WHITE_NITS
        }
    }

    #[test]
    fn curves_match_the_published_values() {
        for (transfer, signal, expected, within) in [
            // SMPTE ST 2084.
            (Transfer::Pq, 0.508_078_4, 100.0, 0.001),
            (Transfer::Pq, 1.0, 10_000.0, 0.001),
            // Microsoft: HDR10 (497, 497, 497) is white at 80 nits.
            (Transfer::Pq, 497.0 / 1023.0, 80.0, 0.5),
            // BT.2408: SDR white is 58% PQ or 75% HLG, 18% grey is 38%.
            (Transfer::Pq, 0.58, 203.0, 3.0),
            (Transfer::Hlg, 0.75, 203.0, 1.0),
            (Transfer::Pq, 0.38, 26.0, 0.5),
            (Transfer::Hlg, 0.38, 26.0, 0.5),
        ] {
            let nits = nits(transfer, signal);
            assert!(
                (nits - expected).abs() <= within,
                "{transfer:?} {signal} is {nits}, not {expected}"
            );
        }
    }

    #[test]
    fn sdr_white_is_255_and_mid_grey_is_exact() {
        for primaries in [Primaries::Bt709, Primaries::Bt2020] {
            // 203 nits is 0.5807 PQ. 0.4278 is 43.8 nits, sRGB 128 on that white.
            let pq = converter(Transfer::Pq, primaries);
            assert_eq!(grey(&pq, 594), 255);
            assert!(grey(&pq, 438).abs_diff(128) <= 1);
            assert_eq!(grey(&pq, 1023), 255);
            assert_eq!(grey(&pq, 0), 0);

            let hlg = converter(Transfer::Hlg, primaries);
            assert_eq!(grey(&hlg, 768), 255);
            // 18% grey, 26 of 203 nits, is sRGB 100.
            assert!(grey(&hlg, 389).abs_diff(100) <= 1);
            assert!(grey(&pq, 389).abs_diff(100) <= 1);

            let linear = converter(Transfer::Linear, primaries);
            assert_eq!(grey(&linear, 1023), 255);
            // sRGB 128 is 21.59% light.
            assert!(grey(&linear, 221).abs_diff(128) <= 1);
        }
    }

    #[test]
    fn wide_colors_match_bt_2087() {
        let wide = converter(Transfer::Linear, Primaries::Bt2020);
        // BT.709's red, green and blue as BT.2020 light.
        for (rgb, expected) in [
            ([0.6274, 0.0691, 0.0164], [255, 0, 0]),
            ([0.3293, 0.9195, 0.0880], [0, 255, 0]),
            ([0.0433, 0.0114, 0.8956], [0, 0, 255]),
        ] {
            let shown = wide.show(rgb);
            for (a, b) in shown.iter().zip(expected) {
                assert!(a.abs_diff(b) <= 1, "{shown:?}, not {expected:?}");
            }
        }
        // Greens outside sRGB clip instead of wrapping.
        assert_eq!(wide.show([0.0, 1.0, 0.0]), [0, 255, 0]);
    }

    #[test]
    fn sdr_keeps_its_values() {
        assert!(Converter::new(Color::SRGB, 8).is_none());
        let ten = Converter::new(Color::SRGB, 10).unwrap();
        for value in 0..=255_usize {
            let shown = ten.pixel([(value * 1023 + 127) / 255; 3]);
            assert_eq!(shown, [value as u8; 3]);
        }
    }

    #[test]
    fn limited_range_is_stretched() {
        for bits in [8, 10] {
            let color = Color {
                limited: true,
                ..Color::SRGB
            };
            let limited = Converter::new(color, bits).unwrap();
            let unit = 1 << (bits - 8);
            for (value, expected) in [(0, 0), (16, 0), (126, 128), (235, 255), (255, 255)] {
                let [shown, ..] = limited.pixel([value * unit; 3]);
                assert!(shown.abs_diff(expected) <= 1, "{value} is {shown}");
            }
        }
    }
}
