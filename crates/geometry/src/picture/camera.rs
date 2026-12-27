use std::f32::consts::FRAC_PI_2;

use glam::{Affine3A, Mat3, Vec2, Vec3, vec3};

use super::PictureSize;
use crate::Bounds;

/// The part of a picture's width and height that stays free at each border.
const MARGIN: f32 = 0.03;

/// A camera without lens faults. In its own frame it looks along -Z, with X to the right and Y up.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Camera {
    /// Turns places in the world into places in the camera's frame.
    pub from_world: Affine3A,
    /// Distance of the picture plane, in pixels.
    pub focal: f32,
    /// Where the line of sight meets the picture, in pixels from the upper left corner.
    pub center: Vec2,
}

impl Camera {
    /// Camera that shows the whole box. `turn` 0 looks from the viewer's side (-Y), 90 from the front (+X);
    /// `tilt` looks down from above; both in degrees.
    ///
    /// The distance doesn't depend on `turn`, so views from all around show the box in the same size.
    pub fn around(bounds: Bounds, turn: f32, tilt: f32, size: PictureSize) -> Self {
        let picture = Vec2::new(size.width as f32, size.height as f32);
        // A 70 mm lens on film 36 mm wide: long enough that near parts don't look too large.
        let focal = picture.min_element() * 70.0 / 36.0;
        // While it turns, the box stays inside an upright cylinder. This is the distance from which the cylinder's
        // rims just touch the borders of the picture: left and right, above, below.
        let (radius, height) = (bounds.size().truncate().length() / 2.0, bounds.size().z / 2.0);
        let (sin, cos) = tilt.to_radians().sin_cos();
        let reach = focal / (picture * (0.5 - MARGIN));
        let beside = radius * cos.hypot(reach.x) + height * sin.abs();
        let above = radius * (cos - reach.y * sin).abs() + height * (sin + reach.y * cos).abs();
        let below = radius * (cos + reach.y * sin).abs() + height * (sin - reach.y * cos).abs();
        let distance = beside.max(above).max(below);

        let from_world = Affine3A::from_translation(vec3(0.0, 0.0, -distance))
            * Affine3A::from_rotation_x(tilt.to_radians() - FRAC_PI_2)
            * Affine3A::from_rotation_z(-turn.to_radians())
            * Affine3A::from_translation(-bounds.center());
        Self { from_world, focal, center: picture / 2.0 }
    }

    /// The same view, enlarged so that what lies within `radius` of a place fills the picture. `None` if the place is
    /// behind the camera.
    ///
    /// A camera around a small box would come so near that it could be inside the figure. This one stays where it is.
    pub fn close_up(&self, at: Vec3, radius: f32, size: PictureSize) -> Option<Self> {
        let (place, distance) = self.project(at)?;
        let radius_in_pixels = self.focal * radius / distance;
        let picture = Vec2::new(size.width as f32, size.height as f32);
        let larger = picture.min_element() * (0.5 - MARGIN) / radius_in_pixels;
        Some(Self {
            focal: self.focal * larger,
            center: picture / 2.0 + (self.center - place) * larger,
            ..*self
        })
    }

    /// Where a place in the world appears in the picture, and how far away it is along the line of sight.
    /// `None` behind the camera.
    pub fn project(&self, place: Vec3) -> Option<(Vec2, f32)> {
        let p = self.to_picture().transform_point3(place);
        (p.z > 0.0).then(|| (p.truncate() / p.z, p.z))
    }

    /// Turns a place in the world into its place in the picture times its distance, followed by the distance.
    pub(super) fn to_picture(self) -> Affine3A {
        let lens = Mat3::from_cols(
            vec3(self.focal, 0.0, 0.0),
            vec3(0.0, -self.focal, 0.0),
            vec3(-self.center.x, -self.center.y, -1.0),
        );
        Affine3A::from_mat3(lens) * self.from_world
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn corners(bounds: Bounds) -> impl Iterator<Item = Vec3> {
        (0..8).map(move |i| {
            bounds.min + bounds.size() * vec3((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32)
        })
    }

    proptest! {
        #[test]
        fn the_whole_box_is_in_the_picture(
            min in prop::array::uniform3(-100.0f32..100.0),
            size in prop::array::uniform3(1.0f32..100.0),
            tilt in -90.0f32..90.0,
            (width, height) in (100u32..1000, 100u32..1000),
        ) {
            let bounds = Bounds { min: min.into(), max: Vec3::from(min) + Vec3::from(size) };
            let picture = Vec2::new(width as f32, height as f32);
            let mut farthest = 0.0f32;
            for turn in 0..72 {
                let camera = Camera::around(bounds, turn as f32 * 5.0, tilt, PictureSize { width, height });
                for corner in corners(bounds) {
                    let (at, _) = camera.project(corner).unwrap();
                    farthest = farthest.max(((at - picture / 2.0) / picture).abs().max_element());
                }
            }
            // A corner comes close to the border at some turn, but none leaves the picture.
            prop_assert!((0.44..0.471).contains(&farthest), "{}", farthest);
        }
    }

    #[test]
    fn turns_around_the_box() {
        let bounds = Bounds { min: Vec3::NEG_ONE, max: Vec3::ONE };
        let size = PictureSize { width: 200, height: 200 };
        // Turn, then the directions that appear on the right and towards the viewer.
        for (turn, right, near) in [
            (0.0, Vec3::X, Vec3::NEG_Y),
            (90.0, Vec3::Y, Vec3::X),
            (180.0, Vec3::NEG_X, Vec3::Y),
            (270.0, Vec3::NEG_Y, Vec3::NEG_X),
        ] {
            let camera = Camera::around(bounds, turn, 14.0, size);
            let (middle, distance) = camera.project(Vec3::ZERO).unwrap();
            assert!((middle - 100.0).length() < 0.01);
            let (at, _) = camera.project(right).unwrap();
            assert!(at.x > 110.0 && (at.y - 100.0).abs() < 0.01, "{turn}: {at}");
            let (at, near) = camera.project(near).unwrap();
            assert!(at.y > 101.0 && near < distance - 0.9, "{turn}: {at}, {near}");
            assert!(camera.project(Vec3::Z).unwrap().0.y < 90.0);
        }
    }

    #[test]
    fn a_close_up_shows_the_place_from_the_same_side() {
        let size = PictureSize { width: 300, height: 200 };
        let bounds = Bounds { min: Vec3::splat(-50.0), max: Vec3::splat(50.0) };
        let whole = Camera::around(bounds, 30.0, 14.0, size);
        let place = vec3(20.0, -30.0, 10.0);
        let near = whole.close_up(place, 5.0, size).unwrap();
        assert_eq!(near.from_world, whole.from_world);
        let up = whole.from_world.inverse().transform_vector3(Vec3::Y);
        for (at, expected) in [(place, 100.0), (place + 5.0 * up, 6.0), (place - 5.0 * up, 194.0)] {
            assert!((near.project(at).unwrap().0 - Vec2::new(150.0, expected)).length() < 0.1);
        }
        assert_eq!(whole.close_up(vec3(500.0, -900.0, 0.0), 5.0, size), None);
    }

    #[test]
    fn sees_nothing_behind_itself() {
        let camera = Camera { from_world: Affine3A::IDENTITY, focal: 100.0, center: Vec2::splat(50.0) };
        assert_eq!(camera.project(vec3(1.0, 2.0, -10.0)), Some((Vec2::new(60.0, 30.0), 10.0)));
        assert_eq!(camera.project(vec3(1.0, 2.0, 10.0)), None);
        assert_eq!(camera.project(vec3(1.0, 2.0, 0.0)), None);
    }
}
