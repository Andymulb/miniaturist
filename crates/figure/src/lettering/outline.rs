//! Flat outlines on an integer grid: joining, growing and measuring them.

use i_overlay::{
    core::{fill_rule::FillRule, overlay::Overlay, overlay_rule::OverlayRule},
    i_float::int::{angle::Angle, point::IntPoint},
    i_shape::int::{
        area::Area,
        shape::{IntContour, IntShapes},
    },
    mesh::int::{
        arc::ArcOptions,
        style::{IntLineJoin, IntOutlineStyle},
    },
};
use miniaturist_geometry::glam::Vec2;

/// Areas with holes. The first contour of each runs counter-clockwise around it, the others clockwise around its
/// holes.
pub(super) type Outline = IntShapes<i32>;

/// Joins overlapping contours. The direction of a contour says whether it adds or cuts out, as usual in font files.
pub(super) fn unite(contours: &[IntContour<i32>]) -> Outline {
    Overlay::from_subj(contours).overlay(OverlayRule::Subject, FillRule::NonZero)
}

/// Moves the edge outwards by `by`, or inwards if it is negative. Corners that stick out get round.
pub(super) fn grow(outline: &Outline, by: i32) -> Outline {
    let ten_degrees = Angle::from_bits(u32::MAX / 36);
    let arc = ArcOptions { max_step: ten_degrees, ..ArcOptions::default() };
    Overlay::new(0).outline(outline, &IntOutlineStyle::new(by).line_join(IntLineJoin::Round(arc)))
}

/// What two outlines have in common.
pub(super) fn common(one: &Outline, other: &Outline) -> Outline {
    let [one, other] = [one, other].map(|outline| outline.iter().flatten().cloned().collect::<Vec<_>>());
    Overlay::from_subj_and_clip(&one, &other).overlay(OverlayRule::Intersect, FillRule::NonZero)
}

/// The area inside a line of points that runs around it.
pub(super) fn area(around: &[Vec2]) -> Outline {
    let point = |p: &Vec2| p.round().as_ivec2();
    unite(&[around.iter().map(point).map(|p| IntPoint::new(p.x, p.y)).collect()])
}

/// Places all over an outline, about one in each square of this width.
pub(super) fn places_on(outline: &Outline, width: f32) -> Vec<Vec2> {
    let sides: Vec<[Vec2; 2]> = sides(outline).collect();
    let heights = || points(outline).map(|point| point.y);
    let (low, high) = (heights().fold(f32::MAX, f32::min), heights().fold(f32::MIN, f32::max));
    let rows = ((high - low) / width).ceil().max(0.0) as u32;
    let mut found = Vec::new();
    for y in (0..rows).map(|row| low + (row as f32 + 0.5) * width) {
        let crossing = sides.iter().filter(|[a, b]| (a.y <= y) != (b.y <= y));
        let mut edges: Vec<f32> =
            crossing.map(|[a, b]| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)).collect();
        edges.sort_unstable_by(f32::total_cmp);
        for [from, to] in edges.as_chunks::<2>().0 {
            let steps = ((to - from) / width).ceil() as u32;
            found.extend((0..=steps).map(|i| Vec2::new((from + i as f32 * width).min(*to), y)));
        }
    }
    found
}

/// All points of an outline.
pub(super) fn points(outline: &Outline) -> impl Iterator<Item = Vec2> {
    outline.iter().flatten().flatten().map(point)
}

/// Width of the narrowest stroke, or `most` if every stroke is wider. That's the widest round pen that can draw the
/// outline.
pub(super) fn narrowest_stroke(outline: &Outline, most: i32) -> i32 {
    widest(most, |pen| {
        // The middle of the pen stays half a pen inside the edge. That path is torn where a joint is too narrow.
        let path = grow(outline, -pen / 2);
        if parts(&path) != parts(outline) {
            return false;
        }
        // An edge more than a pen away from the path belongs to an end that is too narrow. The tips of pointed corners
        // are too far away for every pen, so the sides are looked at between their ends, every half pen.
        let path: Vec<_> = sides(&path).collect();
        let pen = pen as f32;
        sides(outline).all(|[a, b]| {
            let places = (2.0 * a.distance(b) / pen).ceil();
            (0..places as u32).all(|i| {
                let p = a.lerp(b, (i as f32 + 0.5) / places);
                path.iter().any(|&side| distance(p, side) <= pen)
            })
        })
    })
}

/// Number of areas and of holes. Growing and shrinking leave splinters behind, which don't count; nothing in a letter
/// is as small as 0.01 x 0.01 em.
fn parts(outline: &Outline) -> (usize, usize) {
    let count =
        |contours: &[IntContour<i32>]| contours.iter().filter(|c| c.area_two().abs() > 2_000_000).count();
    (outline.iter().map(|area| count(&area[..1])).sum(), outline.iter().map(|area| count(&area[1..])).sum())
}

/// Width of the narrowest counter, the closed space in letters such as a, e and o, or `most` if every one is wider.
pub(super) fn narrowest_counter(outline: &Outline, most: i32) -> i32 {
    outline.iter().flat_map(|area| &area[1..]).fold(most, |narrowest, hole| {
        let hole = vec![vec![hole.iter().rev().copied().collect()]];
        widest(narrowest, |pen| !grow(&hole, -pen / 2).is_empty())
    })
}

/// The widest pen up to `most` that fits, to within 50 steps of the grid. Never less than these 50 steps.
fn widest(most: i32, fits: impl Fn(i32) -> bool) -> i32 {
    if fits(most) {
        return most;
    }
    let (mut good, mut bad) = (50, most);
    while bad - good > 50 {
        let pen = (good + bad) / 2;
        if fits(pen) { good = pen } else { bad = pen }
    }
    good
}

/// The straight pieces of all contours.
fn sides(outline: &Outline) -> impl Iterator<Item = [Vec2; 2]> {
    outline.iter().flatten().flat_map(|contour| {
        contour.iter().zip(contour.iter().cycle().skip(1)).map(|(a, b)| [point(a), point(b)])
    })
}

/// A point of the grid as numbers to compute with.
pub(super) fn point(p: &IntPoint) -> Vec2 {
    Vec2::new(p.x as f32, p.y as f32)
}

fn distance(p: Vec2, [a, b]: [Vec2; 2]) -> f32 {
    let along = (p - a).dot(b - a) / a.distance_squared(b);
    p.distance(a.lerp(b, along.clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(x: [i32; 2], y: [i32; 2]) -> IntContour<i32> {
        [(0, 0), (1, 0), (1, 1), (0, 1)].iter().map(|&(i, j)| IntPoint::new(x[i], y[j])).collect()
    }

    fn assert_near(value: i32, wanted: i32) {
        assert!((value - wanted).abs() <= 60, "{value} instead of {wanted}");
    }

    #[test]
    fn finds_the_narrow_bar_between_wide_ones() {
        let h = [
            rectangle([0, 10_000], [0, 50_000]),
            rectangle([9_000, 41_000], [23_000, 27_000]),
            rectangle([40_000, 50_000], [0, 50_000]),
        ];
        assert_near(narrowest_stroke(&unite(&h[..1]), 20_000), 10_000);
        assert_near(narrowest_stroke(&unite(&h), 20_000), 4_000);
        assert_eq!(narrowest_stroke(&unite(&h), 3_000), 3_000);
    }

    #[test]
    fn finds_joints_shorter_than_the_pen() {
        // Two blocks with a bridge, like the arch of an n and its stem.
        let blocks = [
            rectangle([0, 20_000], [0, 20_000]),
            rectangle([19_000, 25_000], [8_000, 11_000]),
            rectangle([24_000, 44_000], [0, 20_000]),
        ];
        assert_near(narrowest_stroke(&unite(&blocks), 15_000), 3_000);
        // A frame with a notch: it stays in one piece when it tears there.
        let edge = [(0, 0), (23, 0), (23, 7), (26, 7), (26, 0), (50, 0), (50, 50), (0, 50)];
        let mut hole = rectangle([10_000, 40_000], [10_000, 40_000]);
        hole.reverse();
        let frame = [edge.map(|(x, y)| IntPoint::new(1000 * x, 1000 * y)).to_vec(), hole];
        assert_near(narrowest_stroke(&unite(&frame), 15_000), 3_000);
    }

    #[test]
    fn finds_thin_ends() {
        let block_with_tail =
            [rectangle([0, 20_000], [0, 20_000]), rectangle([19_000, 40_000], [8_000, 11_000])];
        assert_near(narrowest_stroke(&unite(&block_with_tail), 15_000), 3_000);
    }

    #[test]
    fn pointed_corners_are_not_narrow_strokes() {
        // The slash of a percent sign: 10,000 steps wide, with corners of 57 degrees.
        let slash = [(0, 0), (11_930, 0), (44_400, 50_000), (32_470, 50_000)];
        let slash = unite(&[slash.iter().map(|&(x, y)| IntPoint::new(x, y)).collect()]);
        assert_near(narrowest_stroke(&slash, 20_000), 10_000);
    }

    #[test]
    fn even_a_needle_has_a_width() {
        // With 0, the next letter would be measured with a pen that never gets around it.
        let needle = [(0, 0), (50_000, 0), (0, 4_000)];
        let needle = unite(&[needle.iter().map(|&(x, y)| IntPoint::new(x, y)).collect()]);
        assert!(narrowest_stroke(&needle, 20_000) > 0);
    }

    #[test]
    fn growing_makes_strokes_wider_and_counters_narrower() {
        let mut hole = rectangle([10_000, 30_000], [10_000, 40_000]);
        hole.reverse();
        let o = unite(&[rectangle([0, 40_000], [0, 50_000]), hole]);
        assert_near(narrowest_counter(&o, 50_000), 20_000);
        assert_eq!(narrowest_counter(&o, 15_000), 15_000);
        let bolder = grow(&o, 2_000);
        assert_near(narrowest_stroke(&bolder, 50_000), 14_000);
        assert_near(narrowest_counter(&bolder, 50_000), 16_000);
    }
}
