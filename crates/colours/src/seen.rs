use miniaturist_figure::Piece;
use miniaturist_geometry::{
    Mesh,
    glam::{Vec2, Vec3},
    picture::{Camera, Drawing, PictureSize, draw},
};

/// Longest side of the drawing that tells what hides what, in pixels.
const LONGEST: f32 = 2048.0;
/// So much farther away than what the drawing shows, a place still counts as seen: a share of the figure's largest measure.
const BEHIND: f32 = 0.004;

/// How much of the figure's surface a camera sees, from 0 to 1. Base and name don't count, but they can hide a part of it.
/// `pieces` holds one for each triangle of the finished figure.
pub fn share_seen(finished: &Mesh, pieces: &[Piece], camera: &Camera) -> f32 {
    let Some(sight) = Sight::new(finished, camera) else { return 0.0 };
    let (mut seen, mut all) = (0.0_f64, 0.0_f64);
    for (&triangle, _) in finished.triangles.iter().zip(pieces).filter(|(_, piece)| **piece == Piece::Figure)
    {
        let corners = finished.corners(triangle);
        let area = f64::from((corners[1] - corners[0]).cross(corners[2] - corners[0]).length());
        all += area;
        if sight.sees(corners) {
            seen += area;
        }
    }
    if all > 0.0 { (seen / all) as f32 } else { 0.0 }
}

/// Tells what a camera sees of a mesh.
struct Sight {
    camera: Camera,
    eye: Vec3,
    /// What is nearest in each pixel, and so hides everything behind it.
    drawing: Drawing,
    behind: f32,
}

impl Sight {
    /// None if the camera sees nothing at all.
    fn new(mesh: &Mesh, camera: &Camera) -> Option<Self> {
        let corners: Vec<Vec2> =
            mesh.positions.iter().filter_map(|&place| Some(camera.project(place)?.0)).collect();
        let low = corners.iter().copied().fold(Vec2::INFINITY, Vec2::min);
        let extent = corners.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max) - low;
        let bounds = mesh.bounds().filter(|_| extent.min_element() > 0.0)?;
        let scale = LONGEST / extent.max_element();
        let camera = Camera {
            focal: camera.focal * scale,
            center: (camera.center - low) * scale,
            from_world: camera.from_world,
        };
        let [width, height] = (extent * scale).ceil().max(Vec2::ONE).to_array().map(|length| length as u32);
        Some(Self {
            camera,
            eye: camera.from_world.inverse().transform_point3(Vec3::ZERO),
            drawing: draw(mesh, &camera, PictureSize { width, height }),
            behind: BEHIND * bounds.size().max_element(),
        })
    }

    /// Whether a triangle looks there and nothing hides it.
    fn sees(&self, [a, b, c]: [Vec3; 3]) -> bool {
        let middle = (a + b + c) / 3.0;
        let is_turned_here = (b - a).cross(c - a).dot(self.eye - middle) > 0.0;
        let Some((at, distance)) = self.camera.project(middle).filter(|_| is_turned_here) else {
            return false;
        };
        let PictureSize { width, height } = self.drawing.size;
        let [x, y] = at.to_array().map(|along| along.max(0.0) as u32);
        let nearest = self.drawing.depth[(y.min(height - 1) * width + x.min(width - 1)) as usize];
        distance <= nearest + self.behind
    }
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::glam::vec3;

    use super::*;
    use crate::shapes::block;

    #[test]
    fn a_camera_sees_what_faces_it_and_isnt_hidden() {
        let mut mesh = block(Vec3::ZERO, Vec3::splat(10.0));
        let mut pieces = vec![Piece::Figure; mesh.triangles.len()];
        let size = PictureSize { width: 300, height: 300 };
        let bounds = mesh.bounds().unwrap();
        // Straight from one side, one of six; over a corner, three.
        let share = share_seen(&mesh, &pieces, &Camera::around(bounds, 0.0, 0.0, size));
        assert!((share - 1.0 / 6.0).abs() < 1e-3, "{share}");
        let share = share_seen(&mesh, &pieces, &Camera::around(bounds, 45.0, 30.0, size));
        assert!((share - 0.5).abs() < 1e-3, "{share}");

        // A wall in front of it that isn't the figure.
        let wall = block(vec3(-20.0, -15.0, -20.0), vec3(20.0, -13.0, 20.0));
        let first = mesh.positions.len() as u32;
        mesh.positions.extend(&wall.positions);
        mesh.triangles.extend(wall.triangles.iter().map(|triangle| triangle.map(|index| index + first)));
        pieces.resize(mesh.triangles.len(), Piece::Base);
        let camera = Camera::around(mesh.bounds().unwrap(), 0.0, 0.0, size);
        assert_eq!(share_seen(&mesh, &pieces, &camera), 0.0);
    }
}
