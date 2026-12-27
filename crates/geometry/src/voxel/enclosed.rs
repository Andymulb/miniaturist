//! How much a shell encloses, even if it has holes.

use std::mem::swap;

use rayon::prelude::*;

use super::row_and_layer;
use crate::Grid;

/// Directions from a row to the next one in the same layer, as steps along X (and none along Y).
const TO_NEXT_ROW: [(isize, isize); 3] = [(-1, 0), (0, 0), (1, 0)];

/// Directions from a layer to the one above or below, as steps along X and Y.
const TO_NEXT_LAYER: [(isize, isize); 9] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// A ray has crossed an odd number of surfaces.
const ODD: u8 = 1;
/// The last cell of a ray belongs to the shell.
const IN_SHELL: u8 = 2;

/// How much a shell encloses each cell: the share of all 26 directions in which a ray crosses an odd number of surfaces.
///
/// It is 1 inside a closed shell and 0 outside, also in the space between two legs or in a cup. Where the shell has a
/// hole, it goes from one to the other and is about a half in the middle of the hole. Surfaces that touch in the cells
/// count as one, so it can be too high beside a thin strap.
pub fn enclosed(shell: &Grid<bool>) -> Grid<f32> {
    let (row, layer) = row_and_layer(shell.size);
    let size = [row, shell.size.y as usize];
    let (mut up, mut down) = (vec![0; shell.cells.len()], vec![0; shell.cells.len()]);
    rayon::join(
        || count_odd(up.chunks_mut(layer).zip(shell.cells.chunks(layer)).rev(), size, &TO_NEXT_LAYER),
        || count_odd(down.chunks_mut(layer).zip(shell.cells.chunks(layer)), size, &TO_NEXT_LAYER),
    );
    let mut enclosed = Grid::filled(shell.size, shell.origin, shell.pitch, 0.0);
    let layers = enclosed.cells.par_chunks_mut(layer).zip(shell.cells.par_chunks(layer));
    layers.zip(up.par_chunks(layer)).zip(down.par_chunks(layer)).for_each(
        |(((enclosed, shell), up), down)| {
            let level = count_odd_in_layer(shell, row);
            for (((enclosed, level), up), down) in enclosed.iter_mut().zip(level).zip(up).zip(down) {
                *enclosed = f32::from(level + up + down) / 26.0;
            }
        },
    );
    enclosed
}

/// Counts for each cell of a layer the odd rays in the 8 directions within it.
fn count_odd_in_layer(shell: &[bool], row: usize) -> Vec<u8> {
    let mut counts = vec![0; shell.len()];
    count_odd(counts.chunks_mut(row).zip(shell.chunks(row)), [row, 1], &TO_NEXT_ROW);
    count_odd(counts.chunks_mut(row).zip(shell.chunks(row)).rev(), [row, 1], &TO_NEXT_ROW);
    for (counts, shell) in counts.chunks_mut(row).zip(shell.chunks(row)) {
        count_odd_along(counts.iter_mut().zip(shell));
        count_odd_along(counts.iter_mut().zip(shell).rev());
    }
    counts
}

/// Goes along a row and adds 1 to each cell whose ray through the cells before is odd.
fn count_odd_along<'a>(cells: impl Iterator<Item = (&'a mut u8, &'a bool)>) {
    let mut ray = 0;
    for (count, &shell) in cells {
        *count += ray & ODD;
        ray = lengthened(ray, shell);
    }
}

/// Goes through parallel slices of a grid and adds to each cell the number of its odd rays through the slices before.
fn count_odd<'a>(
    slices: impl Iterator<Item = (&'a mut [u8], &'a [bool])>,
    [width, depth]: [usize; 2],
    directions: &[(isize, isize)],
) {
    // For each direction, the rays from the slice before. The rim is what lies outside.
    let row = width + 2;
    let mut rays = vec![vec![0u8; row * (depth + 2)]; directions.len()];
    let mut next = vec![0u8; row * (depth + 2)];
    for (counts, shell) in slices {
        for (rays, (x, y)) in rays.iter_mut().zip(directions) {
            for (i, (counts, shell)) in counts.chunks_mut(width).zip(shell.chunks(width)).enumerate() {
                let start = (i + 1) * row + 1;
                let rays = &rays[start.strict_add_signed(x + y * row as isize)..][..width];
                let next = &mut next[start..][..width];
                for (((count, next), &ray), &shell) in counts.iter_mut().zip(next).zip(rays).zip(shell) {
                    *count += ray & ODD;
                    *next = lengthened(ray, shell);
                }
            }
            swap(rays, &mut next);
        }
    }
}

/// A ray that goes through one more cell.
fn lengthened(ray: u8, shell: bool) -> u8 {
    match (shell, ray & IN_SHELL > 0) {
        (true, true) => ray,
        (true, false) => (ray ^ ODD) | IN_SHELL,
        (false, _) => ray & ODD,
    }
}

#[cfg(test)]
mod tests {
    use glam::{IVec3, UVec3, Vec3};

    use super::*;
    use crate::voxel::testing::speckles;

    /// Number of surfaces between a cell and the end of the grid in a direction.
    fn surfaces(shell: &Grid<bool>, from: UVec3, direction: IVec3) -> usize {
        let cells = (1..)
            .map(|steps| (from.as_ivec3() + direction * steps).as_uvec3())
            .take_while(|cell| cell.cmplt(shell.size).all())
            .map(|cell| shell.cells[shell.index(cell)]);
        cells.collect::<Vec<_>>().split(|&cell| !cell).filter(|surface| !surface.is_empty()).count()
    }

    #[test]
    fn looks_in_all_directions() {
        let directions =
            (0..27).map(|i| IVec3::new(i % 3, i / 3 % 3, i / 9) - 1).filter(|&d| d != IVec3::ZERO);
        let directions: Vec<_> = directions.collect();
        for (size, share) in [([13, 9, 11], 0.15), ([8, 21, 6], 0.4), ([1, 9, 9], 0.6)] {
            let shell = speckles(size, share);
            let expected = |i| {
                let is_odd = |&&way: &&IVec3| surfaces(&shell, shell.cell(i), way) % 2 == 1;
                directions.iter().filter(is_odd).count() as f32 / 26.0
            };
            assert_eq!(enclosed(&shell).cells, (0..shell.cells.len()).map(expected).collect::<Vec<_>>());
        }
    }

    /// Walls of a room from (5, 5, 5) to (25, 25, 25), as far as they are `there`.
    fn room(there: impl Fn(UVec3) -> bool) -> Grid<bool> {
        let grid = Grid::filled(UVec3::splat(30), Vec3::ZERO, 1.0, false);
        let is_wall = |index| {
            let cell = grid.cell(index);
            let (low, high) = (cell.min_element(), cell.max_element());
            low >= 5 && high <= 25 && (low == 5 || high == 25) && there(cell)
        };
        grid.with_cells((0..grid.cells.len()).map(is_wall).collect())
    }

    #[test]
    fn walls_may_have_gaps() {
        let at = |shell: &Grid<bool>, place| enclosed(shell).cells[shell.index(place)];
        let middle = UVec3::splat(15);
        assert_eq!(at(&room(|_| true), middle), 1.0);
        assert!(
            at(&room(|cell| cell.x + cell.y + 3 * cell.z != 75), middle) > 0.9,
            "a crack across the walls"
        );
        let without_floor = room(|cell| cell.z > 5);
        assert!(at(&without_floor, middle.with_z(6)) > 0.5, "just above a missing floor");
        assert!(at(&without_floor, middle.with_z(4)) < 0.5, "just below a missing floor");
    }

    #[test]
    fn a_cup_encloses_nothing() {
        // Its walls have two surfaces.
        let outside = room(|cell| cell.z < 25);
        let is_wall = |cell: UVec3| {
            let across = [cell.x, cell.y];
            let is_within = across.iter().all(|side| (8..=22).contains(side)) && (8..25).contains(&cell.z);
            is_within && (cell.z == 8 || across.iter().any(|side| [8, 22].contains(side)))
        };
        let cells = (0..outside.cells.len()).map(|i| outside.cells[i] || is_wall(outside.cell(i)));
        let cup = outside.with_cells(cells.collect());
        for height in [9, 15, 24] {
            assert!(enclosed(&cup).cells[cup.index(UVec3::new(15, 15, height))] < 0.5, "{height}");
        }
    }

    #[test]
    fn an_empty_grid_encloses_nothing() {
        for size in [UVec3::new(4, 5, 6), UVec3::new(4, 0, 6)] {
            let enclosed = enclosed(&Grid::filled(size, Vec3::ZERO, 1.0, false));
            assert!(enclosed.cells.iter().all(|&share| share == 0.0));
        }
    }
}
