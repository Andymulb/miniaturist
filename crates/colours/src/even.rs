//! Evens out what changes slowly over the surface, such as light and shadow, and keeps what changes quickly: the markings.
//!
//! The differences between neighbouring points stay where the colour is steep, and go elsewhere. Then the colours are put
//! together again from the differences that are left.

use miniaturist_geometry::{Mesh, glam::Vec3};
use rayon::prelude::*;

use crate::net::Net;

/// Finer changes than so many mm don't tell how steep a colour is.
const REACH: f32 = 1.0;
/// Below the first steepness there is no border, from the second one on it's a full one. In CIELAB units per mm.
const STEEP: [f32; 2] = [1.5, 3.5];
/// Over so many mm, the colours keep to what they were.
const HOLD: f32 = 25.0;
const MOST_STEPS: usize = 1500;

/// Colours in CIELAB, evened out.
pub(crate) fn even(mesh: &Mesh, net: &Net, colours: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let wide = net.spread(colours, REACH);
    let is_border = |steepness: f32| {
        let share = ((steepness - STEEP[0]) / (STEEP[1] - STEEP[0])).clamp(0.0, 1.0);
        share * share * (3.0 - 2.0 * share)
    };
    let border: Vec<f32> = steepness(mesh, net, &wide).into_iter().map(is_border).collect();

    let hold = 1.0 / HOLD.powi(2);
    let own: Vec<f32> = (0..colours.len()).map(|i| net.area(i).max(1e-9) * hold).collect();
    let kept = |i: usize| {
        let colour = Vec3::from(colours[i]);
        let differences = net.around(i).iter().map(|&(other, weight)| {
            let other = other as usize;
            (colour - Vec3::from(colours[other])) * (weight * (border[i] + border[other]) / 2.0)
        });
        (colour * own[i] + differences.sum::<Vec3>()).to_array()
    };
    let right: Vec<_> = (0..colours.len()).into_par_iter().map(kept).collect();
    net.solve(&own, 1.0, &right, colours, MOST_STEPS)
}

/// How steeply the colour changes at each point, per mm.
fn steepness(mesh: &Mesh, net: &Net, colours: &[[f32; 3]]) -> Vec<f32> {
    let normals = mesh.normals();
    let at = |i: usize| {
        if !net.has(i) {
            return 0.0;
        }
        // The plane through the colours around the point, by least squares.
        let across = normals[i].any_orthonormal_vector();
        let along = normals[i].cross(across);
        let (mut xx, mut xy, mut yy) = (1e-6, 0.0, 1e-6);
        let (mut by_x, mut by_y) = (Vec3::ZERO, Vec3::ZERO);
        for &(other, _) in net.around(i) {
            let way = mesh.positions[other as usize] - mesh.positions[i];
            let (x, y) = (way.dot(across), way.dot(along));
            let change = Vec3::from(colours[other as usize]) - Vec3::from(colours[i]);
            let weight = 1.0 / way.length_squared().max(1e-6);
            xx += weight * x * x;
            xy += weight * x * y;
            yy += weight * y * y;
            by_x += change * (weight * x);
            by_y += change * (weight * y);
        }
        let square = xx * yy - xy * xy;
        if square <= 1e-9 * (xx + yy) * (xx + yy) {
            return 0.0;
        }
        let [x, y] = [(by_x * yy - by_y * xy) / square, (by_y * xx - by_x * xy) / square];
        (x.length_squared() + y.length_squared()).sqrt().min(100.0)
    };
    (0..colours.len()).into_par_iter().map(at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::sheet;

    /// A sheet of 40 x 40 mm with a lightness for each point, evened out.
    fn evened(lightness: impl Fn(Vec3) -> f32) -> (Mesh, Vec<f32>) {
        let mesh = sheet(40, |_, _| 0).mesh;
        let net = Net::new(&mesh, |_| true);
        let colours: Vec<_> = mesh.positions.iter().map(|&at| [lightness(at), 10.0, 20.0]).collect();
        let even = even(&mesh, &net, &colours);
        assert!(even.iter().all(|colour| (colour[1] - 10.0).abs() < 0.01 && (colour[2] - 20.0).abs() < 0.01));
        (mesh, even.into_iter().map(|colour| colour[0]).collect())
    }

    #[test]
    fn a_shadow_goes_and_a_marking_stays() {
        let range = |lights: &[f32]| {
            lights.iter().copied().fold(f32::MIN, f32::max) - lights.iter().copied().fold(f32::MAX, f32::min)
        };
        let (_, shadow) = evened(|at| 40.0 + at.x);
        assert!(range(&shadow) < 12.0, "from 40 to {}", range(&shadow));
        let (mesh, marked) = evened(|at| 40.0 + 0.5 * at.x + if at.x > 20.5 { 25.0 } else { 0.0 });
        let side = |is_right: bool| {
            let on = mesh.positions.iter().zip(&marked).filter(|(at, _)| (at.x > 20.5) == is_right);
            on.map(|(_, &light)| light).collect::<Vec<_>>()
        };
        let (left, right) = (side(false), side(true));
        let mean = |lights: &[f32]| lights.iter().sum::<f32>() / lights.len() as f32;
        assert!(mean(&right) - mean(&left) > 18.0, "{} {}", mean(&left), mean(&right));
    }
}
