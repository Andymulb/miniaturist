//! From voxels with 7 numbers each to triangles (a flexible dual grid).
//!
//! Every voxel has one point: numbers 0 to 2 say where in the voxel. Numbers 3 to 5 say whether the surface crosses the
//! edge along x, y or z; then the points of the 4 voxels around that edge form a square. Number 6 decides along which
//! diagonal the square is cut.
//!
//! Follows `flexible_dual_grid_to_mesh` of TRELLIS.2 and its replacement in trellis-mac (both MIT).

use std::collections::HashMap;

use miniaturist_geometry::{Mesh, glam::Vec3};
use rayon::prelude::*;

use crate::voxels::Voxel;

/// The 4 voxels around an edge along x, y or z.
const AROUND: [[Voxel; 4]; 3] = [
    [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
    [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
    [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]],
];

/// The mesh in a cube from -0.5 to 0.5. `size`: cells along one side of the grid, 512 or 1024.
pub fn mesh(voxels: &[Voxel], values: &[f32], size: u32) -> Mesh {
    let cell = 1. / size as f32;
    let value = |i: usize, k: usize| values[i * 7 + k];
    let point = |(i, v): (usize, &Voxel)| {
        Vec3::from_array(
            [0, 1, 2].map(|k| (v[k] as f32 + (2. / (1. + (-value(i, k)).exp()) - 0.5)) * cell - 0.5),
        )
    };
    let points = voxels.par_iter().enumerate().map(point).collect();
    let row: HashMap<Voxel, u32> = voxels.iter().enumerate().map(|(i, v)| (*v, i as u32)).collect();
    // softplus
    let weight = |i: u32| (value(i as usize, 6) as f64).exp().ln_1p() as f32;
    let square = |i: usize, axis: usize| -> Option<[u32; 4]> {
        let v = voxels[i];
        let mut q = [0; 4];
        for (q, a) in q.iter_mut().zip(AROUND[axis]) {
            *q = *row.get(&[v[0] + a[0], v[1] + a[1], v[2] + a[2]])?;
        }
        Some(q)
    };
    let of_voxel = |i: usize| {
        let crossed = (0..3).filter(move |axis| value(i, 3 + axis) > 0.);
        crossed.filter_map(move |axis| square(i, axis)).flat_map(move |[a, b, c, d]| {
            if weight(a) * weight(c) > weight(b) * weight(d) {
                [[a, b, c], [a, c, d]]
            } else {
                [[a, b, d], [d, b, c]]
            }
        })
    };
    let triangles = (0..voxels.len()).into_par_iter().flat_map_iter(of_voxel).collect();
    Mesh::new(points, triangles)
}
