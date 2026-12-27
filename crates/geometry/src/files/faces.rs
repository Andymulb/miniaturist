//! Faces with any number of corners, and how they become triangles.

use std::mem;

use glam::{DVec3, Vec3};
use manifold_rust::{linalg::Vec2, polygon::triangulate};
use rayon::prelude::*;

use super::{Fault, MOST_TRIANGLES, check_corners, check_points};

/// Most corners of a face. `triangulate` calls itself for corners that lie on each other, so the stack limits them.
const MOST_CORNERS: usize = 10_000;

/// The faces of a file. The larger ones wait here until all points are known, because their shape decides how to cut
/// them into triangles.
#[derive(Default)]
pub struct Faces {
    triangles: Vec<[u32; 3]>,
    /// The corners of all larger faces, one face after the other.
    corners: Vec<u32>,
    /// How many corners each of the larger faces has.
    sizes: Vec<usize>,
}

impl Faces {
    /// Adds a face. With fewer than three corners it has no surface and is left out.
    pub fn push(&mut self, corners: &[u32]) {
        match *corners {
            [] | [_] | [_, _] => {}
            [a, b, c] => self.triangles.push([a, b, c]),
            _ => {
                self.corners.extend_from_slice(corners);
                self.sizes.push(corners.len());
            }
        }
    }

    /// Makes room for faces to come.
    pub fn reserve(&mut self, count: usize) {
        self.triangles.reserve(count);
    }

    /// All faces as triangles.
    pub fn into_triangles(mut self, points: &[Vec3]) -> Result<Vec<[u32; 3]>, Fault> {
        let count = self.triangles.len() + self.corners.len() - 2 * self.sizes.len();
        if count > MOST_TRIANGLES {
            return Err(Fault::TooLarge(count));
        }
        if let Some(size) = self.sizes.iter().find(|&&size| size > MOST_CORNERS) {
            return Err(format!("a face has {size} corners; the app reads up to {MOST_CORNERS}").into());
        }
        check_points(points)?;
        check_corners(&self.corners, points.len())?;
        let mut rest = &self.corners[..];
        let faces: Vec<_> =
            self.sizes.iter().map(|&size| rest.split_off(..size).unwrap_or_default()).collect();
        self.triangles.par_extend(faces.par_iter().flat_map_iter(|face| cut(face, points)));
        Ok(self.triangles)
    }
}

/// Cuts a face into triangles. It may have notches and need not be quite flat.
fn cut(face: &[u32], points: &[Vec3]) -> impl Iterator<Item = [u32; 3]> {
    let place = |i: u32| points[i as usize].as_dvec3();
    let corners: Vec<DVec3> = face.iter().map(|&i| place(i) - place(face[0])).collect();
    let normal: DVec3 = corners.windows(2).map(|p| p[0].cross(p[1])).sum();
    // Seen from outside, along the axis that shows most of the face, the corners run counter-clockwise.
    let axis = normal.abs().max_position();
    let (mut right, mut up) = ((axis + 1) % 3, (axis + 2) % 3);
    if normal[axis] < 0.0 {
        mem::swap(&mut right, &mut up);
    }
    let outline = corners.iter().map(|corner| Vec2::new(corner[right], corner[up])).collect();
    triangulate(&vec![outline], -1.0, true).into_iter().map(|t| [t.x, t.y, t.z].map(|i| face[i as usize]))
}

#[cfg(test)]
mod tests {
    use glam::Quat;
    use proptest::{collection::vec, prelude::*};

    use super::*;

    /// Cuts a face with the given outline and returns its triangles with their corners' places.
    fn cut_outline(outline: &[Vec3]) -> Vec<[Vec3; 3]> {
        let mut faces = Faces::default();
        faces.push(&(0..outline.len() as u32).collect::<Vec<_>>());
        let triangles = faces.into_triangles(outline).unwrap();
        triangles.iter().map(|triangle| triangle.map(|i| outline[i as usize])).collect()
    }

    proptest! {
        /// Shapes with notches keep their area, and no triangle faces the other way.
        #[test]
        fn cuts_any_star(radii in vec(0.1f32..1.0, 4..40), x in -3.0f32..3.0, y in -3.0f32..3.0) {
            let tilt = Quat::from_rotation_y(y) * Quat::from_rotation_x(x);
            let step = std::f32::consts::TAU / radii.len() as f32;
            let outline = radii.iter().enumerate();
            let outline = outline.map(|(i, &radius)| tilt * Quat::from_rotation_z(i as f32 * step) * Vec3::X * radius);
            let outline: Vec<Vec3> = outline.collect();

            let areas = cut_outline(&outline).into_iter().map(|[a, b, c]| (b - a).cross(c - a).dot(tilt * Vec3::Z) / 2.0);
            let areas: Vec<f32> = areas.collect();
            prop_assert_eq!(areas.len(), outline.len() - 2);
            prop_assert!(areas.iter().all(|&area| area > -1e-6), "{:?}", areas);
            let expected: f32 = (0..radii.len()).map(|i| radii[i] * radii[(i + 1) % radii.len()] * step.sin() / 2.0).sum();
            prop_assert!((areas.iter().sum::<f32>() - expected).abs() < 1e-4);
        }
    }

    /// A long strip, rolled up. Cutting it corner by corner would take minutes.
    #[test]
    fn cuts_a_spiral() {
        let half = MOST_CORNERS / 2;
        let point = |i: usize, radius: f32| {
            Quat::from_rotation_z(i as f32 * 0.05) * Vec3::X * (radius + i as f32 * 0.01)
        };
        let inside = (0..half).map(|i| point(i, 5.0));
        let outline: Vec<Vec3> = inside.chain((0..half).rev().map(|i| point(i, 5.5))).collect();
        let areas = cut_outline(&outline).into_iter().map(|[a, b, c]| (b - a).cross(c - a).z / 2.0);
        let areas: Vec<f32> = areas.collect();
        assert_eq!(areas.len(), MOST_CORNERS - 2);
        assert!(areas.iter().all(|&area| area <= 1e-3));
    }

    /// Triangles with three corners on a straight edge would have no surface.
    #[test]
    fn copes_with_corners_along_straight_edges() {
        let tilt = Quat::from_rotation_z(0.7) * Quat::from_rotation_x(0.9);
        let bend = [[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
        let bend = bend.map(|[x, y]| tilt * Vec3::new(x, y, 0.0));
        let edges = bend.iter().zip(bend.iter().cycle().skip(1));
        let outline: Vec<Vec3> =
            edges.flat_map(|(a, b)| (0..4).map(|i| a.lerp(*b, i as f32 / 4.0))).collect();
        let areas = cut_outline(&outline).into_iter().map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0);
        let areas: Vec<f32> = areas.collect();
        assert_eq!(areas.len(), 22);
        assert!(areas.iter().all(|&area| area > 0.01), "{areas:?}");
        assert!((areas.iter().sum::<f32>() - 6.0).abs() < 1e-4);
    }

    #[test]
    fn cuts_faces_that_are_no_real_surface() {
        let bow_tie = [Vec3::ZERO, Vec3::ONE, Vec3::X, Vec3::Y];
        assert_eq!(cut_outline(&bow_tie).len(), 2);
        assert_eq!(cut_outline(&[Vec3::ONE; MOST_CORNERS]).len(), MOST_CORNERS - 2);
        assert_eq!(cut_outline(&[Vec3::X, Vec3::Y]).len(), 0);
    }

    #[test]
    fn refuses_faces_that_would_take_forever() {
        let mut faces = Faces::default();
        faces.push(&vec![0; MOST_CORNERS + 1]);
        assert!(faces.into_triangles(&[Vec3::ZERO]).is_err());
    }
}
