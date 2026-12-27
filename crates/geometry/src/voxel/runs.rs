//! Runs of equal cells within the rows of a grid, and which of them belong together.

use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use glam::UVec3;
use rayon::prelude::*;

use super::row_and_layer;
use crate::Grid;

/// Which cells count as neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighbors {
    /// Cells that share a face (6).
    Faces,
    /// Cells that share a face, an edge or a corner (26).
    All,
}

/// Where neighbours are looked for.
#[derive(Clone, Copy)]
pub(super) enum Scope {
    Grid(Neighbors),
    /// Only within the same horizontal layer, across faces.
    Layers,
}

/// Stands for everything beyond the border of the grid. Runs are numbered from 1.
pub(super) const OUTSIDE: usize = 0;

/// All runs of cells with the same value.
pub(super) struct Runs {
    size: UVec3,
    layers: Vec<Layer>,
}

/// The runs of a horizontal layer, one row after the other.
struct Layer {
    /// Number of the first run.
    first: usize,
    /// The cells of each run, as places along X.
    runs: Vec<Range<u32>>,
    /// Where each row begins in `runs`, and at last where the final row ends.
    rows: Vec<usize>,
}

impl Runs {
    pub fn find(set: &Grid<bool>, value: bool) -> Self {
        let (row, layer) = row_and_layer(set.size);
        let layers = set.cells.par_chunks(layer).map(|cells| Layer::find(cells.chunks(row), value));
        let mut layers: Vec<_> = layers.collect();
        let mut next = OUTSIDE + 1;
        for layer in &mut layers {
            layer.first = next;
            next += layer.runs.len();
        }
        Self { size: set.size, layers }
    }

    /// Every run with its number.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &Range<u32>)> {
        (OUTSIDE + 1..).zip(self.layers.iter().flat_map(|layer| &layer.runs))
    }

    /// Links the runs that touch each other.
    pub fn connect(&self, scope: Scope) -> Links {
        let links = Links::new(1 + self.layers.iter().map(|layer| layer.runs.len()).sum::<usize>());
        // Across edges and corners, cells touch that lie one place further along X and Y.
        let reach = u32::from(matches!(scope, Scope::Grid(Neighbors::All)));
        self.layers.par_iter().enumerate().for_each(|(z, layer)| {
            let below = match scope {
                Scope::Grid(_) => z.checked_sub(1).map(|z| &self.layers[z]),
                Scope::Layers => None,
            };
            for y in 0..self.size.y {
                if y > 0 {
                    links.connect_rows(layer.row(y), layer.row(y - 1), reach);
                }
                if let Some(below) = below {
                    for other in y.saturating_sub(reach)..=(y + reach).min(self.size.y - 1) {
                        links.connect_rows(layer.row(y), below.row(other), reach);
                    }
                }
            }
        });
        links
    }

    /// Links the runs at the border of the grid with [`OUTSIDE`].
    pub fn connect_border(&self, links: &Links) {
        let is_rim = |place, count| place == 0 || place + 1 == count;
        self.layers.par_iter().enumerate().for_each(|(z, layer)| {
            let layer_is_rim = is_rim(z as u32, self.size.z);
            for y in 0..self.size.y {
                for (run, cells) in layer.row(y) {
                    if layer_is_rim || is_rim(y, self.size.y) || cells.start == 0 || cells.end == self.size.x
                    {
                        links.connect(run, OUTSIDE);
                    }
                }
            }
        });
    }

    /// Overwrites the cells of every run that `value` returns something for.
    pub fn paint<T: Copy + Send>(&self, cells: &mut [T], value: impl Fn(usize) -> Option<T> + Sync) {
        let (row, layer) = row_and_layer(self.size);
        cells.par_chunks_mut(layer).zip(&self.layers).for_each(|(cells, layer)| {
            for (y, row) in (0..).zip(cells.chunks_mut(row)) {
                for (run, cells) in layer.row(y) {
                    if let Some(value) = value(run) {
                        row[cells.start as usize..cells.end as usize].fill(value);
                    }
                }
            }
        });
    }
}

impl Layer {
    fn find<'a>(rows: impl Iterator<Item = &'a [bool]>, value: bool) -> Self {
        let mut layer = Self { first: 0, runs: Vec::new(), rows: vec![0] };
        for row in rows {
            let mut end = 0;
            while let Some(gap) = row[end..].iter().position(|&cell| cell == value) {
                let start = end + gap;
                end =
                    row[start..].iter().position(|&cell| cell != value).map_or(row.len(), |len| start + len);
                layer.runs.push(start as u32..end as u32);
            }
            layer.rows.push(layer.runs.len());
        }
        layer
    }

    /// The runs of a row with their numbers.
    fn row(&self, y: u32) -> impl Iterator<Item = (usize, &Range<u32>)> {
        let row = self.rows[y as usize]..self.rows[y as usize + 1];
        (self.first + row.start..).zip(&self.runs[row])
    }
}

/// For each run the number of an earlier one that belongs to the same part, or its own. Following the links leads
/// to the first run of the part, in whatever order threads have set them.
pub(super) struct Links(Vec<AtomicU32>);

impl Links {
    fn new(count: usize) -> Self {
        Self((0..count as u32).map(AtomicU32::new).collect())
    }

    pub fn into_numbers(self) -> Vec<u32> {
        self.0.into_iter().map(AtomicU32::into_inner).collect()
    }

    /// The first run of the part that a run belongs to.
    pub fn first(&self, mut run: usize) -> usize {
        loop {
            let link = self.0[run].load(Relaxed) as usize;
            if link == run {
                return run;
            }
            // Shorten the way for the next one who asks.
            let next = self.0[link].load(Relaxed);
            self.0[run].store(next, Relaxed);
            run = next as usize;
        }
    }

    /// Joins the parts of two runs.
    fn connect(&self, a: usize, b: usize) {
        let (mut a, mut b) = (self.first(a), self.first(b));
        while a != b {
            let (low, high) = (a.min(b), a.max(b));
            // Fails if another thread has linked `high` in the meantime.
            if self.0[high].compare_exchange(high as u32, low as u32, Relaxed, Relaxed).is_ok() {
                return;
            }
            (a, b) = (self.first(low), self.first(high));
        }
    }

    /// Joins the parts of all runs that touch each other in two rows.
    fn connect_rows<'a>(
        &self,
        a: impl Iterator<Item = (usize, &'a Range<u32>)>,
        b: impl Iterator<Item = (usize, &'a Range<u32>)>,
        reach: u32,
    ) {
        let (mut a, mut b) = (a.peekable(), b.peekable());
        while let (Some((run_a, cells_a)), Some((run_b, cells_b))) = (a.peek(), b.peek()) {
            if cells_a.start < cells_b.end + reach && cells_b.start < cells_a.end + reach {
                self.connect(*run_a, *run_b);
            }
            // The run that ends first can't touch anything further along the other row.
            if cells_a.end < cells_b.end {
                a.next();
            } else {
                b.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Barrier, thread};

    use super::*;

    #[test]
    fn threads_that_link_the_same_run_lose_nothing() {
        const THREADS: usize = 4;
        const LAST: usize = 20_000 * THREADS;
        let (links, start) = (Links::new(LAST + 1), Barrier::new(THREADS));
        thread::scope(|scope| {
            for number in 0..THREADS {
                let (links, start) = (&links, &start);
                scope.spawn(move || {
                    // In each round, all of them want to give the same part a new first run.
                    for run in (number..LAST).step_by(THREADS).rev() {
                        start.wait();
                        links.connect(run, LAST);
                    }
                });
            }
        });
        assert!((0..=LAST).all(|run| links.first(run) == 0));
    }
}
