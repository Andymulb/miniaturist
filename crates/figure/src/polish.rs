//! Smooths the surface where a person asked for it, and where the raw model gives no hold: the cells leave steps there.

use miniaturist_geometry::{Mesh, glam::Vec3};
use rayon::prelude::*;

use crate::{Repair, repair::Area};

/// Rounds of averaging. At full strength they even out what is narrower than about 12 cells.
const ROUNDS: usize = 100;

/// Strength where the surface only follows the cells. It evens out what is narrower than about 6 cells.
const ON_CELLS: f32 = 0.25;

/// Smooths the surface of a body to which some repairs were applied. `follows` tells how far each point follows the raw
/// model, from 0 to 1.
pub(crate) fn polish(surface: &mut Mesh, follows: &[f32], repairs: &[Repair]) {
    let smoothed: Vec<(Area, f32)> = repairs
        .iter()
        .filter_map(|repair| match *repair {
            Repair::Smooth { at, radius, strength } => Some((Area::new(at, radius), strength)),
            _ => None,
        })
        .collect();
    let strength = |(&place, follows): (&Vec3, &f32)| {
        let asked: f32 = smoothed.iter().map(|(area, strength)| strength * area.strength(place)).sum();
        asked.clamp(ON_CELLS * (1.0 - follows), 1.0)
    };
    let follows = spread_lows(follows, &surface.triangles);
    let strengths: Vec<f32> = surface.positions.par_iter().zip(&follows).map(strength).collect();
    let once = average(&surface.positions, &surface.triangles, &strengths, ROUNDS);
    let twice = average(&once, &surface.triangles, &strengths, ROUNDS);
    // Averaging makes everything round thinner. What the second time takes away once more is given back.
    let points = surface.positions.par_iter_mut().zip(once).zip(twice);
    points.for_each(|((point, once), twice)| *point = 2.0 * once - twice);
}

/// Gives low values to the points around them, too: single points that don't follow the raw model stand out.
fn spread_lows(values: &[f32], triangles: &[[u32; 3]]) -> Vec<f32> {
    let mut values = values.to_vec();
    for _ in 0..3 {
        let before = values.clone();
        for triangle in triangles {
            let lowest = triangle.iter().map(|&point| before[point as usize]).fold(1.0, f32::min);
            triangle.iter().for_each(|&point| values[point as usize] = values[point as usize].min(lowest));
        }
    }
    values
}

/// Moves every point towards the middle of its neighbours, again and again: half way at strength 1.
pub(crate) fn average(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    strengths: &[f32],
    rounds: usize,
) -> Vec<Vec3> {
    let moves = |point: u32| strengths[point as usize] > 0.0;
    let moving: Vec<usize> = (0..positions.len()).filter(|&point| strengths[point] > 0.0).collect();
    let triangles: Vec<[u32; 3]> =
        triangles.iter().filter(|triangle| triangle.iter().any(|&point| moves(point))).copied().collect();
    let mut positions = positions.to_vec();
    let mut sums = vec![(Vec3::ZERO, 0.0f32); positions.len()];
    for _ in 0..rounds {
        moving.iter().for_each(|&point| sums[point] = (Vec3::ZERO, 0.0));
        // On a closed surface, each neighbour of a point follows it in exactly one triangle.
        for &[a, b, c] in &triangles {
            for (point, next) in [(a, b), (b, c), (c, a)] {
                let (sum, count) = &mut sums[point as usize];
                *sum += positions[next as usize];
                *count += 1.0;
            }
        }
        for &point in &moving {
            let (sum, count) = sums[point];
            positions[point] = positions[point].lerp(sum / count, 0.5 * strengths[point]);
        }
    }
    positions
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{
        Grid,
        glam::UVec3,
        voxel::{blur, to_mesh},
    };

    use super::*;
    use crate::Spot;

    const MIDDLE: Vec3 = Vec3::new(0.0, 0.0, 0.5);

    /// A ball with a rough surface, as it comes out of cells.
    fn rough_ball() -> Mesh {
        let mut cells = Grid::filled(UVec3::splat(100), Vec3::new(-0.5, -0.5, 0.0), 0.01, 0.0);
        let reach = |p: Vec3| 0.4 + 0.012 * ((p.x * 90.0).sin() * (p.y * 90.0).sin() * (p.z * 90.0).cos());
        let places = (0..cells.cells.len()).map(|i| cells.center_at(i));
        cells.cells = places.map(|p| f32::from(u8::from(p.distance(MIDDLE) < reach(p)))).collect();
        to_mesh(&blur(&cells, 0.6))
    }

    /// Mean distance of some points from the middle, and how much it varies.
    fn distances(points: impl Iterator<Item = Vec3>) -> (f32, f32) {
        let distances: Vec<f32> = points.map(|p| p.distance(MIDDLE)).collect();
        let mean = distances.iter().sum::<f32>() / distances.len() as f32;
        let variance = distances.iter().map(|d| (d - mean).powi(2)).sum::<f32>() / distances.len() as f32;
        (mean, variance.sqrt())
    }

    /// How far the points moved that were at some places before.
    fn farthest(before: &Mesh, after: &Mesh, is_wanted: impl Fn(Vec3) -> bool) -> f32 {
        let points = before.positions.iter().zip(&after.positions).filter(|(old, _)| is_wanted(**old));
        points.map(|(old, new)| old.distance(*new)).fold(0.0, f32::max)
    }

    #[test]
    fn smooths_the_area_and_keeps_its_shape() {
        let before = rough_ball();
        let at = Spot { x: 0.4, y: 0.0, z: 0.5 };
        let follows = vec![1.0; before.positions.len()];
        let polished = |strengths: &[f32]| {
            let mut mesh = before.clone();
            let repairs = strengths.iter().map(|&strength| Repair::Smooth { at, radius: 0.3, strength });
            polish(&mut mesh, &follows, &repairs.collect::<Vec<_>>());
            mesh
        };
        let after = polished(&[1.0]);
        // Whoever asks twice wants it smoother.
        assert!(polished(&[0.5, 0.5]) == after && polished(&[0.5]) != after);
        let away = |p: Vec3| p.distance(at.to_mm(1.0));
        let inside = |mesh: &Mesh| {
            let points = before.positions.iter().zip(&mesh.positions).filter(|(old, _)| away(**old) < 0.15);
            distances(points.map(|(_, &new)| new))
        };
        let ((mean, rough), (new_mean, smooth)) = (inside(&before), inside(&after));
        assert!(smooth < 0.3 * rough, "{rough} became {smooth}");
        assert!((new_mean - mean).abs() < 0.002, "the ball shrank from {mean} to {new_mean}");
        assert_eq!(farthest(&before, &after, |p| away(p) >= 0.3), 0.0);
    }

    #[test]
    fn smooths_what_only_follows_the_cells() {
        let before = rough_ball();
        let mut after = before.clone();
        let is_free = |p: Vec3| p.z > 0.8;
        let follows: Vec<f32> = before.positions.iter().map(|&p| f32::from(u8::from(!is_free(p)))).collect();
        polish(&mut after, &follows, &[]);
        assert!(farthest(&before, &after, is_free) > 0.002);
        // A few triangles around them, too.
        assert_eq!(farthest(&before, &after, |p| p.z < 0.76), 0.0);
    }
}
