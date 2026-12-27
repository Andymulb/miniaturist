//! The cells inside a closed mesh.

use std::sync::atomic::{AtomicI8, Ordering::Relaxed};

use glam::{DVec3, UVec3};
use rayon::prelude::*;

use super::from_mesh::{CellsError, grid_around};
use super::row_and_layer;
use crate::{Grid, Mesh};

/// Marks every cell whose middle lies inside a closed mesh, whose bodies may overlap.
/// The grid reaches `margin` cells beyond the mesh on every side.
pub fn solid_cells(mesh: &Mesh, pitch: f32, margin: u32) -> Result<Grid<bool>, CellsError> {
    let mut grid = grid_around(mesh, pitch, margin)?;
    mark_inside(mesh, &mut grid);
    Ok(grid)
}

/// Marks every cell whose middle lies inside a closed mesh, whose bodies may overlap, and clears the others.
/// The mesh may go on beyond the grid.
pub fn mark_inside(mesh: &Mesh, grid: &mut Grid<bool>) {
    // How often a row of middles enters the mesh right before a cell, minus how often it leaves it there.
    let entries: Vec<_> = (0..grid.cells.len()).into_par_iter().map(|_| AtomicI8::new(0)).collect();
    let (origin, pitch) = (grid.origin.as_dvec3(), f64::from(grid.pitch));
    mesh.triangles.par_iter().for_each(|&triangle| {
        let corners = mesh.corners(triangle).map(|point| (point.as_dvec3() - origin) / pitch);
        for_each_crossing(corners, grid.size, |cell, entry| {
            if cell.x < grid.size.x {
                entries[grid.index(cell)].fetch_add(entry, Relaxed);
            }
        });
    });
    let (row, _) = row_and_layer(grid.size);
    grid.cells.par_chunks_mut(row).zip(entries.par_chunks(row)).for_each(|(cells, entries)| {
        let mut depth = 0i8;
        for (cell, entry) in cells.iter_mut().zip(entries) {
            depth = depth.wrapping_add(entry.load(Relaxed));
            *cell = depth != 0;
        }
    });
}

/// Finds the rows of cell middles that pass through a triangle. Calls `found` with the first cell behind the
/// triangle, and with 1 if the row enters the mesh there or -1 if it leaves it. That cell can lie behind the grid.
///
/// A row that hits an edge or a corner is counted by exactly one of the triangles there. For that, every range
/// includes its lower end but not the upper one, and triangles with a common edge work out the same numbers for it.
fn for_each_crossing([a, b, c]: [DVec3; 3], size: UVec3, mut found: impl FnMut(UVec3, i8)) {
    for z in first_middle(a.z.min(b.z).min(c.z))..first_middle(a.z.max(b.z).max(c.z)).min(size.z) {
        let height = f64::from(z) + 0.5;
        let (mut rising, mut falling) = (a, a);
        for (from, to) in [(a, b), (b, c), (c, a)] {
            match (from.z <= height, to.z <= height) {
                (true, false) => rising = point_at(height, from, to),
                (false, true) => falling = point_at(height, to, from),
                _ => {}
            }
        }
        let (left, right, entry) =
            if rising.y < falling.y { (rising, falling, 1) } else { (falling, rising, -1) };
        for y in first_middle(left.y)..first_middle(right.y).min(size.y) {
            let part = (f64::from(y) + 0.5 - left.y) / (right.y - left.y);
            found(UVec3::new(first_middle(left.x + (right.x - left.x) * part), y, z), entry);
        }
    }
}

/// The first cell along an axis whose middle doesn't lie before a place, or the very first one of the grid.
fn first_middle(place: f64) -> u32 {
    (place - 0.5).ceil() as u32
}

/// Where an edge reaches a height between its ends.
fn point_at(height: f64, low: DVec3, high: DVec3) -> DVec3 {
    low + (high - low) * ((height - low.z) / (high.z - low.z))
}

#[cfg(test)]
mod tests {
    use glam::{Affine3A, EulerRot, Quat, Vec3};

    use super::*;
    use crate::voxel::testing::{as_values, cuboid, speckles};
    use crate::voxel::to_mesh;

    /// Cells of some bodies between (0, 0, 0) and (10, 10, 10), 1 wide. Two small boxes hold the grid in place.
    fn cells_of(bodies: &[Mesh]) -> Grid<bool> {
        let mut mesh = cuboid(Vec3::ZERO, Vec3::splat(0.1));
        mesh.append(&cuboid(Vec3::splat(9.9), Vec3::splat(10.0)));
        bodies.iter().for_each(|body| mesh.append(body));
        solid_cells(&mesh, 1.0, 1).unwrap()
    }

    #[test]
    fn counts_middles_on_the_surface_for_one_side() {
        let (low, high) = (Vec3::new(2.5, 3.5, 1.5), Vec3::new(6.5, 8.5, 4.5));
        let whole = cells_of(&[cuboid(low, high)]);
        for (i, &inside) in whole.cells.iter().enumerate() {
            let middle = whole.center_at(i);
            assert_eq!(inside, middle.cmpge(low).all() && middle.cmplt(high).all());
        }
        for axis in 0..3 {
            // Two halves touch where the middles lie.
            let (mut end, mut start) = (high, low);
            (end[axis], start[axis]) = (low[axis] + 2.0, low[axis] + 2.0);
            let (first, second) = (cells_of(&[cuboid(low, end)]), cells_of(&[cuboid(start, high)]));
            assert_eq!(first.count() + second.count(), whole.count());
            assert!((0..whole.cells.len()).all(|i| whole.cells[i] == (first.cells[i] || second.cells[i])));
        }
    }

    #[test]
    fn comes_back_to_the_cells_a_mesh_was_made_of() {
        // Every row of middles runs through corners of this mesh.
        for share in [0.1, 0.3, 0.5, 0.7, 0.9] {
            let set = speckles([13, 9, 11], share);
            let again = solid_cells(&to_mesh(&as_values(&set)), set.pitch, 0).unwrap();
            assert_eq!(again.size, set.size);
            assert_eq!(again.cells, set.cells);
        }
    }

    #[test]
    fn finds_the_inside_of_turned_boxes() {
        for turn in 0..20 {
            let turn = Quat::from_euler(EulerRot::XYZ, turn as f32, 0.7 * turn as f32, 0.3);
            let place = Affine3A::from_rotation_translation(turn, Vec3::splat(5.0));
            let size = Vec3::new(3.0, 1.5, 2.2);
            let mut body = cuboid(-size, size);
            body.transform(place);
            let cells = cells_of(&[body]);
            for (i, &inside) in cells.cells.iter().enumerate() {
                let middle = place.inverse().transform_point3(cells.center_at(i));
                let depth = (size - middle.abs()).min_element();
                assert!(depth.abs() < 1e-4 || inside == (depth > 0.0));
            }
        }
    }

    #[test]
    fn a_grid_can_show_a_part_of_the_mesh() {
        let mut body = cuboid(Vec3::new(-4.0, -2.0, -3.0), Vec3::new(4.0, 2.0, 3.0));
        body.transform(Affine3A::from_rotation_translation(Quat::from_rotation_y(0.4), Vec3::splat(5.0)));
        let whole = cells_of(&[body.clone()]);
        for (low, high) in [([3, 4, 2], [9, 7, 8]), ([0, 0, 5], [12, 5, 12])] {
            let (low, high) = (UVec3::from(low), UVec3::from(high));
            let mut part = Grid::filled(high - low, whole.origin + low.as_vec3(), 1.0, true);
            mark_inside(&body, &mut part);
            assert!(part.count() > 30);
            let of_whole = |i| whole.cells[whole.index(part.cell(i) + low)];
            assert!((0..part.cells.len()).all(|i| part.cells[i] == of_whole(i)));
        }
    }

    #[test]
    fn finds_the_inside_of_a_ball() {
        let fine = Grid::filled(UVec3::splat(40), Vec3::splat(-5.0), 0.25, ());
        let values = (0..fine.cells.len()).map(|i| 4.5 - fine.center_at(i).length());
        let ball = to_mesh(&fine.with_cells(values.collect()));
        let cells = solid_cells(&ball, 0.37, 1).unwrap();
        for (i, &inside) in cells.cells.iter().enumerate() {
            let depth = 4.0 - cells.center_at(i).length();
            assert!(depth.abs() < 0.01 || inside == (depth > 0.0));
        }
    }

    #[test]
    fn joins_bodies_that_overlap() {
        let bodies = [cuboid(Vec3::ONE, Vec3::splat(6.0)), cuboid(Vec3::splat(4.0), Vec3::splat(9.0))];
        assert_eq!(cells_of(&bodies).count(), 2 * 125 - 8);
    }

    #[test]
    fn does_not_care_which_side_the_triangles_face() {
        let mut body = [cuboid(Vec3::ONE, Vec3::splat(6.0))];
        let expected = cells_of(&body);
        body[0].invert();
        assert_eq!(cells_of(&body), expected);
    }
}
