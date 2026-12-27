//! Adds material around a body without gluing anything together.

use miniaturist_geometry::{
    Grid,
    glam::{UVec3, Vec3},
    voxel::distance_squared,
};
use rayon::prelude::*;

/// Adds material around a body, at each place as thick as `amount` tells. Nothing is added below `floor`. The body hangs
/// together in the same way as before: legs and ears stay at least one cell apart, and no hole closes.
pub(crate) fn thicken(body: &Grid<bool>, amount: impl Fn(Vec3) -> f32 + Sync, floor: f32) -> Grid<bool> {
    let distances = distance_squared(body);
    let is_in_reach = |&index: &usize| {
        let cell = body.cell(index);
        let place = body.center(cell);
        // The surface lies half a cell outside of the middle of the outermost cells.
        let reach = 0.5 + amount(place) / body.pitch;
        let has_neighbors = cell.cmpgt(UVec3::ZERO).all() && (cell + 1).cmplt(body.size).all();
        !body.cells[index]
            && distances.cells[index] as f32 <= reach * reach
            && place.z > floor
            && has_neighbors
    };
    let mut waiting: Vec<usize> = (0..body.cells.len()).into_par_iter().filter(is_in_reach).collect();
    // From the body outwards, so that material from two sides meets in the middle.
    waiting.par_sort_unstable_by_key(|&index| (distances.cells[index], index));
    let mut thicker = body.clone();
    loop {
        let before = waiting.len();
        // What doesn't fit yet may do so later, when a groove is filled up to there.
        waiting.retain(|&index| {
            let fits = keeps_the_connections(&thicker, index);
            thicker.cells[index] = fits;
            !fits
        });
        if waiting.len() == before {
            return thicker;
        }
    }
}

/// Whether a body still hangs together in the same way after an empty cell is set: the cell touches only one thing, and
/// doesn't cut the space around it in two.
fn keeps_the_connections(body: &Grid<bool>, index: usize) -> bool {
    /// The cell itself among the 27.
    const MIDDLE: usize = 13;
    let (row, layer) = (body.size.x as usize, body.layer_len());
    let first = index - 1 - row - layer;
    let is_set = |i: &usize| body.cells[first + i % 3 + i / 3 % 3 * row + i / 9 * layer];
    let set = (0..27).filter(is_set).fold(0, |set, i| set | 1 << i);
    let space = BY_EDGES[MIDDLE] & !set;
    set != 0 && hang_together(set, set, &AT_ALL) && hang_together(space & BY_FACES[MIDDLE], space, &BY_FACES)
}

/// For each of the 27 cells around a cell, itself included, those that it touches. A cell is a bit of a number.
const BY_FACES: [u32; 27] = touched(1);
const BY_EDGES: [u32; 27] = touched(2);
const AT_ALL: [u32; 27] = touched(3);

/// Cells touch each other if there is at most one step between them in each direction.
const fn touched(most_steps: usize) -> [u32; 27] {
    let mut touched = [0; 27];
    let mut pair = 0_usize;
    while pair < 27 * 27 {
        let (a, b) = (pair / 27, pair % 27);
        let (x, y, z) = ((a % 3).abs_diff(b % 3), (a / 3 % 3).abs_diff(b / 3 % 3), (a / 9).abs_diff(b / 9));
        if a != b && x <= 1 && y <= 1 && z <= 1 && x + y + z <= most_steps {
            touched[a] |= 1 << b;
        }
        pair += 1;
    }
    touched
}

/// Whether some cells hang together through a set of cells.
fn hang_together(cells: u32, through: u32, touched: &[u32; 27]) -> bool {
    let mut reached = cells & cells.wrapping_neg();
    let mut next = reached;
    while next != 0 {
        let new = touched[next.trailing_zeros() as usize] & through & !reached;
        next = next & (next - 1) | new;
        reached |= new;
    }
    cells & !reached == 0
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{
        glam::{Vec3Swizzles, vec2, vec3},
        voxel::{Neighbors, parts},
    };

    use super::*;
    use crate::cells::grow;

    /// A body in 60 cells of 1 mm in every direction.
    fn body(is_inside: impl Fn(Vec3) -> bool) -> Grid<bool> {
        let mut cells = Grid::filled(UVec3::splat(60), vec3(-30.0, -30.0, 0.0), 1.0, false);
        cells.cells = (0..cells.cells.len()).map(|i| is_inside(cells.center_at(i))).collect();
        cells
    }

    /// Thickens everything.
    fn thickened(body: &Grid<bool>, amount: f32) -> Grid<bool> {
        thicken(body, |_| amount, 0.0)
    }

    /// Number of parts of a body and of the space around it.
    fn count_parts(body: &Grid<bool>) -> (usize, usize) {
        let space = body.with_cells(body.cells.iter().map(|cell| !cell).collect());
        (parts(body, Neighbors::All).sizes.len(), parts(&space, Neighbors::Faces).sizes.len())
    }

    #[test]
    fn legs_stay_apart() {
        let leg = |p: Vec3, x| p.xy().distance(vec2(x, 0.0)) < 5.0 && (10.0..50.0).contains(&p.z);
        let after = thickened(&body(|p| leg(p, -7.0) || leg(p, 7.0)), 6.0);
        assert_eq!(count_parts(&after), (2, 1));
        // Nothing but one layer of cells is empty between them.
        let empty = (-11..11).filter(|&x| {
            let cell = after.cell_at(vec3(x as f32 + 0.5, 0.0, 30.0)).unwrap();
            !after.cells[after.index(cell)]
        });
        assert_eq!(empty.count(), 1);
    }

    #[test]
    fn holes_stay_open() {
        let ring = body(|p| (5.0..10.0).contains(&p.yz().distance(vec2(0.0, 30.0))) && p.x.abs() < 3.0);
        let after = thickened(&ring, 7.0);
        assert!(after.count() > 5 * ring.count());
        let is_hole = |y: u32, z: u32| (0..60).all(|x| !after.cells[after.index(UVec3::new(x, y, z))]);
        let holes = (20..40).flat_map(|y| (20..40).map(move |z| (y, z))).filter(|&(y, z)| is_hole(y, z));
        assert_eq!(holes.count(), 1);
    }

    #[test]
    fn corners_and_grooves_are_filled() {
        // The groove is wider at its bottom than at its top, where its sides meet first.
        let groove =
            |p: Vec3| p.yz().distance(vec2(-5.0, 22.0)) < 4.0 || (p.z > 22.0 && (p.y + 5.0).abs() < 1.0);
        let step = |p: Vec3| p.z < 30.0 || p.y > 8.0;
        let block = body(|p| {
            p.xy().abs().max_element() < 20.0 && (10.0..45.0).contains(&p.z) && step(p) && !groove(p)
        });
        let after = thickened(&block, 5.0);
        assert!(after.cells == grow(&block, 5.5).cells);
    }
}
