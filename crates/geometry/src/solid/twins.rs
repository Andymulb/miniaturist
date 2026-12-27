use std::collections::{HashMap, hash_map::Entry};

use glam::Vec3;

use crate::Mesh;

/// Moves points apart that would fall on the same place when written to a file with `step` mm between coordinates.
/// STL files join points by their place, so a body with two parts that touch in an edge would otherwise not be closed
/// any more.
///
/// A step finer than f32 can tell, such as 0, stands for files with f32 numbers.
pub(super) fn separate_twins(body: &mut Mesh, step: f64) {
    let step = step.max(resolution(&body.positions).into());
    // Rounded like numbers that are written with a few decimals.
    let place = |p: Vec3| p.to_array().map(|x| (f64::from(x) / step).round_ties_even() as i64);

    // The places in use, and how many steps the last twin had to go from there.
    let mut taken = HashMap::with_capacity(body.positions.len());
    let twins: Vec<usize> =
        (0..body.positions.len()).filter(|&i| taken.insert(place(body.positions[i]), 0).is_some()).collect();
    if twins.is_empty() {
        return;
    }
    let ways = ways_to_neighbors(body);
    for i in twins {
        let start = body.positions[i];
        let mut distance = taken[&place(start)];
        loop {
            distance += 1;
            let moved = start + ways[i] * (step * f64::from(distance)) as f32;
            if !moved.is_finite() {
                break;
            }
            if let Entry::Vacant(free) = taken.entry(place(moved)) {
                free.insert(0);
                body.positions[i] = moved;
                break;
            }
        }
        taken.insert(place(start), distance);
    }
}

/// Direction from each point to the middle of its neighbours. A point that goes this way leaves whatever touches it
/// from outside, and even in a very thin wall it doesn't get to the other side.
fn ways_to_neighbors(body: &Mesh) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; body.positions.len()];
    for &[a, b, c] in &body.triangles {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            sums[from as usize] += body.positions[to as usize] - body.positions[from as usize];
        }
    }
    sums.into_iter().map(|sum| sum.normalize_or(Vec3::Z)).collect()
}

/// Distance in mm that f32 can tell apart everywhere among some points. Never 0.
pub(super) fn resolution(points: &[Vec3]) -> f32 {
    let reach = points.iter().filter(|p| p.is_finite()).fold(0.0, |r, p| p.abs().max_element().max(r));
    (reach * f32::EPSILON).max(f32::MIN_POSITIVE)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use glam::{Affine3A, vec3};

    use super::*;
    use crate::solid::tests::{after_file, cuboid};

    fn pair(second: Vec3) -> Mesh {
        let mut both = cuboid(Vec3::ZERO, Vec3::ONE);
        both.append(&cuboid(second, second + Vec3::ONE));
        both
    }

    #[test]
    fn boxes_with_a_common_edge_stay_closed_in_a_file() {
        let mut both = pair(vec3(1.0, 1.0, 0.0));
        assert_eq!(after_file(&both).surface().crowded_edges, 1);
        let before = both.clone();
        separate_twins(&mut both, 0.001);
        assert!(after_file(&both).surface().is_closed());
        let moves: Vec<f32> =
            before.positions.iter().zip(&both.positions).map(|(a, b)| a.distance(*b)).collect();
        assert_eq!(moves.iter().filter(|&&way| way > 0.0).count(), 2);
        assert!(moves.iter().all(|&way| way < 0.0011));
    }

    #[test]
    fn neighbors_stay_apart_in_a_file_with_three_decimals() {
        let pairs = (0..5000).flat_map(|i| {
            let i = i as f32;
            let anywhere = vec3(i, 0.0, i * 0.0617);
            // Half of these lie exactly between two numbers that the file can hold.
            let halfway = vec3(i, 1.0, i / 16.0);
            [anywhere, anywhere + Vec3::Z * 1e-4, halfway, halfway - Vec3::Z * 1e-4]
        });
        let mut points = Mesh::new(pairs.collect(), Vec::new());
        separate_twins(&mut points, 0.001);
        let written: HashSet<String> = points.positions.iter().map(|p| format!("{p:.3}")).collect();
        assert_eq!(written.len(), points.positions.len());
    }

    #[test]
    fn without_a_step_points_get_as_far_apart_as_f32_can_tell() {
        for place in [0.0, 20_000.0] {
            let mut both = pair(vec3(1.0, 1.0, 0.0));
            both.transform(Affine3A::from_translation(Vec3::splat(place)));
            separate_twins(&mut both, 0.0);
            assert!(after_file(&both).surface().is_closed());
        }
        let mut dot = pair(Vec3::ZERO);
        dot.positions.fill(Vec3::ZERO);
        separate_twins(&mut dot, 0.0);
        assert!(after_file(&dot).surface().is_closed());

        // There's nowhere to go, but it ends.
        dot.positions.fill(Vec3::MAX);
        separate_twins(&mut dot, 0.0);
    }

    #[test]
    fn many_points_at_one_place_all_get_their_own() {
        let mut body = pair(Vec3::ZERO);
        for _ in 0..5 {
            body.append(&body.clone());
        }
        separate_twins(&mut body, 0.01);
        let places: HashSet<_> = body
            .positions
            .iter()
            .map(|p| p.to_array().map(|x| (f64::from(x) / 0.01).round() as i64))
            .collect();
        assert_eq!(places.len(), 512);
    }

    #[test]
    fn a_wall_thinner_than_the_step_is_not_turned_inside_out() {
        let mut wall = cuboid(Vec3::ZERO, vec3(10.0, 10.0, 1e-5));
        separate_twins(&mut wall, 0.001);
        assert!(after_file(&wall).surface().is_closed());
        assert!((wall.volume() - 0.001).abs() < 1e-6, "{}", wall.volume());
    }

    #[test]
    fn leaves_everything_else_alone() {
        let mut both = pair(Vec3::splat(3.0));
        both.colors = vec![[1, 2, 3]; 16];
        let before = both.clone();
        separate_twins(&mut both, 0.001);
        assert_eq!(both, before);

        both.positions = vec![Vec3::NAN; 16];
        separate_twins(&mut both, 0.001);
        assert!(both.positions.iter().all(|p| p.is_nan()));
    }
}
