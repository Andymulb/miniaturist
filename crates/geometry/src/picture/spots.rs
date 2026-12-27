use glam::{Mat3, Vec2, Vec3, vec2, vec3};
use rayon::prelude::*;

use super::{Camera, Paint, PictureSize, draw, smooth::Smooth};
use crate::Mesh;

/// The bit of surface that a pixel shows.
pub(super) struct Spot {
    /// Place in the camera's frame.
    pub place: Vec3,
    /// Unit vector towards the side that the camera sees, in the camera's frame.
    pub normal: Vec3,
    /// sRGB colour of the mesh, or `None` for clay.
    pub color: Option<[u8; 3]>,
}

/// What each pixel shows; `None` where there is no mesh.
pub(super) fn spots(mesh: &Mesh, camera: &Camera, size: PictureSize, paint: Paint) -> Vec<Option<Spot>> {
    let drawing = draw(mesh, camera, size);
    let smooth = Smooth::new(mesh);
    let to_picture = camera.to_picture();
    let in_camera = |v| camera.from_world.transform_vector3(v);
    let mixed = |colors: &[[u8; 3]], triangle: [u32; 3], share: Vec3| {
        let [a, b, c] = triangle.map(|i| Vec3::from(colors[i as usize].map(f32::from)));
        Some((Mat3::from_cols(a, b, c) * share).to_array().map(|c| c.round() as u8))
    };
    let color = |number: u32, triangle: [u32; 3], share: Vec3| match paint {
        Paint::Colors if !mesh.colors.is_empty() => mixed(&mesh.colors, triangle, share),
        Paint::Points(colors) => mixed(colors, triangle, share),
        Paint::Triangles { colors, triangles } => Some(colors[usize::from(triangles[number as usize])]),
        Paint::Clay | Paint::Colors => None,
    };
    let spot = |(pixel, &number): (usize, &u32)| {
        let triangle = *mesh.triangles.get(number as usize)?;
        let width = size.width as usize;
        let middle = vec2((pixel % width) as f32, (pixel / width) as f32) + 0.5;
        let share = shares(mesh.corners(triangle).map(|corner| to_picture.transform_point3(corner)), middle);
        let (at, normal) = smooth.at(number, share);
        let place = camera.from_world.transform_point3(at);
        // Raw models are open, so the inner side of a surface can be seen too.
        let side = -in_camera(smooth.face(number)).dot(place).signum();
        let normal = (in_camera(normal) * side).normalize_or(Vec3::Z);
        Some(Spot { place, normal, color: color(number, triangle, share) })
    };
    drawing.triangle.par_iter().enumerate().map(spot).collect()
}

/// How much each corner of a triangle counts at a place in the picture. The three numbers add up to 1. The corners are
/// given as by [`Camera::to_picture`].
fn shares(corners: [Vec3; 3], at: Vec2) -> Vec3 {
    let [a, b, c] = corners.map(|p| p.truncate() - at * p.z);
    let areas = vec3(b.perp_dot(c), c.perp_dot(a), a.perp_dot(b));
    // Rounding can put the middle of a pixel a little outside of its triangle.
    let areas = (areas * areas.element_sum().signum()).max(Vec3::ZERO);
    let sum = areas.element_sum();
    // It can also give a pixel to a triangle whose corners lie on one line.
    if sum > 0.0 { areas / sum } else { Vec3::splat(1.0 / 3.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_near_corner_takes_more_room_than_a_far_one() {
        // The second corner is three times as far away as the others. In the picture, the first two are at 0 and 10.
        let corners = [vec3(0.0, 0.0, 1.0), vec3(30.0, 0.0, 3.0), vec3(0.0, 10.0, 1.0)];
        let share = shares(corners, vec2(5.0, 0.0));
        assert!((share - vec3(0.75, 0.25, 0.0)).abs().max_element() < 1e-6, "{share}");
    }

    #[test]
    fn corners_on_one_line_have_shares_too() {
        // Such a triangle covers a pixel now and then, because its corners are rounded before it is drawn.
        let line = [1.0, 2.0, 4.0].map(|x| vec3(x, 3.0 * x, 1.0));
        let share = shares(line, vec2(2.0, 6.0));
        assert!((share.element_sum() - 1.0).abs() < 1e-6, "{share}");
    }
}
