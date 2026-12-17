//! Which parts of a frame changed since the last one, in 32x32 blocks, so a
//! wait can search only where the screen changed.

use super::Image;

/// Side of a compared block, in image pixels.
pub const BLOCK: u32 = 32;

/// A rectangle in image pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    fn right(&self) -> u32 {
        self.x + self.width
    }

    fn bottom(&self) -> u32 {
        self.y + self.height
    }

    pub fn intersects(&self, other: &Area) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    fn union(&self, other: &Area) -> Area {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Area {
            x,
            y,
            width: self.right().max(other.right()) - x,
            height: self.bottom().max(other.bottom()) - y,
        }
    }
}

/// The changed parts of a frame: none, some rectangles, or all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Damage {
    pub width: u32,
    pub height: u32,
    pub areas: Vec<Area>,
}

impl Damage {
    pub fn none(width: u32, height: u32) -> Damage {
        Damage {
            width,
            height,
            areas: Vec::new(),
        }
    }

    pub fn full(width: u32, height: u32) -> Damage {
        Damage {
            width,
            height,
            areas: vec![Area {
                x: 0,
                y: 0,
                width,
                height,
            }],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.areas.is_empty()
    }

    pub fn intersects(&self, area: &Area) -> bool {
        self.areas.iter().any(|a| a.intersects(area))
    }

    /// Changed pixels, counting each block once.
    pub fn pixels(&self) -> u64 {
        self.areas.iter().map(Area::pixels).sum()
    }

    /// Every place a `width`x`height` image could sit and touch the damage,
    /// as the areas to search, merged where they overlap. `None` when they
    /// cover so much of the frame that one full search is cheaper.
    pub fn search_areas(&self, width: u32, height: u32) -> Option<Vec<Area>> {
        let (width, height) = (width.max(1), height.max(1));
        let mut grown: Vec<Area> = Vec::new();
        for a in &self.areas {
            let x = a.x.saturating_sub(width - 1);
            let y = a.y.saturating_sub(height - 1);
            let mut area = Area {
                x,
                y,
                width: (a.right() + width - 1).min(self.width) - x,
                height: (a.bottom() + height - 1).min(self.height) - y,
            };
            // Overlapping areas would search the same positions twice.
            while let Some(i) = grown.iter().position(|g| g.intersects(&area)) {
                area = area.union(&grown.swap_remove(i));
            }
            grown.push(area);
        }
        let frame = u64::from(self.width) * u64::from(self.height);
        let searched: u64 = grown.iter().map(Area::pixels).sum();
        (searched * 2 <= frame).then_some(grown)
    }
}

/// Where `next` differs from `previous`. A size change damages everything.
pub fn diff(previous: &Image, next: &Image) -> Damage {
    let (width, height) = (next.width, next.height);
    if previous.width != width
        || previous.height != height
        || previous.rgba.len() != next.rgba.len()
    {
        return Damage::full(width, height);
    }
    let columns = width.div_ceil(BLOCK) as usize;
    let stride = width as usize * 4;
    let block_bytes = BLOCK as usize * 4;
    let mut damage = Damage::none(width, height);
    let mut dirty = vec![false; columns];
    // Open runs of dirty blocks per column range, to merge down the rows.
    let mut open: Vec<Area> = Vec::new();
    for band in 0..height.div_ceil(BLOCK) {
        dirty.fill(false);
        let top = band * BLOCK;
        let bottom = (top + BLOCK).min(height);
        for y in top..bottom {
            let start = y as usize * stride;
            let (a, b) = (
                &previous.rgba[start..start + stride],
                &next.rgba[start..start + stride],
            );
            // Most rows of a still screen are identical: one compare skips them.
            if a == b {
                continue;
            }
            for (column, flag) in dirty.iter_mut().enumerate() {
                if *flag {
                    continue;
                }
                let s = column * block_bytes;
                let e = (s + block_bytes).min(stride);
                *flag = a[s..e] != b[s..e];
            }
        }
        let mut runs: Vec<Area> = Vec::new();
        let mut column = 0;
        while column < columns {
            if !dirty[column] {
                column += 1;
                continue;
            }
            let first = column;
            while column < columns && dirty[column] {
                column += 1;
            }
            let x = first as u32 * BLOCK;
            runs.push(Area {
                x,
                y: top,
                width: (column as u32 * BLOCK).min(width) - x,
                height: bottom - top,
            });
        }
        // A run directly under one with the same columns extends it.
        let mut still_open = Vec::new();
        for run in runs {
            match open
                .iter()
                .position(|o| o.x == run.x && o.width == run.width && o.bottom() == top)
            {
                Some(i) => {
                    let mut grown = open.swap_remove(i);
                    grown.height += run.height;
                    still_open.push(grown);
                }
                None => still_open.push(run),
            }
        }
        damage.areas.append(&mut open);
        open = still_open;
    }
    damage.areas.append(&mut open);
    damage
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(image: &mut Image, x: u32, y: u32, color: [u8; 3]) {
        let i = (y as usize * image.width as usize + x as usize) * 4;
        image.rgba[i..i + 3].copy_from_slice(&color);
    }

    #[test]
    fn identical_frames_have_no_damage() {
        let image = Image::new(100, 70);
        assert!(diff(&image, &image.clone()).is_empty());
    }

    #[test]
    fn one_pixel_damages_its_block() {
        let previous = Image::new(100, 70);
        let mut next = previous.clone();
        paint(&mut next, 40, 65, [255, 0, 0]);
        let damage = diff(&previous, &next);
        assert_eq!(
            damage.areas,
            vec![Area {
                x: 32,
                y: 64,
                width: 32,
                height: 6
            }]
        );
        // The edge column is narrower than a block.
        paint(&mut next, 99, 0, [0, 255, 0]);
        let damage = diff(&previous, &next);
        assert!(damage.areas.contains(&Area {
            x: 96,
            y: 0,
            width: 4,
            height: 32
        }));
    }

    #[test]
    fn a_tall_change_merges_into_one_area() {
        let previous = Image::new(128, 128);
        let mut next = previous.clone();
        for y in 0..128 {
            paint(&mut next, 70, y, [9, 9, 9]);
        }
        let damage = diff(&previous, &next);
        assert_eq!(
            damage.areas,
            vec![Area {
                x: 64,
                y: 0,
                width: 32,
                height: 128
            }]
        );
    }

    #[test]
    fn a_size_change_damages_everything() {
        let damage = diff(&Image::new(10, 10), &Image::new(12, 10));
        assert_eq!(damage, Damage::full(12, 10));
    }

    #[test]
    fn search_areas_cover_every_touching_position() {
        let mut damage = Damage::none(1000, 1000);
        damage.areas.push(Area {
            x: 500,
            y: 500,
            width: 32,
            height: 32,
        });
        let areas = damage.search_areas(40, 20).unwrap();
        assert_eq!(
            areas,
            vec![Area {
                x: 461,
                y: 481,
                width: 32 + 39 * 2,
                height: 32 + 19 * 2
            }]
        );
        // Mostly damaged: search everything instead.
        assert!(Damage::full(1000, 1000).search_areas(40, 20).is_none());
    }
}
