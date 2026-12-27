//! From voxels with 6 numbers each to the colours of the model's points.
//!
//! Numbers 0 to 2 are red, green and blue from -1 to 1, as sRGB: the colour of the material, more or less without the light
//! in the photo. The others say how metallic, rough and opaque it is. They aren't used: a print knows only colours, and the
//! network calls some animals metallic.
//!
//! TRELLIS.2 reads its voxels by the same rule when it paints a texture.

use std::collections::HashMap;

use miniaturist_geometry::glam::Vec3;
use rayon::prelude::*;

use crate::voxels::Voxel;

/// The colour of each point of the model that [`crate::surface::mesh`] made of the same voxels: the mean of the up to 8
/// voxels around it, the nearer ones counting more. `size`: cells along one side of the grid.
pub fn colors_at(points: &[Vec3], voxels: &[Voxel], values: &[f32], size: u32) -> Vec<[u8; 3]> {
    let row: HashMap<Voxel, usize> = voxels.iter().enumerate().map(|(i, v)| (*v, i)).collect();
    let values = values.as_chunks::<6>().0;
    let color = |(own, point): (usize, &Vec3)| {
        // the middle of a voxel lies at its place + 0.5
        let at = (point + 0.5) * size as f32 - 0.5;
        let low = at.floor();
        let (mut sum, mut total) = (Vec3::ZERO, 0.);
        for corner in 0..8 {
            let near = low + Vec3::from([0, 1, 2].map(|axis| (corner >> axis & 1) as f32));
            let Some(&i) = row.get(&near.to_array().map(|a| a as i32)) else { continue };
            let weight = (1. - (at - near).abs()).element_product();
            sum += weight * Vec3::from_slice(&values[i]);
            total += weight;
        }
        // A point lies in or next to the voxel that it was made of. At the very edge, that voxel's weight is 0.
        let mean = if total > 0. { sum / total } else { Vec3::from_slice(&values[own]) };
        // The original cuts off what comes after the point, too.
        ((mean * 0.5 + 0.5) * 255.).to_array().map(|value| value as u8)
    };
    points.par_iter().enumerate().map(color).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_gets_the_mean_of_the_voxels_that_exist() {
        let voxels = [[2, 2, 2], [3, 2, 2]];
        let mut values = [0.; 12];
        values[..3].copy_from_slice(&[-1., 0., 1.]);
        values[6..9].copy_from_slice(&[1., 0., 1.1]);
        let color = |own, at: [f32; 3]| {
            let mut points = vec![Vec3::ZERO; own];
            points.push(Vec3::from(at) / 8. - 0.5);
            colors_at(&points, &voxels, &values, 8)[own]
        };
        assert_eq!(color(0, [2.5, 2.5, 2.5]), [0, 127, 255]);
        assert_eq!(color(0, [2.75, 2.5, 2.5]), [63, 127, 255]);
        // What is missing around a point doesn't make it darker.
        assert_eq!(color(1, [3.75, 3., 2.]), [255, 127, 255]);
        // Only its own voxel is left where all weights are 0.
        assert_eq!(color(1, [4.5, 2.5, 2.5]), [255, 127, 255]);
    }
}
