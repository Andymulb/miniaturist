//! The triangles that marching cubes draws in a cube, for each of the 256 ways its corners can lie inside or outside.
//!
//! They follow from two rules, which give every surface exactly two triangles at each edge:
//!
//! 1. Where the surface crosses a face of the cube depends only on the four corners of that face. So the two cubes
//!    at a face draw the same lines on it.
//! 2. No other side of a triangle lies in a face, because the cube beyond that face could draw the same one.

use std::sync::LazyLock;

/// The triangles for each pattern of inside corners, facing outside. Their corners lie on edges of the cube.
pub(super) static TRIANGLES: LazyLock<Vec<Vec<[Edge; 3]>>> = LazyLock::new(|| {
    (0..=255).map(|inside| outlines(inside).iter().flat_map(|outline| fan(outline)).collect()).collect()
});

/// An edge of the cube. Corners are numbered by their place: bit 0 is a step along X, bit 1 along Y, bit 2 along Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Edge {
    /// The end with the lower number.
    pub corner: u8,
    /// Where the edge leads from there: 0 along X, 1 along Y, 2 along Z.
    pub axis: u8,
}

impl Edge {
    fn between(a: u8, b: u8) -> Self {
        Self { corner: a & b, axis: (a ^ b).trailing_zeros() as u8 }
    }

    /// Whether both edges belong to the same face of the cube.
    fn shares_face(self, other: Self) -> bool {
        let steps = self.corner ^ other.corner;
        (0..3).any(|axis| axis != self.axis && axis != other.axis && steps >> axis & 1 == 0)
    }
}

/// The corners of each face, counter-clockwise when seen from outside.
fn faces() -> impl Iterator<Item = [u8; 4]> {
    (0..3).flat_map(|axis| {
        let [far, right, up] = [0, 1, 2].map(|turn| 1 << ((axis + turn) % 3));
        [[far, far | right, far | right | up, far | up], [0, up, right | up, right]]
    })
}

/// The closed lines along which the surface crosses the faces, counter-clockwise when seen from outside the body.
fn outlines(inside: u8) -> Vec<Vec<Edge>> {
    let mut lines = Vec::new();
    for face in faces() {
        for first in 0..4 {
            let corner = |i: usize| face[(first + i) % 4];
            let is_inside = |i: usize| inside >> corner(i) & 1 == 1;
            // Every group of neighbouring inside corners, here from 1 to `last`, is cut off by a line of its own.
            if !is_inside(0) && is_inside(1) {
                let last = (1..3).find(|&i| !is_inside(i + 1)).unwrap_or(3);
                lines.push((
                    Edge::between(corner(0), corner(1)),
                    Edge::between(corner(last), corner(last + 1)),
                ));
            }
        }
    }
    let mut outlines = Vec::new();
    while let Some((start, mut end)) = lines.pop() {
        let mut outline = vec![start];
        while let Some(next) = lines.iter().position(|line| line.0 == end) {
            outline.push(end);
            end = lines.swap_remove(next).1;
        }
        outlines.push(outline);
    }
    outlines
}

/// Splits an outline into triangles with a common corner, from which no new side lies in a face of the cube.
fn fan(outline: &[Edge]) -> impl Iterator<Item = [Edge; 3]> {
    let count = outline.len();
    let point = move |i: usize| outline[i % count];
    let tip = (0..count)
        .find(|&tip| (2..count - 1).all(|i| !point(tip).shares_face(point(tip + i))))
        .expect("each of the 256 patterns has such a corner");
    (1..count - 1).map(move |i| [point(tip), point(tip + i), point(tip + i + 1)])
}
