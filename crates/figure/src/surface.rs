//! Turns a solid body back into a surface with the detail of the raw model.

use std::num::NonZero;

use kiddo::{ImmutableKdTree, SquaredEuclidean};
use miniaturist_geometry::{
    Mesh,
    glam::Vec3,
    voxel::{blur, to_mesh},
};
use rayon::prelude::*;

use crate::{body::Body, cells::map, polish::average};

/// How far away the raw model may be for the surface to follow it, in cells. Closing gaps moves the surface by up to 2. Over
/// the last cell, the pull fades out.
pub(crate) const REACH: f32 = 3.2;

/// The closed surface of a body with the detail of the placed model it came from, in the same units, and how far each
/// point follows that model, from 0 to 1. `added` tells how much material repairs added at a place.
pub(crate) fn surface(body: &Body, placed: &Mesh, added: impl Fn(Vec3) -> f32 + Sync) -> (Mesh, Vec<f32>) {
    let mut mesh = to_mesh(&blur(&map(&body.cells, |cell| f32::from(u8::from(cell))), 0.6));
    let strengths = pull_onto(&mut mesh, placed, body, added);
    // The pull folds some triangles over. A little smoothing unfolds them.
    mesh.positions = average(&mesh.positions, &mesh.triangles, &vec![1.0; mesh.positions.len()], 2);
    (mesh, strengths)
}

/// Moves every point onto the nearest place of the raw model, if there is one close by, and tells how strongly it did.
/// Not where a repair changed the body, and fully from 2 cells away from there. Where a repair added material, the
/// surface comes to lie that much higher than the raw model. Nothing comes to lie lower than the raw model's floor.
fn pull_onto(mesh: &mut Mesh, placed: &Mesh, body: &Body, added: impl Fn(Vec3) -> f32 + Sync) -> Vec<f32> {
    let cell = body.cells.pitch;
    let floor = placed.bounds().map_or(0.0, |bounds| bounds.min.z);
    let distance_to_changes = body.distance_to_changes();
    let nearest = nearest_place(placed, 2.0 * cell, REACH * cell);
    let added: Vec<f32> = mesh.positions.par_iter().map(|&point| added(point)).collect();
    // The steps between the cells tilt the normals, but not the average over about 3 cells, which 8 rounds make.
    let is_higher: Vec<f32> = added.iter().map(|&added| if added > 0.0 { 1.0 } else { 0.0 }).collect();
    let normals = average(&mesh.normals(), &mesh.triangles, &is_higher, 8);
    let pull = |((point, normal), added): ((&mut Vec3, Vec3), f32)| {
        let up = normal.normalize_or_zero();
        let below = *point - up * added;
        let Some(nearest) = nearest(below) else { return 0.0 };
        let mut way = nearest - below;
        let mut strength = (distance_to_changes(*point) / 2.0).min(1.0);
        strength *= (REACH - way.length() / cell).min(1.0);
        if added > 0.0 {
            // If material is missing, something was in its way, such as another leg.
            let missing = way.dot(up);
            way = up * missing;
            strength *= (1.0 - 2.0 * missing / cell).clamp(0.0, 1.0);
        }
        *point += way * strength;
        point.z = point.z.max(floor);
        strength
    };
    mesh.positions.par_iter_mut().zip(normals).zip(added).map(pull).collect()
}

/// Tells which place on a surface is the nearest one, if there is one within `reach`. The surface is taken for points
/// that are at most `spacing` apart.
fn nearest_place(surface: &Mesh, spacing: f32, reach: f32) -> impl Fn(Vec3) -> Option<Vec3> + Sync {
    let mut cloud: Vec<[f32; 3]> = surface.positions.iter().map(|point| point.to_array()).collect();
    surface
        .triangles
        .iter()
        .for_each(|&triangle| add_middles(surface.corners(triangle), spacing, &mut cloud));
    let tree: ImmutableKdTree<f32, 3> = ImmutableKdTree::new_from_slice(&cloud).expect("finite coordinates");
    move |place| {
        let near = tree
            .query(&place.to_array())
            .nearest_n::<SquaredEuclidean<f32>>(NonZero::new(3).unwrap())
            .within(reach * reach)
            .execute();
        // A mixture of three, so that no two places have the same nearest one.
        let (mut sum, mut weights) = (Vec3::ZERO, 0.0);
        for hit in near {
            let weight = 1.0 / (hit.distance.sqrt() + 0.001 * reach);
            sum += Vec3::from_array(cloud[hit.item as usize]) * weight;
            weights += weight;
        }
        (weights > 0.0).then(|| sum / weights)
    }
}

/// Adds the middle of a triangle to the points, or those of its pieces if it has a side longer than `longest`.
fn add_middles([a, b, c]: [Vec3; 3], longest: f32, points: &mut Vec<[f32; 3]>) {
    let [ab, bc, ca] = [a.distance(b), b.distance(c), c.distance(a)];
    if ab.max(bc).max(ca) <= longest {
        points.push(((a + b + c) / 3.0).to_array());
        return;
    }
    let [a, b, c] = if ab >= bc.max(ca) {
        [a, b, c]
    } else if bc >= ca {
        [b, c, a]
    } else {
        [c, a, b]
    };
    let half = a.midpoint(b);
    add_middles([a, half, c], longest, points);
    add_middles([half, b, c], longest, points);
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{
        glam::{Affine3A, Vec2, Vec3Swizzles, vec2, vec3},
        solid::union,
    };
    use rayon::ThreadPoolBuilder;

    use super::*;
    use crate::{
        Placement, Repair, Spot,
        body::close,
        place::place,
        repair,
        shapes::{LEGS, animal, block, damaged, ellipsoid, raw, rod, without},
        strengthen::Strengths,
    };

    fn closed_surface(model: &Mesh) -> Mesh {
        let (surface, _) = surface(&close(model).unwrap(), model, |_| 0.0);
        assert!(surface.surface().is_closed());
        surface
    }

    #[test]
    fn a_damaged_shell_becomes_the_body_it_was_made_from() {
        let solid = animal(4.0);
        let without_sole = without(&raw(&solid), |p| p.z < 0.3 && p.xy().distance(LEGS[1]) < 5.0);
        let placed = place(&damaged(&without_sole), &Placement::default()).unwrap();
        let mut figure = closed_surface(&placed.mesh);
        figure.transform(Affine3A::from_scale(Vec3::splat(solid.bounds().unwrap().size().z)));
        assert_eq!(figure.body_labels().1, 1);
        let volume = figure.volume() / solid.volume();
        assert!((volume - 1.0).abs() < 0.01, "{volume}");
        let normals = figure.normals();
        let is_folded = |triangle: &&[u32; 3]| {
            let [a, b, c] = figure.corners(**triangle);
            triangle.iter().any(|&point| (b - a).cross(c - a).dot(normals[point as usize]) < 0.0)
        };
        let folded = figure.triangles.iter().filter(is_folded).count();
        assert!(folded * 2_000 < figure.triangles.len(), "{folded} folded triangles");
    }

    #[test]
    fn follows_small_and_large_triangles() {
        let long = ellipsoid(Vec3::ZERO, vec3(50.0, 8.0, 8.0));
        for model in [block(Vec3::ZERO, vec3(100.0, 10.0, 14.0)), raw(&long), long] {
            let volume = closed_surface(&model).volume() / model.volume();
            assert!((volume - 1.0).abs() < 0.001, "{volume}");
        }
    }

    #[test]
    fn keeps_thin_parts() {
        // A tail and an ear, 4 and 2 cells thick.
        let tail = rod(Vec2::ZERO, [0.0, 100.0], 0.42);
        let ear = block(vec3(-0.21, -8.0, 0.0), vec3(0.21, 0.0, 70.0));
        let thin = union(&[&tail, &ear]).unwrap();
        let surface = closed_surface(&thin);
        let volume = surface.volume() / thin.volume();
        assert!((0.9..1.0).contains(&volume), "{volume}");
        let lost = thin.bounds().unwrap().size() - surface.bounds().unwrap().size();
        assert!(lost.max_element() < 0.3, "{lost}");
    }

    #[test]
    fn stays_away_from_the_raw_model_where_a_repair_worked() {
        let model = block(Vec3::ZERO, vec3(100.0, 10.0, 10.0));
        let mut body = close(&model).unwrap();
        let before = body.cells.clone();
        // A bump 0.4 mm or 2 cells high.
        let is_added = |cell| before.center_at(cell).distance(vec3(50.0, 5.0, 9.0)) < 1.4;
        body.cells.cells.iter_mut().enumerate().for_each(|(i, cell)| *cell |= is_added(i));
        let height = |body: &Body| surface(body, &model, |_| 0.0).0.bounds().unwrap().max.z;
        assert!(height(&body) < 10.1);
        body.changed =
            body.cells.cells.iter().zip(&before.cells).map(|(after, before)| after != before).collect();
        assert!((10.3..10.5).contains(&height(&body)), "{}", height(&body));
    }

    /// The surface of a model after one place of it was thickened.
    fn thickened(model: &Mesh, at: Spot, radius: f32, by_mm: f32) -> Mesh {
        let repairs = [Repair::Thicken { at, radius, by_mm, below_mm: None }];
        let (mut body, everywhere) = (close(model).unwrap(), Strengths::default());
        assert!(repair::apply(&mut body, &repairs, 1.0, &everywhere));
        let (surface, _) = surface(&body, model, repair::added(&repairs, 0.0, &everywhere));
        assert!(surface.surface().is_closed());
        surface
    }

    #[test]
    fn thickened_places_follow_the_raw_model_at_a_distance() {
        // The end of a rounded beam in cells of 0.2 mm.
        let beam = raw(&ellipsoid(Vec3::Z * 8.0, vec3(48.0, 6.0, 6.0)));
        let before = closed_surface(&beam);
        let after = thickened(&beam, Spot { x: 48.0, y: 0.0, z: 8.0 }, 40.0, 0.5);
        // The smallest and the largest distance from its middle line.
        let radii = |mesh: &Mesh, x: f32| {
            let ring = mesh.positions.iter().filter(|p| (p.x - x).abs() < 0.3);
            ring.map(|p| p.yz().distance(vec2(0.0, 8.0))).fold(Vec2::new(f32::MAX, 0.0), |found, radius| {
                vec2(found.x.min(radius), found.y.max(radius))
            })
        };
        for x in [30.0, 35.0, 40.0] {
            let added = radii(&after, x) - radii(&before, x);
            assert!((added - 0.5).abs().max_element() < 0.04, "{added} at {x}");
        }
    }

    #[test]
    fn thickened_legs_stay_apart() {
        // Two legs with a gap of 1.2 mm, or 6 cells, which are thickened by 1 mm each.
        let legs = [-2.6, 2.6].map(|x| rod(vec2(x, 0.0), [0.0, 90.0], 2.0));
        let top = block(vec3(-8.0, -5.0, 85.0), vec3(8.0, 5.0, 96.0));
        let figure = raw(&union(&[&legs[0], &legs[1], &top]).unwrap());
        let surface = thickened(&figure, Spot { x: 0.0, y: 0.0, z: 40.0 }, 30.0, 1.0);
        assert_eq!(without(&surface, |p| p.z > 60.0).body_labels().1, 2);
        let in_gap = |p: &&Vec3| p.xy().abs().max_element() < 1.0 && (30.0..50.0).contains(&p.z);
        let farthest = surface.positions.iter().filter(in_gap).map(|p| p.x.abs()).fold(0.0, f32::max);
        assert!(farthest > 0.0 && farthest < 0.2, "a wall of the gap is {farthest} away from its middle");
    }

    #[test]
    fn the_number_of_threads_makes_no_difference() {
        let model = damaged(&raw(&ellipsoid(Vec3::ZERO, vec3(50.0, 8.0, 9.0))));
        let with_threads = |threads| {
            let pool = ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            pool.install(|| {
                let placed = place(&model, &Placement::default()).unwrap();
                (surface(&close(&placed.mesh).unwrap(), &placed.mesh, |_| 0.0), placed.notes)
            })
        };
        assert!(with_threads(1) == with_threads(5));
    }
}
