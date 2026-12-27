//! How a figure stands: where its spots are on the finished figure, and what its feet do.

use miniaturist_geometry::{
    Bounds, Mesh,
    glam::{Affine3A, Quat, Vec2, Vec3, Vec3Swizzles},
};
use rayon::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    Spot, Up,
    feet::{Foot, Skin, share},
};

/// How a figure stands on its base. Turns places on the finished figure into spots of the recipe and back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stand {
    /// Length in mm that spots count as 1. It is the height of the figure before any repair, unless it was tipped to stand
    /// on its feet.
    pub height_mm: f32,
    /// How far it is turned, in degrees counter-clockwise seen from above.
    pub turn: f32,
    /// How it is tipped before that, by itself and by hand.
    pub tip: Quat,
    /// The legs that were made longer or shorter so that all feet stand.
    pub legs: Vec<FittedLeg>,
    /// Where the middle of its floor stands on the finished figure, in mm.
    pub shift: Vec3,
    /// From the raw model to the spots of the recipe: how it was turned, scaled and moved to stand upright.
    pub from_model: Affine3A,
}

/// A leg that was made longer or shorter. All lengths in mm, on the figure once it is tipped, but not turned or moved yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FittedLeg {
    /// Box around the leg, seen from above.
    min: Vec2,
    max: Vec2,
    /// Its lowest point before it was fitted.
    tip: Vec3,
    /// Height of the part that takes up the difference.
    length: f32,
    /// How much longer it is now, or shorter if it is negative.
    pub longer: f32,
}

impl Stand {
    /// The spot at a place in mm on the finished figure.
    pub fn spot(&self, place: Vec3) -> Spot {
        self.spot_unturned(self.turned().inverse().transform_point3(place))
    }

    /// The place of a spot in mm on the finished figure.
    pub fn place(&self, spot: Spot) -> Vec3 {
        self.on_finished(spot.to_mm(self.height_mm))
    }

    /// The place on the finished figure of a place on its subject, see [`crate::Figure::subject`].
    pub fn on_finished(&self, of_subject: Vec3) -> Vec3 {
        let place = self.tip * of_subject;
        let leg = self.leg_at(place);
        let place = leg.map_or(place, |leg| place - Vec3::Z * leg.longer * leg.share(place.z));
        self.turned().transform_point3(place)
    }

    /// The other way round: the place on the subject, in mm.
    pub fn on_subject(&self, of_finished: Vec3) -> Vec3 {
        self.unfitted(self.turned().inverse().transform_point3(of_finished))
    }

    /// The figure's subject as it stands on its base: tipped, with fitted legs, turned and moved.
    pub fn set_up(&self, subject: &Mesh) -> Mesh {
        let mut subject = subject.clone();
        subject.positions.par_iter_mut().for_each(|place| *place = self.on_finished(*place));
        subject
    }

    /// The place of a spot on the raw model, in its own unit.
    pub fn place_in_model(&self, spot: Spot) -> Vec3 {
        self.from_model.inverse().transform_point3(spot.to_mm(1.0))
    }

    /// From where the figure was made to where it stands: how it is tipped, turned and moved. It leaves out that legs were
    /// fitted.
    pub fn way(&self) -> Affine3A {
        self.turned() * Affine3A::from_quat(self.tip)
    }

    /// The part of it that comes after tipping: how the figure is turned and moved.
    pub(crate) fn turned(&self) -> Affine3A {
        Affine3A::from_rotation_translation(Quat::from_rotation_z(self.turn.to_radians()), self.shift)
    }

    /// The spot at a place on the figure before it was turned and moved, but tipped and with its legs fitted.
    pub(crate) fn spot_unturned(&self, place: Vec3) -> Spot {
        Spot::from_mm(self.unfitted(place), self.height_mm)
    }

    fn unfitted(&self, place: Vec3) -> Vec3 {
        let before = self.leg_at(place).map_or(place, |leg| place.with_z(leg.height_before(place.z)));
        self.tip.inverse() * before
    }

    /// The direction that points up on the finished figure, in the frame of the spots.
    pub fn up(&self) -> Vec3 {
        (self.tip.inverse() * Vec3::Z).normalize()
    }

    /// The fitted leg that a place belongs to. Boxes of legs that stand close together can overlap.
    fn leg_at(&self, place: Vec3) -> Option<&FittedLeg> {
        let at = place.xy();
        let near = self.legs.iter().filter(|leg| {
            leg.min.cmple(at).all() && leg.max.cmpge(at).all() && place.z < leg.tip.z + leg.length
        });
        near.min_by(|a, b| a.tip.xy().distance(at).total_cmp(&b.tip.xy().distance(at)))
    }

    /// The side of the raw model that points in a direction on the finished figure.
    pub fn side(&self, direction: Vec3) -> Up {
        let way = self.way() * self.from_model;
        let share = |side: &Up| way.transform_vector3(side.direction()).dot(direction);
        Up::ALL.into_iter().max_by(|a, b| share(a).total_cmp(&share(b))).unwrap_or_default()
    }
}

impl FittedLeg {
    /// The leg above a foot whose lengths are in the unit of the skin. `tip` tips it, `scale` leads to mm.
    pub(crate) fn of(skin: &Skin, foot: &Foot, tip: Quat, scale: f32) -> Self {
        let points: Vec<Vec3> = skin.points_of(foot).map(|point| tip * (point * scale)).collect();
        let Bounds { min, max } = Bounds::of(&points).unwrap_or(Bounds { min: Vec3::ZERO, max: Vec3::ZERO });
        // What lies on the surface can stick out of the points of its cells a little.
        let spare = skin.pitch() * scale;
        Self {
            min: min.xy() - spare,
            max: max.xy() + spare,
            tip: tip * (foot.tip * scale),
            length: foot.length * scale,
            longer: foot.longer * scale,
        }
    }

    /// How much of the move of the foot a height takes part in.
    fn share(&self, z: f32) -> f32 {
        share((z - self.tip.z) / self.length)
    }

    /// The height before the leg was fitted of what is at `z` now.
    fn height_before(&self, z: f32) -> f32 {
        let (mut low, mut high) = (z - self.longer.abs(), z + self.longer.abs());
        // A foot moves so little for its leg that higher places stay higher.
        for _ in 0..30 {
            let middle = (low + high) / 2.0;
            if middle - self.longer * self.share(middle) < z { low = middle } else { high = middle }
        }
        (low + high) / 2.0
    }
}

/// What the feet of a figure, its base and the name on it look like in numbers. All lengths and places in mm on the
/// finished figure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    /// Legs and what looks like them, the lowest first.
    pub feet: Vec<StandingFoot>,
    /// It stands on something wide, such as the underside of a sitting figure.
    pub is_flat: bool,
    /// How far the raw model was tipped to stand by itself, in degrees.
    pub tipped_degrees: f32,
    /// None if the figure stands by itself.
    pub base: Option<BasePlan>,
    /// None without a name.
    pub name: Option<NamePlan>,
}

/// The lower end of a leg, or of something that looks like one, such as a tail.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandingFoot {
    /// Its lowest place.
    pub at: Vec3,
    /// How far it ends above the base, or above the ground without one. 0 if it stands.
    pub gap: f32,
    /// Whether it stands.
    pub state: FootState,
    /// How far it reaches beyond the flat top of the base. 0 without a base.
    pub over: f32,
    /// How much longer its leg was made, or shorter if it is negative.
    pub longer: f32,
}

/// What a foot does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FootState {
    /// The base holds it.
    Stands,
    /// It ends in the air, but it would stand if the app set the figure on its feet.
    Hangs,
    /// It ends in the air however the figure stands. It is probably meant like that: a raised paw, or a tail.
    Raised,
}

/// Size and place of a base.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BasePlan {
    /// From left to right.
    pub length: f32,
    /// From front to back.
    pub width: f32,
    /// From below to its upper side.
    pub thickness: f32,
    /// Its middle, seen from above.
    pub middle: Vec2,
    /// Its outline, seen from above, counter-clockwise.
    pub rim: Vec<Vec2>,
}

/// Size and place of a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamePlan {
    /// Height of a capital letter.
    pub letter: f32,
    /// The smallest letters that can be printed.
    pub smallest: f32,
    /// Length of the whole name.
    pub length: f32,
    /// How far it stands out.
    pub relief: f32,
    /// From where it is read, in degrees: 0 from the front, 90 from the right.
    pub turn: f32,
    /// Its middle, from the middle of the base.
    pub at: Vec2,
    /// The corners of a box around it, seen from above: lower left, lower right, upper right, upper left for its reader.
    pub corners: [Vec2; 4],
    /// How far it reaches beyond the flat top of the base. That part is cut off.
    pub over: f32,
    /// The figure stands on it.
    pub is_covered: bool,
}

impl NamePlan {
    /// Whether so much of it reaches over the edge that it shows.
    pub(crate) fn is_over(&self) -> bool {
        self.over > 0.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_turn_with_the_figure() {
        let upright = Quat::from_rotation_arc(Vec3::Y, Vec3::Z);
        let from_model = Affine3A::from_quat(upright) * Affine3A::from_translation(Vec3::new(4.0, 0.0, 0.0));
        let (tip, legs, shift) = (Quat::IDENTITY, Vec::new(), Vec3::new(2.0, -3.0, 3.0));
        let stand = Stand { height_mm: 70.0, turn: 90.0, tip, legs, shift, from_model };
        let head = Spot { x: 0.5, y: 0.0, z: 1.0 };
        let place = stand.place(head);
        assert!((place - Vec3::new(2.0, 32.0, 73.0)).length() < 1e-4, "{place}");
        let back = stand.spot(place);
        assert!((back.to_mm(1.0) - head.to_mm(1.0)).length() < 1e-6, "{back:?}");
        // The raw model had Y up and its left side towards Z.
        assert_eq!([Vec3::Z, Vec3::Y, Vec3::X].map(|to| stand.side(to)), [Up::Y, Up::X, Up::Z]);
        assert!(stand.place_in_model(head).distance(Vec3::new(-3.5, 1.0, 0.0)) < 1e-6);
    }
}
