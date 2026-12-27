//! Exact distances in whole numbers, one axis after the other (Meijster, Roerdink and Hesselink: "A general algorithm
//! for computing distance transforms in linear time", 2000).

use rayon::prelude::*;

use super::{row_and_layer, upright_planes};
use crate::Grid;

/// No set cell in reach.
const NONE: u32 = u32::MAX;

/// Columns that are worked on together. Their values in one row fill whole cache lines.
const COLUMNS: usize = 32;

/// Squared distance, in cells, from every cell to the nearest set cell. `u32::MAX` if no cell is set.
pub fn distance_squared(set: &Grid<bool>) -> Grid<u32> {
    let mut distances = distance_squared_in_layers(set);
    upright_planes(&mut distances.cells, set.size)
        .into_par_iter()
        .for_each_init(Columns::default, |columns, mut rows| columns.spread(&mut rows));
    distances
}

/// Like [`distance_squared`], but only within the same horizontal layer.
fn distance_squared_in_layers(set: &Grid<bool>) -> Grid<u32> {
    let mut distances = Grid::filled(set.size, set.origin, set.pitch, 0);
    let (row, layer) = row_and_layer(set.size);
    distances.cells.par_chunks_mut(layer).zip(set.cells.par_chunks(layer)).for_each_init(
        Columns::default,
        |columns, (distances, set)| {
            let mut rows: Vec<_> = distances.chunks_mut(row).collect();
            rows.iter_mut().zip(set.chunks(row)).for_each(|(distances, set)| spread_in_row(set, distances));
            columns.spread(&mut rows);
        },
    );
    distances
}

/// Squared distance to the nearest set cell of the same row.
fn spread_in_row(set: &[bool], distances: &mut [u32]) {
    if !set.contains(&true) {
        return distances.fill(NONE);
    }
    let mut steps = NONE;
    for (distance, &set) in distances.iter_mut().zip(set) {
        steps = if set { 0 } else { steps.saturating_add(1) };
        *distance = steps;
    }
    steps = NONE;
    for distance in distances.iter_mut().rev() {
        steps = if *distance == 0 { 0 } else { steps.saturating_add(1) };
        let nearest = steps.min(*distance);
        *distance = nearest.saturating_mul(nearest);
    }
}

/// Working memory for distances along columns.
#[derive(Default)]
struct Columns {
    values: Vec<u32>,
    lowest: Vec<Parabola>,
}

/// The squared distances `(x - cell)² + value` from one cell of a column, as a function of the place x in the column.
struct Parabola {
    cell: u64,
    /// `cell² + value`, which makes the function `x² - 2 * cell * x + rest`.
    rest: u64,
    /// From here on it is the lowest of all parabolas found so far.
    from: u64,
}

impl Columns {
    /// Lets the distances in rows of equal length reach the cells in other rows.
    fn spread(&mut self, rows: &mut [&mut [u32]]) {
        let (width, height) = (rows[0].len(), rows.len());
        for left in (0..width).step_by(COLUMNS) {
            let right = width.min(left + COLUMNS);
            self.values.resize((right - left) * height, NONE);
            for (y, row) in rows.iter().enumerate() {
                for (x, &value) in row[left..right].iter().enumerate() {
                    self.values[x * height + y] = value;
                }
            }
            self.values.chunks_mut(height).for_each(|column| spread_in_column(column, &mut self.lowest));
            for (y, row) in rows.iter_mut().enumerate() {
                for (x, value) in row[left..right].iter_mut().enumerate() {
                    *value = self.values[x * height + y];
                }
            }
        }
    }
}

/// Replaces every value by the lowest parabola at its place. Two parabolas cross only once, so one walk along the
/// column finds the lowest ones in their order.
fn spread_in_column(column: &mut [u32], lowest: &mut Vec<Parabola>) {
    lowest.clear();
    for (cell, &value) in (0..).zip(column.iter()) {
        if value == NONE {
            continue;
        }
        let mut new = Parabola { cell, rest: cell * cell + u64::from(value), from: 0 };
        while let Some(last) = lowest.last() {
            let gap = 2 * (new.cell - last.cell);
            if new.rest >= last.rest + gap * last.from {
                new.from = (new.rest - last.rest) / gap + 1;
                break;
            }
            // The new one is lower already where the last one starts.
            lowest.pop();
        }
        if new.from < column.len() as u64 {
            lowest.push(new);
        }
    }
    let mut end = column.len();
    for parabola in lowest.iter().rev() {
        let from = parabola.from as usize;
        for (x, value) in (parabola.from..).zip(&mut column[from..end]) {
            *value = u32::try_from(x * x + parabola.rest - 2 * parabola.cell * x).unwrap_or(NONE);
        }
        end = from;
    }
}

#[cfg(test)]
mod tests {
    use glam::{UVec3, Vec3};

    use super::*;
    use crate::voxel::testing::speckles;

    /// Looks at every set cell that `counts` for a cell.
    fn search(set: &Grid<bool>, counts: impl Fn(UVec3, UVec3) -> bool) -> Vec<u32> {
        let set_cells: Vec<_> = (0..set.cells.len()).filter(|&i| set.cells[i]).map(|i| set.cell(i)).collect();
        let nearest = |cell: UVec3| {
            let others = set_cells.iter().filter(|&&other| counts(cell, other));
            others.map(|other| cell.as_ivec3().distance_squared(other.as_ivec3()) as u32).min()
        };
        (0..set.cells.len()).map(|i| nearest(set.cell(i)).unwrap_or(u32::MAX)).collect()
    }

    #[test]
    fn finds_the_nearest_set_cell() {
        for (size, share) in [([13, 17, 11], 0.01), ([70, 3, 35], 0.002), ([1, 30, 1], 0.1), ([9, 8, 7], 0.5)]
        {
            let set = speckles(size, share);
            assert!(set.count() > 0);
            assert_eq!(distance_squared(&set).cells, search(&set, |_, _| true));
            assert_eq!(distance_squared_in_layers(&set).cells, search(&set, |a, b| a.z == b.z));
        }
    }

    #[test]
    fn has_the_largest_number_where_nothing_is_in_reach() {
        let mut set = Grid::filled(UVec3::new(40, 3, 4), Vec3::ZERO, 1.0, false);
        assert!(distance_squared(&set).cells.iter().all(|&distance| distance == u32::MAX));
        set.cells[5] = true;
        let distances = distance_squared_in_layers(&set);
        assert_eq!(distances.cells.iter().filter(|&&distance| distance < u32::MAX).count(), set.layer_len());
        assert!(distance_squared(&Grid::filled(UVec3::ZERO, Vec3::ZERO, 1.0, true)).cells.is_empty());
    }

    #[test]
    fn stops_where_the_numbers_end() {
        for size in [[70_000, 1, 1], [1, 70_000, 1], [1, 1, 70_000]] {
            let mut set = Grid::filled(UVec3::from(size), Vec3::ZERO, 1.0, false);
            set.cells[0] = true;
            let distances = distance_squared(&set).cells;
            assert_eq!(
                [distances[65_535], distances[65_536], distances[69_999]],
                [65_535 * 65_535, u32::MAX, u32::MAX]
            );
        }
    }
}
