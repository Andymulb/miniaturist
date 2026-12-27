//! The line around a subject in a picture.

use glam::Vec2;
use miniaturist_geometry::picture::PictureSize;

/// A place on the line around a subject.
#[derive(Clone, Copy, Debug)]
pub struct Rim {
    /// Where, in pixels.
    pub at: Vec2,
    /// Unit vector that points away from the subject.
    pub out: Vec2,
    /// The pixel next to it that belongs to the subject.
    pub pixel: u32,
}

/// The line around a subject, with a map that helps to find the nearest place on it.
#[derive(Clone)]
pub struct Outline {
    pub size: PictureSize,
    pub rims: Vec<Rim>,
    nearest: Map,
}

impl Outline {
    /// Outline of a subject from the share of each pixel that it covers. NaN where nothing is known; no outline is
    /// drawn there.
    pub fn of(cover: &[f32], size: PictureSize) -> Self {
        let rims = trace(cover, size);
        let nearest = Map::new(&rims, size);
        Self { size, rims, nearest }
    }

    /// The place on the outline that is nearest to a place in the picture. `None` if there is no outline.
    pub fn nearest(&self, at: Vec2) -> Option<usize> {
        self.best(at, |rim| rim.at.distance_squared(at))
    }

    /// Like [`Outline::nearest`], but rather a place where the subject lies on the same side. That keeps the left side
    /// of a thin leg apart from its right side.
    pub fn nearest_facing(&self, at: Vec2, out: Vec2) -> Option<usize> {
        self.best(at, |rim| {
            let far = rim.at.distance_squared(at);
            if rim.out.dot(out) > 0.5 { far } else { 4.0 * far + 4.0 }
        })
    }

    fn best(&self, at: Vec2, badness: impl Fn(&Rim) -> f32) -> Option<usize> {
        let mut best = (f32::INFINITY, None);
        for rim in self.nearest.around(at) {
            if let Some(there) = self.rims.get(rim as usize) {
                let badness = badness(there);
                if badness < best.0 {
                    best = (badness, Some(rim as usize));
                }
            }
        }
        best.1
    }
}

/// Finds the places where the cover crosses one half between the middles of neighbouring pixels.
fn trace(cover: &[f32], size: PictureSize) -> Vec<Rim> {
    let (width, height) = (size.width as usize, size.height as usize);
    let mut rims = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let here = cover[y * width + x];
            for (right, down) in [(1, 0), (0, 1)] {
                if x + right >= width || y + down >= height {
                    continue;
                }
                let there = cover[(y + down) * width + x + right];
                if (here >= 0.5) == (there >= 0.5) || here.is_nan() || there.is_nan() {
                    continue;
                }
                let step = Vec2::new(right as f32, down as f32);
                let at = Vec2::new(x as f32, y as f32) + 0.5 + step * ((here - 0.5) / (here - there));
                let (inside, out) = if here >= 0.5 { ((x, y), step) } else { ((x + right, y + down), -step) };
                rims.push(Rim {
                    at,
                    out: outwards(cover, size, at).unwrap_or(out),
                    pixel: (inside.1 * width + inside.0) as u32,
                });
            }
        }
    }
    rims
}

/// Direction in which the cover becomes less, seen over a few pixels.
fn outwards(cover: &[f32], size: PictureSize, at: Vec2) -> Option<Vec2> {
    const REACH: i32 = 2;
    let (width, height) = (size.width as i32, size.height as i32);
    let (x, y) = (at.x as i32, at.y as i32);
    let mut sum = Vec2::ZERO;
    for row in (y - REACH).max(0)..=(y + REACH).min(height - 1) {
        for column in (x - REACH).max(0)..=(x + REACH).min(width - 1) {
            let cover = cover[(row * width + column) as usize];
            // What isn't known counts as half covered, so that it pulls to neither side.
            if !cover.is_nan() {
                sum -= (Vec2::new(column as f32, row as f32) + 0.5 - at) * (cover - 0.5);
            }
        }
    }
    sum.try_normalize()
}

/// No place found yet.
const NONE: u32 = u32::MAX;

/// Side of a cell of the map in pixels. Neighbouring places on an outline are hardly a pixel apart, so one of the
/// cells around a place always knows one that is nearly the nearest.
const CELL: usize = 3;

/// For every cell, the number of the place on the outline that is nearest to its middle.
#[derive(Clone)]
struct Map {
    width: usize,
    height: usize,
    cells: Vec<u32>,
    /// Squared distance to that place.
    far: Vec<f32>,
}

impl Map {
    /// Every cell asks its neighbours for their nearest place, in one sweep down and one up.
    fn new(rims: &[Rim], size: PictureSize) -> Self {
        let (width, height) =
            ((size.width as usize).div_ceil(CELL).max(1), (size.height as usize).div_ceil(CELL).max(1));
        let mut map =
            Self { width, height, cells: vec![NONE; width * height], far: vec![f32::MAX; width * height] };
        for (i, rim) in rims.iter().enumerate() {
            let (x, y) = map.cell(rim.at);
            map.offer(rims, x, y, i as u32);
        }
        for y in 0..height {
            for x in 0..width {
                for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0)] {
                    map.ask(rims, x, y, dx, dy);
                }
            }
            for x in (0..width).rev() {
                map.ask(rims, x, y, 1, 0);
            }
        }
        for y in (0..height).rev() {
            for x in (0..width).rev() {
                for (dx, dy) in [(1, 1), (0, 1), (-1, 1), (1, 0)] {
                    map.ask(rims, x, y, dx, dy);
                }
            }
            for x in 0..width {
                map.ask(rims, x, y, -1, 0);
            }
        }
        map
    }

    /// Takes a place for a cell if it is nearer than what the cell has.
    fn offer(&mut self, rims: &[Rim], x: usize, y: usize, rim: u32) {
        let middle = (Vec2::new(x as f32, y as f32) + 0.5) * CELL as f32;
        let far = rims[rim as usize].at.distance_squared(middle);
        let i = y * self.width + x;
        if far < self.far[i] {
            (self.cells[i], self.far[i]) = (rim, far);
        }
    }

    /// Asks a neighbour for its nearest place.
    fn ask(&mut self, rims: &[Rim], x: usize, y: usize, dx: isize, dy: isize) {
        let (x2, y2) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
        if x2 < self.width && y2 < self.height {
            let rim = self.cells[y2 * self.width + x2];
            if rim != NONE {
                self.offer(rims, x, y, rim);
            }
        }
    }

    fn cell(&self, at: Vec2) -> (usize, usize) {
        let cell = (at / CELL as f32).max(Vec2::ZERO);
        ((cell.x as usize).min(self.width - 1), (cell.y as usize).min(self.height - 1))
    }

    /// What the cells around a place know.
    fn around(&self, at: Vec2) -> impl Iterator<Item = u32> {
        let (x, y) = self.cell(at);
        let rows = y.saturating_sub(1)..(y + 2).min(self.height);
        let columns = x.saturating_sub(1)..(x + 2).min(self.width);
        rows.flat_map(move |y| columns.clone().map(move |x| self.cells[y * self.width + x]))
    }
}
