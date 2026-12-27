//! What the ways from a mesh to cells have in common.

use glam::{DVec3, Vec3};
use rayon::prelude::*;

use crate::{Grid, Mesh};

/// Most cells a mesh can be turned into. With one number per cell that already takes 4 GB.
const MAX_CELLS: u32 = 1 << 30;

/// Why a mesh can't be turned into cells.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum CellsError {
    /// The mesh has no points, or some whose coordinates aren't finite numbers.
    #[error("the mesh has no points or broken coordinates")]
    NoPlace,
    /// Cells with this edge length are too small for the mesh, or the length isn't one at all.
    #[error("the mesh doesn't fit into {MAX_CELLS} cells with an edge length of {0}")]
    TooSmall(f32),
}

/// Empty grid that reaches `margin` cells beyond a mesh on every side.
pub(super) fn grid_around(mesh: &Mesh, pitch: f32, margin: u32) -> Result<Grid<bool>, CellsError> {
    let is_finite = mesh.positions.par_iter().all(|point| point.is_finite());
    let bounds = mesh.bounds().filter(|_| is_finite).ok_or(CellsError::NoPlace)?;
    let (low, high) = (bounds.min.as_dvec3(), bounds.max.as_dvec3());
    let (step, margin) = (f64::from(pitch), f64::from(margin));
    let size = ((high - low) / step).ceil().max(DVec3::ONE) + 2.0 * margin;
    let origin = (low - margin * step).as_vec3();
    if pitch > 0.0 && origin.is_finite() && size.element_product() <= f64::from(MAX_CELLS) {
        Ok(Grid::filled(size.as_uvec3(), origin, pitch, false))
    } else {
        Err(CellsError::TooSmall(pitch))
    }
}

/// A point of the mesh, counted in cells from the origin of its grid. Rounding never moves it out of the grid.
pub(super) fn in_cells(grid: &Grid<bool>, point: Vec3) -> DVec3 {
    let place = (point.as_dvec3() - grid.origin.as_dvec3()) / f64::from(grid.pitch);
    place.clamp(DVec3::ZERO, grid.size.as_dvec3())
}

#[cfg(test)]
mod tests {
    use glam::UVec3;

    use super::*;
    use crate::voxel::testing::cuboid;

    #[test]
    fn surrounds_the_mesh_with_a_margin() {
        let mesh = cuboid(Vec3::new(-1.0, 0.0, 2.0), Vec3::new(1.0, 0.75, 2.0));
        let grid = grid_around(&mesh, 0.5, 3).unwrap();
        assert_eq!((grid.size, grid.origin), (UVec3::new(10, 8, 7), Vec3::new(-2.5, -1.5, 0.5)));
        assert_eq!(in_cells(&grid, mesh.positions[7]), DVec3::new(7.0, 4.5, 3.0));
    }

    #[test]
    fn refuses_what_does_not_fit_into_cells() {
        let mut mesh = cuboid(Vec3::ZERO, Vec3::ONE);
        for pitch in [0.0, -1.0, f32::NAN, f32::INFINITY, 1e-4, f32::MIN_POSITIVE] {
            assert!(matches!(grid_around(&mesh, pitch, 1), Err(CellsError::TooSmall(_))), "{pitch}");
        }
        assert!(matches!(grid_around(&mesh, 1.0, 512), Err(CellsError::TooSmall(_))));
        for value in [f32::NAN, f32::INFINITY] {
            mesh.positions[5].y = value;
            assert_eq!(grid_around(&mesh, 0.1, 1), Err(CellsError::NoPlace));
        }
        assert_eq!(grid_around(&Mesh::default(), 0.1, 1), Err(CellsError::NoPlace));
    }
}
