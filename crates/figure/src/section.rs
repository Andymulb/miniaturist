//! What a closed body looks like at one height, seen from above.

use miniaturist_geometry::{
    Mesh,
    glam::{Vec2, Vec3, Vec3Swizzles},
};
use rayon::prelude::*;

/// The outline of a closed body at one height, as straight pieces in no order.
pub(crate) struct Section(Vec<[Vec2; 2]>);

impl Section {
    pub fn of(body: &Mesh, height: f32) -> Self {
        let cut = |[a, b]: [Vec3; 2]| {
            ((a.z <= height) != (b.z <= height)).then(|| a.lerp(b, (height - a.z) / (b.z - a.z)).xy())
        };
        let piece = |&triangle: &[u32; 3]| {
            let [a, b, c] = body.corners(triangle);
            let mut ends = [[a, b], [b, c], [c, a]].into_iter().filter_map(cut);
            Some([ends.next()?, ends.next()?])
        };
        Self(body.triangles.par_iter().filter_map(piece).collect())
    }

    /// Whether a place lies inside of the body or closer to it than a distance.
    pub fn is_near(&self, place: Vec2, distance: f32) -> bool {
        let is_beside = |&[a, b]: &[Vec2; 2]| {
            let length = a.distance_squared(b);
            let along = if length > 0.0 { ((place - a).dot(b - a) / length).clamp(0.0, 1.0) } else { 0.0 };
            place.distance(a.lerp(b, along)) < distance
        };
        self.holds(place) || self.0.iter().any(is_beside)
    }

    /// Whether a place lies inside of the body: a line from there to the right leaves it once more than it enters it.
    fn holds(&self, place: Vec2) -> bool {
        let is_right = |[a, b]: &&[Vec2; 2]| {
            (a.y <= place.y) != (b.y <= place.y)
                && a.x + (b.x - a.x) * (place.y - a.y) / (b.y - a.y) > place.x
        };
        self.0.iter().filter(is_right).count() % 2 == 1
    }

    /// Whether some of it lies where `is_wanted` says. That may not hold a hole smaller than a millimetre. `inside` is one
    /// of its places.
    pub fn reaches(&self, inside: Vec2, is_wanted: impl Fn(Vec2) -> bool) -> bool {
        let along = |&[a, b]: &[Vec2; 2]| {
            let steps = a.distance(b).ceil().max(1.0) as u32;
            (0..=steps).any(|i| is_wanted(a.lerp(b, i as f32 / steps as f32)))
        };
        self.0.iter().any(along) || self.holds(inside)
    }
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::glam::vec3;

    use super::*;
    use crate::shapes::block;

    #[test]
    fn tells_what_is_inside_and_what_is_near() {
        let mut body = block(vec3(0.0, 0.0, 0.0), vec3(10.0, 10.0, 10.0));
        body.append(&block(vec3(20.0, 0.0, 0.0), vec3(30.0, 10.0, 4.0)));
        let low = Section::of(&body, 2.0);
        let near = |section: &Section| {
            [(5.0, 5.0), (10.2, 5.0), (11.0, 5.0), (25.0, 5.0)].map(|at| section.is_near(at.into(), 0.3))
        };
        assert_eq!(near(&low), [true, true, false, true]);
        assert_eq!(near(&Section::of(&body, 6.0)), [true, true, false, false]);
        assert!(low.reaches(Vec2::splat(15.0), |place| place.x > 29.0));
        assert!(low.reaches(Vec2::splat(5.0), |_| false) && !low.reaches(Vec2::splat(15.0), |_| false));
    }
}
