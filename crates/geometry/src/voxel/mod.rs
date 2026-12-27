//! Solid bodies as grids of cells: distances, filling, parts, and the way back to a mesh.
//!
//! Every function gives the same result whatever the number of threads.

mod blur;
mod cube;
mod distance;
mod enclosed;
mod from_mesh;
mod parts;
mod runs;
mod solid_cells;
mod surface_cells;
mod to_mesh;

pub use blur::blur;
pub use distance::distance_squared;
pub use enclosed::enclosed;
pub use from_mesh::CellsError;
pub use parts::{Parts, fill_holes, keep_largest, parts, parts_in_layers};
pub use runs::Neighbors;
pub use solid_cells::{mark_inside, solid_cells};
pub use surface_cells::surface_cells;
pub use to_mesh::to_mesh;

use glam::UVec3;

/// Cells per row and per layer, for splitting a grid with `chunks`, which doesn't take 0.
fn row_and_layer(size: UVec3) -> (usize, usize) {
    let size = size.as_usizevec3();
    (size.x.max(1), (size.x * size.y).max(1))
}

/// Splits a grid into upright planes along X and Z, each with its rows from the lowest layer up.
/// This way threads can work along Z, every one on cells of its own.
fn upright_planes<T>(cells: &mut [T], size: UVec3) -> Vec<Vec<&mut [T]>> {
    let count = if cells.is_empty() { 0 } else { size.y as usize };
    let mut planes: Vec<_> = (0..count).map(|_| Vec::with_capacity(size.z as usize)).collect();
    for (i, row) in cells.chunks_mut(row_and_layer(size).0).enumerate() {
        planes[i % count].push(row);
    }
    planes
}

/// Made-up grids and meshes for the tests of this module.
#[cfg(test)]
mod testing {
    use glam::{BVec3, UVec3, Vec3};

    use crate::{Grid, Mesh};

    /// Values from 0 to 1 that look random but are always the same.
    pub fn noise(size: [u32; 3], seed: u64) -> Grid<f32> {
        let grid = Grid::filled(UVec3::from(size), Vec3::new(-1.0, 2.0, 0.5), 0.25, ());
        let value = |i: usize| {
            let mixed = (i as u64 ^ seed << 32).wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mixed = (mixed ^ mixed >> 31).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            (mixed >> 40) as f32 / (1 << 24) as f32
        };
        grid.with_cells((0..grid.cells.len()).map(value).collect())
    }

    /// Grid in which about this share of the cells is set.
    pub fn speckles(size: [u32; 3], share: f32) -> Grid<bool> {
        let noise = noise(size, 0);
        noise.with_cells(noise.cells.iter().map(|&value| value < share).collect())
    }

    /// 1 for set cells and 0 for empty ones.
    pub fn as_values(set: &Grid<bool>) -> Grid<f32> {
        set.with_cells(set.cells.iter().map(|&cell| f32::from(u8::from(cell))).collect())
    }

    /// Box with sides along the axes.
    pub fn cuboid(low: Vec3, high: Vec3) -> Mesh {
        let corner = |i: u32| Vec3::select(BVec3::new(i & 1 > 0, i & 2 > 0, i & 4 > 0), high, low);
        let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let triangles = sides.into_iter().flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]]);
        Mesh::new((0..8).map(corner).collect(), triangles.collect())
    }
}
