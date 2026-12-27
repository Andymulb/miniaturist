use std::array;

use glam::{Mat3, Vec3};
use rayon::prelude::*;

use crate::Mesh;

/// Triangles that meet at a sharper angle than this keep their edge, in degrees.
const EDGE: f32 = 40.0;

/// The surface of a mesh, rounded between the corners of its triangles, so that a view shows the form and not the
/// triangles. Real edges stay, such as those of raised letters on a flat base. One normal per point, as in
/// [`Mesh::normals`], would smear light and shadow over both sides of an edge.
pub(super) struct Smooth<'a> {
    mesh: &'a Mesh,
    /// Normal of each triangle, as long as twice its area.
    faces: Vec<Vec3>,
    /// The triangles around point `i` are `neighbors[start[i]..start[i + 1]]`.
    start: Vec<u32>,
    neighbors: Vec<u32>,
}

impl<'a> Smooth<'a> {
    pub fn new(mesh: &'a Mesh) -> Self {
        let mut start = vec![0; mesh.positions.len() + 1];
        for &point in mesh.triangles.as_flattened() {
            start[point as usize + 1] += 1;
        }
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let mut next = start.clone();
        let mut neighbors = vec![0; 3 * mesh.triangles.len()];
        for (number, triangle) in (0..).zip(&mesh.triangles) {
            for &point in triangle {
                let place = &mut next[point as usize];
                neighbors[*place as usize] = number;
                *place += 1;
            }
        }
        let faces = mesh
            .triangles
            .par_iter()
            .map(|&triangle| {
                let [a, b, c] = mesh.corners(triangle);
                (b - a).cross(c - a)
            })
            .collect();
        Self { mesh, faces, start, neighbors }
    }

    /// Normal of a triangle. Not a unit vector.
    pub fn face(&self, triangle: u32) -> Vec3 {
        self.faces[triangle as usize]
    }

    /// Place and normal of the surface in a triangle, on the same side as the triangle's own normal. `share` says how
    /// much each corner counts there.
    pub fn at(&self, triangle: u32, share: Vec3) -> (Vec3, Vec3) {
        let mix = |[a, b, c]: [Vec3; 3]| Mat3::from_cols(a, b, c) * share;
        let corners = self.mesh.corners(self.mesh.triangles[triangle as usize]);
        let normals = self.normals(triangle);
        let flat = mix(corners);
        // Phong tessellation: towards the planes that touch the surface at the corners. Half the way gives the slope
        // that belongs to the mixed normal.
        let to_planes = array::from_fn(|i| normals[i] * normals[i].dot(corners[i] - flat));
        (flat + mix(to_planes) / 2.0, mix(normals))
    }

    /// Normals at the three corners of a triangle, on the same side as its own.
    fn normals(&self, triangle: u32) -> [Vec3; 3] {
        let own = self.face(triangle).normalize_or_zero();
        self.mesh.triangles[triangle as usize].map(|point| {
            let around = self.start[point as usize] as usize..self.start[point as usize + 1] as usize;
            let sum: Vec3 = self.neighbors[around]
                .iter()
                .map(|&t| self.face(t))
                .filter(|n| n.dot(own) >= EDGE.to_radians().cos() * n.length())
                // Large triangles count far more: the top of a base stays flat beside its rounded rim and the paws.
                .map(|n| n * n.length())
                .sum();
            sum.normalize_or(own)
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::vec3;

    use super::*;

    /// Places in a triangle, as shares of its corners.
    const SHARES: [Vec3; 4] =
        [Vec3::splat(1.0 / 3.0), vec3(0.5, 0.5, 0.0), vec3(0.2, 0.0, 0.8), vec3(0.1, 0.7, 0.2)];

    /// Strip of two squares that share an edge, the second one tilted by an angle in degrees.
    fn folded(angle: f32) -> Mesh {
        let (sin, cos) = angle.to_radians().sin_cos();
        let row = |y: f32| [vec3(-1.0, y, 0.0), vec3(0.0, y, 0.0), vec3(cos, y, sin)];
        Mesh::new([row(0.0), row(1.0)].concat(), vec![[0, 1, 4], [0, 4, 3], [1, 2, 5], [1, 5, 4]])
    }

    #[test]
    fn a_ball_is_round() {
        // Part of a ball with corners every 10 degrees.
        let corner = |i: u32| {
            let [turn, rise] = [i % 6, i / 6].map(|i| (i as f32 * 10.0 - 25.0).to_radians());
            vec3(turn.cos() * rise.cos(), turn.sin() * rise.cos(), rise.sin())
        };
        // The square in the middle, then those around it.
        let squares = [14].into_iter().chain((0..30).filter(|i| i % 6 < 5 && *i != 14));
        let triangles = squares.flat_map(|i| [[i, i + 1, i + 7], [i, i + 7, i + 6]]).collect();
        let ball = Mesh::new((0..36).map(corner).collect(), triangles);
        let smooth = Smooth::new(&ball);
        for (triangle, share) in [0, 1].into_iter().flat_map(|t| SHARES.map(|share| (t, share))) {
            let (place, normal) = smooth.at(triangle, share);
            assert!((place.length() - 1.0).abs() < 5e-4, "{place}");
            assert!(normal.angle_between(place).to_degrees() < 0.3, "{normal}");
        }
    }

    #[test]
    fn edges_stay() {
        let mesh = folded(50.0);
        let smooth = Smooth::new(&mesh);
        for share in SHARES {
            let (place, normal) = smooth.at(0, share);
            assert_eq!((place.z, normal), (0.0, Vec3::Z));
        }
    }

    #[test]
    fn a_large_plane_stays_flat_beside_small_slopes() {
        let plane = [Vec3::ZERO, vec3(1.0, 0.0, 0.0), vec3(0.5, 0.5, 0.0)];
        let steep = [vec3(-0.01, 0.0, 0.006), vec3(-0.01, 0.01, 0.006)];
        // The rounding of a rim is narrow, but as long as the plane.
        let rim = [vec3(0.0, -0.01, -0.001), vec3(1.0, -0.01, -0.001)];
        let points = [&plane[..], &steep, &rim].concat();
        let mesh = Mesh::new(points, vec![[0, 1, 2], [0, 4, 3], [0, 5, 6], [0, 6, 1]]);
        let smooth = Smooth::new(&mesh);
        for share in SHARES {
            assert!(smooth.at(0, share).1.angle_between(Vec3::Z).to_degrees() < 0.05);
        }
        // The slope still runs out into the plane.
        assert!(smooth.face(1).normalize().z < 0.87 && smooth.at(1, Vec3::X).1.z > 0.999);
    }

    #[test]
    fn neighbors_that_face_the_other_way_do_not_count() {
        // A triangle that was turned over, as in raw models, and an underside close above a plane.
        let mut turned = folded(0.0);
        turned.triangles[2].swap(0, 1);
        for mesh in [turned, folded(170.0)] {
            let smooth = Smooth::new(&mesh);
            for share in SHARES {
                assert_eq!(smooth.at(0, share).1, Vec3::Z);
            }
        }
    }
}
