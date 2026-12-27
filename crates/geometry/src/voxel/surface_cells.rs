//! The cells a surface passes through.

use std::array;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use glam::{DVec3, UVec3};
use rayon::prelude::*;

use super::from_mesh::{CellsError, grid_around, in_cells};
use crate::{Grid, Mesh};

/// Marks every cell the surface passes through; where it lies exactly between two cells, both.
/// The grid reaches `margin` cells beyond the mesh on every side.
pub fn surface_cells(mesh: &Mesh, pitch: f32, margin: u32) -> Result<Grid<bool>, CellsError> {
    let grid = grid_around(mesh, pitch, margin)?;
    let marks: Vec<_> = (0..grid.cells.len()).into_par_iter().map(|_| AtomicBool::new(false)).collect();
    mesh.triangles.par_iter().for_each(|&triangle| {
        let corners = mesh.corners(triangle).map(|point| in_cells(&grid, point));
        let [a, b, c] = corners;
        // Includes the cells whose border the triangle only just reaches.
        let first = (a.min(b).min(c).ceil() - 1.0).as_uvec3();
        let last = a.max(b).max(c).floor().as_uvec3().min(grid.size - 1);
        mark(&Shadows::of(corners), first, last, &|cell| marks[grid.index(cell)].store(true, Relaxed));
    });
    Ok(grid.with_cells(marks.into_par_iter().map(AtomicBool::into_inner).collect()))
}

/// Marks the cells of a block that a triangle touches, by halving the block until single cells are left.
/// Each of them has to touch the box around the triangle.
fn mark(triangle: &Shadows, first: UVec3, last: UVec3, mark_cell: &impl Fn(UVec3)) {
    if first == last {
        return mark_cell(first);
    }
    let axis = (last - first).max_position();
    let (mut middle, mut next) = (last, first);
    middle[axis] = (first[axis] + last[axis]) / 2;
    next[axis] = middle[axis] + 1;
    for (first, last) in [(first, middle), (next, last)] {
        if triangle.touches(first.as_dvec3(), last.as_dvec3() + 1.0) {
            mark(triangle, first, last, mark_cell);
        }
    }
}

/// The shadows of a triangle on ten lines, each with its lower and upper end. If a box doesn't touch the triangle,
/// their shadows are apart on one of these lines or on an axis of the grid (separating axis theorem).
struct Shadows([(DVec3, f64, f64); 10]);

/// Boxes count as this much larger, in cells. Otherwise rounding could hide a triangle that lies exactly between
/// two cells from both of them, and leave a hole in the surface.
const SLACK: f64 = 1e-6;

impl Shadows {
    fn of([a, b, c]: [DVec3; 3]) -> Self {
        let edges = [b - a, c - b, a - c];
        Self(array::from_fn(|i| {
            let line = if i < 9 { edges[i / 3].cross(DVec3::AXES[i % 3]) } else { edges[0].cross(edges[1]) };
            let [a, b, c] = [a, b, c].map(|corner| line.dot(corner));
            (line, a.min(b).min(c), a.max(b).max(c))
        }))
    }

    /// Whether the triangle touches a box, if their shadows on the axes of the grid do.
    fn touches(&self, low: DVec3, high: DVec3) -> bool {
        let (middle, half) = ((low + high) / 2.0, (high - low) / 2.0 + SLACK);
        self.0.iter().all(|&(line, from, to)| {
            let (place, reach) = (line.dot(middle), line.abs().dot(half));
            from <= place + reach && place - reach <= to
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::voxel::testing::noise;

    /// Cuts everything off a triangle that lies outside a cell and tells whether something is left.
    /// The cell counts as larger by `slack` on every side.
    fn passes_through(triangle: [DVec3; 3], cell: UVec3, slack: f64) -> bool {
        let mut outline = triangle.to_vec();
        for (axis, side) in (0..3).flat_map(|axis| [(axis, 0.0), (axis, 1.0)]) {
            let depth =
                |point: DVec3| (point[axis] - f64::from(cell[axis]) - side) * (1.0 - 2.0 * side) + slack;
            let mut kept = Vec::new();
            for (i, &from) in outline.iter().enumerate() {
                let to = outline[(i + 1) % outline.len()];
                if depth(from) >= 0.0 {
                    kept.push(from);
                }
                if (depth(from) < 0.0) != (depth(to) < 0.0) {
                    kept.push(from + (to - from) * (depth(from) / (depth(from) - depth(to))));
                }
            }
            outline = kept;
        }
        !outline.is_empty()
    }

    #[test]
    fn marks_the_cells_a_triangle_passes_through() {
        for (i, numbers) in noise([3, 3, 300], 0).cells.chunks(9).enumerate() {
            // From specks to triangles across the whole grid.
            let size = [0.3, 1.0, 4.0][i % 3];
            let corners = numbers.chunks(3).map(|corner| Vec3::from_slice(corner) * size);
            let mesh = Mesh::new(corners.collect(), vec![[0, 1, 2]]);
            let marks = surface_cells(&mesh, 0.31, 1).unwrap();
            let corners = mesh.corners([0, 1, 2]).map(|corner| in_cells(&marks, corner));
            for (i, &marked) in marks.cells.iter().enumerate() {
                assert!(marked || !passes_through(corners, marks.cell(i), -1e-5));
                assert!(!marked || passes_through(corners, marks.cell(i), 1e-5));
            }
        }
    }

    #[test]
    fn marks_both_sides_of_a_face_between_cells() {
        for numbers in noise([2, 1, 500], 0).cells.chunks(2) {
            let corners = vec![Vec3::ZERO, Vec3::X * numbers[0], Vec3::Y * numbers[1]];
            // The mesh gives the grid its place, so this triangle lies exactly between the layers 1 and 2.
            // Cells of 0.3 lead to rounding, unlike those of 0.25.
            let marks = surface_cells(&Mesh::new(corners, vec![[0, 1, 2]]), 0.3, 2).unwrap();
            let layers: Vec<_> = marks.cells.chunks(marks.layer_len()).collect();
            assert!(layers[1].contains(&true));
            assert_eq!(layers[1], layers[2]);
        }
    }

    #[test]
    fn marks_points_and_lines_too() {
        let corners = vec![Vec3::ZERO, Vec3::new(10.0, 10.0, 0.0), Vec3::new(5.5, 5.5, 0.0)];
        let line = surface_cells(&Mesh::new(corners.clone(), vec![[0, 1, 2]]), 1.0, 0).unwrap();
        assert!((0..10).all(|i| line.cells[line.index(UVec3::new(i, i, 0))]));
        let point = surface_cells(&Mesh::new(corners, vec![[2, 2, 2]]), 1.0, 0).unwrap();
        assert_eq!((0..100).filter(|&i| point.cells[i]).collect::<Vec<_>>(), [55]);
    }
}
