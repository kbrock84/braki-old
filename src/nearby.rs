//! Finds what is near a place without looking at everything.

use std::collections::HashMap;

use crate::layout::Rect;

const SIZE: f64 = 64.0;

/// Things with a stretch along one axis, by where that is.
pub struct Bands {
    start: f64,
    bands: Vec<Vec<u32>>,
}

impl Bands {
    /// Places outside of this range work too, but less quickly.
    pub fn new(from: f64, to: f64) -> Bands {
        let count = ((to - from) / SIZE).clamp(0.0, 1e5) as usize + 1;
        Bands { start: from, bands: vec![Vec::new(); count] }
    }

    fn band(&self, at: f64) -> usize {
        (((at - self.start) / SIZE).max(0.0) as usize).min(self.bands.len() - 1)
    }

    pub fn add(&mut self, from: f64, to: f64, thing: usize) {
        for band in self.band(from)..=self.band(to) {
            self.bands[band].push(thing as u32);
        }
    }

    /// Everything that reaches this place, and some things that only come close. Each is there once.
    pub fn at(&self, at: f64) -> impl Iterator<Item = usize> {
        self.bands[self.band(at)].iter().map(|thing| *thing as usize)
    }
}

/// Rectangles, by where they are.
#[derive(Default)]
pub struct Tiles {
    rects: Vec<Rect>,
    tiles: HashMap<(i32, i32), Vec<u32>>,
}

impl Tiles {
    fn covered(rect: &Rect) -> impl Iterator<Item = (i32, i32)> + use<> {
        let tile = |at: f64| (at / SIZE).floor() as i32;
        let (top, bottom) = (tile(rect.y), tile(rect.bottom()));
        (tile(rect.x)..=tile(rect.right())).flat_map(move |x| (top..=bottom).map(move |y| (x, y)))
    }

    pub fn add(&mut self, rect: Rect) {
        for tile in Tiles::covered(&rect) {
            self.tiles.entry(tile).or_default().push(self.rects.len() as u32);
        }
        self.rects.push(rect);
    }

    /// Which ones overlap this one, numbered in the order they were added.
    pub fn overlapping(&self, rect: &Rect) -> Vec<usize> {
        let near = Tiles::covered(rect).filter_map(|tile| self.tiles.get(&tile)).flatten().map(|i| *i as usize);
        let mut found: Vec<usize> = near.filter(|i| self.rects[*i].overlaps(rect)).collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}
