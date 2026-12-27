//! Made-up models with the defects of raw models, for tests. In mm, floor at z = 0, head towards +X.

use std::f32::consts::{PI, TAU};

use miniaturist_geometry::{
    Mesh,
    glam::{BVec3, Vec2, Vec3, vec3},
    solid::{hull, union},
    voxel::{blur, solid_cells, to_mesh},
};

/// Where the legs of [`animal`] stand.
pub(crate) const LEGS: [Vec2; 4] =
    [Vec2::new(-22.0, -8.0), Vec2::new(-22.0, 8.0), Vec2::new(20.0, -8.0), Vec2::new(20.0, 8.0)];

/// Closed block between two opposite corners.
pub(crate) fn block(from: Vec3, to: Vec3) -> Mesh {
    let corner = |i: u32| Vec3::select(BVec3::new(i & 1 > 0, i & 2 > 0, i & 4 > 0), to, from);
    hull(&(0..8).map(corner).collect::<Vec<_>>()).unwrap()
}

/// Closed ellipsoid.
pub(crate) fn ellipsoid(middle: Vec3, radii: Vec3) -> Mesh {
    const POINTS: u32 = 1500;
    let point = |i: u32| {
        let z = 1.0 - (2 * i + 1) as f32 / POINTS as f32;
        // The golden angle spreads the points evenly.
        let around = Vec2::from_angle(i as f32 * PI * (3.0 - 5_f32.sqrt())) * (1.0 - z * z).sqrt();
        middle + around.extend(z) * radii
    };
    hull(&(0..POINTS).map(point).collect::<Vec<_>>()).unwrap()
}

pub(crate) fn ball(middle: Vec3, radius: f32) -> Mesh {
    ellipsoid(middle, Vec3::splat(radius))
}

/// Closed upright cylinder between two heights.
pub(crate) fn rod(at: Vec2, [low, high]: [f32; 2], radius: f32) -> Mesh {
    let circle = (0..48).map(|i| at + Vec2::from_angle(i as f32 / 48.0 * TAU) * radius);
    hull(&circle.flat_map(|p| [p.extend(low), p.extend(high)]).collect::<Vec<_>>()).unwrap()
}

/// Solid four-legged animal, 97 mm high. One hind leg gets thinner at the ankle, and a bump hangs from the belly at a
/// height where the hind legs have already merged into the haunch.
pub(crate) fn animal(ankle: f32) -> Mesh {
    let mut parts = vec![
        ellipsoid(vec3(0.0, 0.0, 55.0), vec3(33.0, 15.0, 15.0)),
        ball(vec3(30.0, 0.0, 85.0), 12.0),
        rod(Vec2::new(26.0, 0.0), [55.0, 85.0], 7.0),
        ellipsoid(vec3(0.0, 0.0, 34.0), vec3(3.0, 3.0, 9.0)),
        ball(vec3(-22.0, 0.0, 36.0), 13.0),
        rod(LEGS[0], [0.0, 20.0], ankle),
        rod(LEGS[0], [12.0, 55.0], 4.0),
    ];
    parts.extend(LEGS[1..].iter().map(|&at| rod(at, [0.0, 55.0], 4.0)));
    union(&parts.iter().collect::<Vec<_>>()).unwrap()
}

/// Solid four-legged animal, 74 mm high, whose legs stand at some places and end at some heights.
pub(crate) fn on_legs(legs: &[(Vec2, f32)]) -> Mesh {
    let mut parts =
        vec![block(vec3(-30.0, -9.0, 35.0), vec3(30.0, 9.0, 60.0)), ball(vec3(30.0, 0.0, 64.0), 10.0)];
    parts.extend(legs.iter().map(|&(at, end)| rod(at, [end, 40.0], 4.0)));
    union(&parts.iter().collect::<Vec<_>>()).unwrap()
}

/// Solid sitting animal, 68 mm high.
pub(crate) fn sitting() -> Mesh {
    let body = ellipsoid(vec3(0.0, 0.0, 22.0), vec3(24.0, 20.0, 24.0));
    let neck = rod(Vec2::new(10.0, 0.0), [25.0, 52.0], 9.0);
    union(&[&body, &neck, &ball(vec3(14.0, 0.0, 55.0), 13.0)]).unwrap()
}

/// The surface of a solid body in small triangles of equal size, as raw models have them.
pub(crate) fn raw(solid: &Mesh) -> Mesh {
    let cells = solid_cells(solid, solid.bounds().unwrap().size().max_element() / 250.0, 3).unwrap();
    let values = cells.with_cells(cells.cells.iter().map(|&cell| f32::from(u8::from(cell))).collect());
    to_mesh(&blur(&values, 0.8))
}

/// Leaves out the triangles that begin in some places.
pub(crate) fn without(mesh: &Mesh, place: impl Fn(Vec3) -> bool) -> Mesh {
    let kept = mesh.triangles.iter().filter(|t| !place(mesh.positions[t[0] as usize]));
    mesh.with_triangles(kept.copied().collect())
}

/// Holes of up to 2.4 mm all over the surface and splinters around it.
pub(crate) fn damaged(mesh: &Mesh) -> Mesh {
    let middles: Vec<Vec3> = mesh.positions.iter().step_by(mesh.positions.len() / 40).copied().collect();
    let mut damaged =
        without(mesh, |p| middles.iter().zip(1..).any(|(m, i)| m.distance(p) < (i % 4) as f32 * 0.4));
    for i in 0..50 {
        let at = 70.0 * vec3((i as f32).sin(), (2.0 * i as f32).sin(), (3.0 * i as f32).cos().abs());
        damaged.append(&Mesh::new(vec![at, at + Vec3::X, at + Vec3::Y], vec![[0, 1, 2]]));
    }
    damaged
}
