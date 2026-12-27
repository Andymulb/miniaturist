//! What several steps do with grids of cells.

use std::ops::Range;

use miniaturist_geometry::{
    Grid,
    glam::{IVec3, Vec3},
    voxel::{Neighbors, Parts, distance_squared, parts},
};
use rayon::prelude::*;

/// Applies a function to every cell.
pub(crate) fn map<T: Copy + Sync, U: Copy + Send>(cells: &Grid<T>, value: impl Fn(T) -> U + Sync) -> Grid<U> {
    cells.with_cells(cells.cells.par_iter().map(|&cell| value(cell)).collect())
}

/// The cells at most `radius` cells away from a set one.
pub(crate) fn grow(set: &Grid<bool>, radius: f32) -> Grid<bool> {
    let limit = squared(radius);
    map(&distance_squared(set), |distance| distance <= limit)
}

/// The set cells more than `radius` cells away from every empty one.
pub(crate) fn shrink(set: &Grid<bool>, radius: f32) -> Grid<bool> {
    let limit = squared(radius);
    map(&distance_squared(&map(set, |cell| !cell)), |depth| depth > limit)
}

/// The set cells that aren't set in another grid of the same size.
pub(crate) fn minus(set: &Grid<bool>, other: &Grid<bool>) -> Grid<bool> {
    set.with_cells(set.cells.par_iter().zip(&other.cells).map(|(&cell, &other)| cell && !other).collect())
}

/// The cells that are set in both of two grids of the same size.
pub(crate) fn both(set: &Grid<bool>, other: &Grid<bool>) -> Grid<bool> {
    set.with_cells(set.cells.par_iter().zip(&other.cells).map(|(&cell, &other)| cell && other).collect())
}

/// The largest squared distance, which is a whole number, within a radius in cells. A radius worked out from mm may be
/// a tiny bit too small.
pub(crate) fn squared(radius: f32) -> u32 {
    (radius * radius + 0.01) as u32
}

/// The cells between two corners as a grid of their own. It reaches at most `room` cells beyond the border, where
/// everything is empty.
pub(crate) fn cut_out(grid: &Grid<bool>, from: Vec3, to: Vec3, room: i32) -> Grid<bool> {
    let limit = |cell: Vec3| cell.as_ivec3().clamp(IVec3::splat(-room), grid.size.as_ivec3() + room);
    let low = limit(((from - grid.origin) / grid.pitch).floor());
    let high = limit(((to - grid.origin) / grid.pitch).ceil()).max(low);
    let origin = grid.origin + low.as_vec3() * grid.pitch;
    let mut part = Grid::filled((high - low).as_uvec3(), origin, grid.pitch, false);
    for (whole, own) in common_rows(grid, &part) {
        part.cells[own].copy_from_slice(&grid.cells[whole]);
    }
    part
}

/// The rows of cells that a grid and a cut-out of it have in common, as places in the cells of both.
pub(crate) fn common_rows(grid: &Grid<bool>, part: &Grid<bool>) -> Vec<(Range<usize>, Range<usize>)> {
    let shift = ((part.origin - grid.origin) / grid.pitch).round().as_ivec3();
    let low = shift.max(IVec3::ZERO);
    let high = (shift + part.size.as_ivec3()).min(grid.size.as_ivec3());
    if high.cmple(low).any() {
        return Vec::new();
    }
    let width = (high.x - low.x) as usize;
    let row = |y, z| {
        let first = IVec3::new(low.x, y, z);
        let (whole, own) = (grid.index(first.as_uvec3()), part.index((first - shift).as_uvec3()));
        (whole..whole + width, own..own + width)
    };
    (low.z..high.z).flat_map(|z| (low.y..high.y).map(move |y| (y, z))).map(|(y, z)| row(y, z)).collect()
}

/// The place closest to the middle of some places. The middle itself may lie outside of a bent part.
pub(crate) fn middle(places: &[Vec3]) -> Vec3 {
    let middle = places.iter().sum::<Vec3>() / places.len() as f32;
    let distance = |place: &&Vec3| place.distance_squared(middle);
    places.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).copied().unwrap_or(middle)
}

/// The cells of too thin parts, in connected groups.
pub(crate) fn too_thin(cells: &Grid<bool>, wall: f32) -> Parts {
    parts(&sticking_out(cells, wall, relief(wall)), Neighbors::All)
}

/// How far in mm something thin has to stick out before it counts: more than the relief of fur or raised letters.
pub(crate) fn relief(wall: f32) -> f32 {
    (wall / 2.0).max(1.0)
}

/// The cells that lie more than `beyond` mm outside of all balls that are as thick as a wall and fit into the set cells.
pub(crate) fn sticking_out(cells: &Grid<bool>, wall: f32, beyond: f32) -> Grid<bool> {
    // In cells wider than half a wall, a ball has to go deeper than one cell, or nothing would be too thin.
    let radius = (wall / 2.0 / cells.pitch).max(1.02);
    // The ball fits if its middle is at least that deep, not only deeper.
    minus(cells, &grow(&shrink(cells, radius - 0.02), radius + beyond / cells.pitch))
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{glam::vec3, solid::union, voxel::solid_cells};

    use super::*;
    use crate::shapes::block;

    #[test]
    fn cells_of_every_size_tell_thin_from_sturdy() {
        const WALL: f32 = 1.2;
        let foot = block(vec3(-8.0, -8.0, 0.0), vec3(8.0, 8.0, 5.0));
        for pitch in [0.2, 0.3, 0.45, 0.59, 0.75] {
            let is_thin = |thickness: f32| {
                let sheet = block(vec3(-5.0, -thickness / 2.0, 4.0), vec3(5.0, thickness / 2.0, 14.0));
                let cells = solid_cells(&union(&[&foot, &sheet]).unwrap(), pitch, 5).unwrap();
                !too_thin(&cells, WALL).sizes.is_empty()
            };
            assert!(is_thin(WALL / 2.0) && !is_thin(WALL + pitch), "cells of {pitch} mm");
        }
    }
}
