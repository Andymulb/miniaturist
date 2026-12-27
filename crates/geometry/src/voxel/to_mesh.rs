//! From cells back to a mesh, with marching cubes. The corners of the cubes are the middles of the cells.

use std::mem::swap;
use std::ops::Range;

use glam::Vec3;
use rayon::prelude::*;

use super::cube::TRIANGLES;
use super::row_and_layer;
use crate::{Grid, Mesh};

/// Layers of cubes that a thread works on at a time.
const SLAB: usize = 8;

/// The surface where the values cross 0.5, with values above it inside. It is closed, and every edge has two
/// triangles: beyond the border of the grid, everything counts as 0.
pub fn to_mesh(values: &Grid<f32>) -> Mesh {
    // The first and the last cubes reach beyond the border.
    let layers = values.size.z as usize + 1;
    let slabs: Vec<_> = (0..layers)
        .into_par_iter()
        .step_by(SLAB)
        .map(|start| slab(values, start..layers.min(start + SLAB)))
        .collect();
    let mut mesh = Mesh::default();
    mesh.positions.reserve_exact(slabs.iter().map(|slab| slab.positions.len()).sum());
    mesh.triangles.reserve_exact(slabs.iter().map(|slab| slab.triangles.len()).sum());
    for slab in slabs {
        let offset = mesh.positions.len() as u32;
        mesh.positions.extend(slab.positions);
        mesh.triangles.extend(slab.triangles.into_iter().map(|corners| corners.map(|point| point + offset)));
    }
    mesh
}

/// The surface in some layers of cubes. The points at the upper end belong to the next slab, which begins with them.
/// So the triangles can use their numbers already, but the points themselves are left out.
fn slab(values: &Grid<f32>, layers: Range<usize>) -> Mesh {
    let mut mesh = Mesh::default();
    let mut own_points = 0;
    let (mut low, mut high) = (Layer::new(values), Layer::new(values));
    low.read(layers.start);
    low.add_level_points(&mut mesh.positions);
    for z in layers {
        high.read(z + 1);
        low.add_upright_points(&high, &mut mesh.positions);
        own_points = mesh.positions.len();
        high.add_level_points(&mut mesh.positions);
        add_triangles(&low, &high, &mut mesh.triangles);
        swap(&mut low, &mut high);
    }
    mesh.positions.truncate(own_points);
    mesh
}

/// A layer of the grid with a rim of zeros around it.
struct Layer<'a> {
    grid: &'a Grid<f32>,
    /// Number of the layer. 0 is the rim below the grid.
    z: usize,
    /// Length of a row.
    row: usize,
    values: Vec<f32>,
    /// Which cells lie inside, of a cell (bit 0) and the next ones along X (bit 1), Y (bit 2) and both (bit 3).
    squares: Vec<u8>,
    /// Number of the point between a cell and the next one along X, Y and Z, if the surface passes there.
    points: Vec<[u32; 3]>,
}

impl<'a> Layer<'a> {
    fn new(grid: &'a Grid<f32>) -> Self {
        let row = grid.size.x as usize + 2;
        let count = row * (grid.size.y as usize + 2);
        Self {
            grid,
            z: 0,
            row,
            values: vec![0.0; count],
            squares: vec![0; count],
            points: vec![[0; 3]; count],
        }
    }

    fn read(&mut self, z: usize) {
        self.z = z;
        self.values.fill(0.0);
        let (row, layer) = row_and_layer(self.grid.size);
        let cells = z.checked_sub(1).and_then(|z| self.grid.cells.chunks(layer).nth(z)).unwrap_or_default();
        for (values, cells) in self.values.chunks_mut(self.row).skip(1).zip(cells.chunks(row)) {
            values[1..=row].copy_from_slice(cells);
        }
        // Squares that reach from the end of a row to the start of the next one lie in the rim.
        let bit = |value, place| u8::from(is_inside(value)) << place;
        let pairs = self.values.windows(2).zip(self.values[self.row..].windows(2));
        for (square, (near, far)) in self.squares.iter_mut().zip(pairs) {
            *square = bit(near[0], 0) | bit(near[1], 1) | bit(far[0], 2) | bit(far[1], 3);
        }
    }

    /// Adds the points between neighbours in this layer.
    fn add_level_points(&mut self, positions: &mut Vec<Vec3>) {
        for (cell, &square) in self.squares.iter().enumerate() {
            if square == 0b0000 || square == 0b1111 {
                continue;
            }
            for (axis, step) in [1, self.row].into_iter().enumerate() {
                let ends = [self.values[cell], self.values[cell + step]];
                if is_inside(ends[0]) != is_inside(ends[1]) {
                    self.points[cell][axis] = positions.len() as u32;
                    positions.push(self.point_between(cell, axis, ends));
                }
            }
        }
    }

    /// Adds the points between this layer and the one above.
    fn add_upright_points(&mut self, above: &Self, positions: &mut Vec<Vec3>) {
        for (cell, (&value, &above)) in self.values.iter().zip(&above.values).enumerate() {
            if is_inside(value) != is_inside(above) {
                self.points[cell][2] = positions.len() as u32;
                positions.push(self.point_between(cell, 2, [value, above]));
            }
        }
    }

    /// Where the surface passes between the middles of a cell and of the next one along an axis.
    fn point_between(&self, cell: usize, axis: usize, values: [f32; 2]) -> Vec3 {
        // Less one cell for the rim, plus half a cell to the middle.
        let mut place = Vec3::new((cell % self.row) as f32, (cell / self.row) as f32, self.z as f32) - 0.5;
        place[axis] += (0.5 - values[0]) / (values[1] - values[0]);
        self.grid.origin + place * self.grid.pitch
    }
}

fn is_inside(value: f32) -> bool {
    value > 0.5
}

/// Adds the triangles of all cubes between two layers.
fn add_triangles(low: &Layer, high: &Layer, triangles: &mut Vec<[u32; 3]>) {
    let patterns = &*TRIANGLES;
    let steps = [0, 1, low.row, low.row + 1];
    for (cell, (low_square, high_square)) in low.squares.iter().zip(&high.squares).enumerate() {
        for edges in &patterns[usize::from(low_square | high_square << 4)] {
            triangles.push(edges.map(|edge| {
                let (layer, corner) =
                    if edge.corner < 4 { (low, edge.corner) } else { (high, edge.corner - 4) };
                layer.points[cell + steps[usize::from(corner)]][usize::from(edge.axis)]
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::UVec3;

    use super::*;
    use crate::voxel::testing::{as_values, noise, speckles};
    use crate::voxel::{Neighbors, parts};

    #[test]
    fn closes_every_pattern_with_any_neighbours() {
        for pattern in 0..256 {
            // The pattern in many places, always with noise around it.
            let mut values = noise([14, 14, 14], pattern);
            for i in 0..values.cells.len() {
                let (block, corner) = (values.cell(i) / 2, values.cell(i) % 2);
                if block % 2 == UVec3::ONE {
                    let is_inside = pattern >> corner.dot(UVec3::new(1, 2, 4)) & 1 == 1;
                    values.cells[i] = values.cells[i] / 2.0 + if is_inside { 0.501 } else { 0.0 };
                }
            }
            assert!(to_mesh(&values).surface().is_closed(), "{pattern:08b}");
        }
    }

    #[test]
    fn closes_noise_up_to_the_border() {
        for (size, offset) in [([20, 17, 30], 0.0), ([5, 40, 9], 0.3), ([31, 6, 25], -0.3), ([1, 1, 1], 0.5)]
        {
            let mut values = noise(size, 1);
            values.cells.iter_mut().for_each(|value| *value += offset);
            let mesh = to_mesh(&values);
            assert!(mesh.surface().is_closed());
            assert!(mesh.volume() > 0.0);
        }
        assert!(to_mesh(&noise([0, 3, 4], 1)).is_empty());
    }

    #[test]
    fn turns_one_cell_into_an_octahedron() {
        let mut values = noise([3, 3, 12], 0);
        values.cells.fill(0.0);
        let cell = UVec3::new(1, 1, 7);
        let index = values.index(cell);
        values.cells[index] = 2.0;
        let mesh = to_mesh(&values);
        assert_eq!((mesh.positions.len(), mesh.triangles.len()), (6, 8));
        let reach = 0.75 * values.pitch;
        assert!(mesh.positions.iter().all(|p| (p.distance(values.center(cell)) - reach).abs() < 1e-6));
        assert!((mesh.volume() - 4.0 / 3.0 * f64::from(reach).powi(3)).abs() < 1e-6);
    }

    #[test]
    fn counts_one_half_as_outside() {
        let mut values = noise([3, 4, 5], 0);
        values.cells.fill(0.5);
        assert!(to_mesh(&values).is_empty());
    }

    #[test]
    fn puts_the_points_where_the_values_cross_one_half() {
        let values = noise([9, 10, 11], 0);
        let slope = Vec3::new(0.9, -0.5, 0.7);
        let middle = values.center(UVec3::new(4, 5, 5));
        let height = |place: Vec3| slope.dot(place - middle) + 0.03;
        let cells = (0..values.cells.len()).map(|i| height(values.center_at(i)) + 0.5);
        let values = values.with_cells(cells.collect());
        let mesh = to_mesh(&values);
        let (low, high) = (values.center(UVec3::ZERO), values.center(values.size - 1));
        let inner = mesh.positions.iter().filter(|p| p.cmpge(low).all() && p.cmple(high).all());
        assert!(inner.clone().count() > 50);
        assert!(inner.clone().all(|&p| height(p).abs() < 1e-5));
    }

    #[test]
    fn separates_cells_that_share_no_face() {
        let set = speckles([12, 13, 14], 0.15);
        let (_, bodies) = to_mesh(&as_values(&set)).body_labels();
        assert_eq!(bodies, parts(&set, Neighbors::Faces).sizes.len());
    }
}
