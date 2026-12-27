//! Where a photo was taken from.

use glam::{DAffine3, DQuat, DVec2, DVec3, Vec2};
use miniaturist_geometry::picture::Camera;

/// Number of values that say where a photo was taken from.
pub const VALUES: usize = 9;

/// Where a photo was taken from, relative to the middle of the figure.
///
/// The values are chosen so that each of them changes the outline in its own way: a camera that points past the figure
/// sees nearly the same outline as one that points straight at it, so the direction is the one from the camera to the
/// middle of the figure, not the one in which the camera points.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// Turns the figure for an eye that looks straight at its middle: X to the right, Y up, Z towards the eye.
    pub turn: DQuat,
    /// Where the middle of the figure appears, in pixels.
    pub at: DVec2,
    /// Pixels per mm at the middle of the figure.
    pub scale: f64,
    /// One divided by the distance of the middle of the figure in mm.
    pub nearness: f64,
    /// Where the line of sight meets the picture, in pixels.
    pub center: DVec2,
}

impl Pose {
    /// Distance of the picture plane in pixels.
    pub fn focal(&self) -> f64 {
        self.scale / self.nearness
    }

    /// Direction from the figure to the camera.
    pub fn towards_camera(&self) -> DVec3 {
        self.turn.inverse() * DVec3::Z
    }

    /// How much longer the figure looks in one direction than if the line of sight met another place in the picture. An
    /// object beside the line of sight looks 1 / cos times as long in that direction.
    pub fn stretch(&self, usual_center: DVec2) -> f64 {
        let [own, usual] = [self.center, usual_center].map(|center| {
            let beside = (self.at - center) / self.focal();
            // Turned by twice its direction, a stretch can be subtracted from another one.
            beside.rotate(beside) / 2.0
        });
        (own - usual).length()
    }

    /// The same place, seen in a picture that is larger by a factor.
    pub fn enlarged(&self, by: f64) -> Self {
        Self { at: self.at * by, scale: self.scale * by, center: self.center * by, ..*self }
    }

    /// The same place, seen in a picture whose upper left corner lies elsewhere.
    pub fn shifted(&self, by: DVec2) -> Self {
        Self { at: self.at + by, center: self.center + by, ..*self }
    }

    /// Changes all values by a step. The unit of each value is chosen so that a step of 1 moves the outline by about a
    /// hundredth of the size of the figure; `reach` is the radius of the figure in mm.
    pub fn moved(&self, step: &[f64; VALUES], reach: f64) -> Self {
        let step = step.map(|s| s * 0.01);
        let pixels = self.scale * reach;
        // The camera must stay outside of the figure. The wide lens of a phone comes almost that near.
        let nearness = (self.nearness + step[6] / reach).clamp(0.002 / reach, 0.95 / reach);
        let scale = self.scale * step[5].exp();
        Self {
            turn: (DQuat::from_scaled_axis(DVec3::new(step[0], step[1], step[2])) * self.turn).normalize(),
            at: self.at + DVec2::new(step[3], step[4]) * pixels,
            scale,
            nearness,
            center: self.center + DVec2::new(step[7], step[8]) * pixels * 10.0,
        }
    }

    /// The camera, for a figure with this middle.
    pub fn lens(&self, middle: DVec3) -> Lens {
        let beside = (self.at - self.center) / self.focal();
        let ahead = DVec3::new(beside.x, -beside.y, -1.0);
        let turn = DQuat::from_rotation_arc(DVec3::NEG_Z, ahead.normalize()) * self.turn;
        Lens {
            from_world: DAffine3::from_rotation_translation(turn, ahead / self.nearness)
                * DAffine3::from_translation(-middle),
            focal: self.focal(),
            center: self.center,
        }
    }
}

/// A [`Camera`] with more digits, because small changes of it are compared.
#[derive(Clone, Copy)]
pub struct Lens {
    from_world: DAffine3,
    pub focal: f64,
    center: DVec2,
}

impl Lens {
    pub fn camera(&self) -> Camera {
        Camera {
            from_world: self.from_world.as_affine3a(),
            focal: self.focal as f32,
            center: self.center.as_vec2(),
        }
    }

    /// Where a place in the world appears in the picture.
    pub fn project(&self, place: DVec3) -> DVec2 {
        let p = self.from_world.transform_point3(place);
        self.center + DVec2::new(p.x, -p.y) * (self.focal / -p.z)
    }

    /// Distance of a place along the line of sight.
    pub fn depth(&self, place: DVec3) -> f64 {
        -self.from_world.transform_point3(place).z
    }

    /// The place in the world that appears somewhere in the picture, `depth` away along the line of sight.
    pub fn place(&self, at: Vec2, depth: f32) -> DVec3 {
        let beside = (at.as_dvec2() - self.center) / self.focal;
        self.from_world.inverse().transform_point3(DVec3::new(beside.x, -beside.y, -1.0) * f64::from(depth))
    }
}
