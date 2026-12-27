//! From flat outlines to closed bodies.

use i_overlay::i_float::int::point::IntPoint;
use manifold_rust::{
    linalg,
    polygon::triangulate_idx,
    types::{PolyVert, PolygonsIdx},
};
use miniaturist_geometry::{Mesh, glam::Vec2};

use super::outline::{Outline, point};

/// Raises an outline from one height to another. `place` turns a point of the outline into a place in mm.
///
/// Every point of a contour gets corners of its own, even where two contours touch. So the bodies are always closed.
pub(super) fn raise(outline: &Outline, heights: [f32; 2], place: impl Fn(Vec2) -> Vec2) -> Mesh {
    let mut places: Vec<Vec2> = Vec::new();
    let mut number = |p: &IntPoint| {
        places.push(place(point(p)));
        PolyVert { pos: linalg::Vec2::new(p.x.into(), p.y.into()), idx: places.len() as i32 - 1 }
    };
    let contours: PolygonsIdx =
        outline.iter().flatten().map(|contour| contour.iter().map(&mut number).collect()).collect();

    // The points of the floor come first, then those of the lid in the same order.
    let above = places.len() as u32;
    let positions = heights.iter().flat_map(|&z| places.iter().map(move |p| p.extend(z))).collect();
    let mut triangles = Vec::new();
    let automatic = -1.0;
    for t in triangulate_idx(&contours, automatic, false) {
        let [a, b, c] = [t.x, t.y, t.z].map(|i| i as u32);
        triangles.extend([[a, c, b], [above + a, above + b, above + c]]);
    }
    for contour in &contours {
        for (i, a) in contour.iter().enumerate() {
            let [a, b] = [a.idx, contour[(i + 1) % contour.len()].idx].map(|i| i as u32);
            triangles.extend([[a, b, above + b], [a, above + b, above + a]]);
        }
    }
    Mesh::new(positions, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lettering::outline::unite;

    fn square(from: i32, to: i32) -> Vec<IntPoint> {
        [(from, from), (to, from), (to, to), (from, to)].map(|(x, y)| IntPoint::new(x, y)).to_vec()
    }

    #[test]
    fn a_frame_gets_walls_inside_and_outside() {
        let mut hole = square(300, 700);
        hole.reverse();
        let body = raise(&unite(&[square(0, 1000), hole]), [2.0, 3.0], |p| p / 100.0);
        assert!(body.surface().is_closed(), "{:?}", body.surface());
        assert!((body.volume() - 84.0).abs() < 1e-3, "{}", body.volume());
        assert!((body.area() - (2.0 * 84.0 + 40.0 + 16.0)).abs() < 1e-3, "{}", body.area());
        let bounds = body.bounds().unwrap();
        assert_eq!((bounds.min.to_array(), bounds.max.to_array()), ([0.0, 0.0, 2.0], [10.0, 10.0, 3.0]));
    }

    #[test]
    fn bodies_that_touch_in_a_corner_are_closed() {
        let body = raise(&unite(&[square(0, 1000), square(1000, 2000)]), [0.0, 1.0], |p| p / 100.0);
        assert!(body.surface().is_closed(), "{:?}", body.surface());
        assert!((body.volume() - 200.0).abs() < 1e-3, "{}", body.volume());
    }
}
