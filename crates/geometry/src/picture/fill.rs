use std::ops::Range;

use glam::{DVec3, Vec3};
use rayon::prelude::*;

use super::{Camera, PictureSize};
use crate::Mesh;

/// Steps per pixel. Corners are rounded to whole steps and everything after that is exact, so triangles that share an
/// edge never leave a gap and never cover a pixel twice.
const STEPS: i64 = 4096;

/// Corners may lie this many pixels away from the picture's corner. The rest of a triangle is cut off, so that the
/// numbers stay small enough for exact work.
const REACH: f32 = 65536.0;

/// Nothing nearer than this is drawn, because places in the picture are divided by the distance.
const NEAREST: f32 = 1e-6;

/// Triangles or points that a thread takes on at a time.
const PORTION: usize = 4096;

/// A corner of a triangle in the picture.
#[derive(Clone, Copy)]
pub(super) struct Corner {
    /// Steps from the left border.
    x: i32,
    /// Steps from the upper border.
    y: i32,
    /// 1 / distance.
    nearness: f32,
}

impl Corner {
    /// Corner from its place in the picture times its distance, followed by the distance.
    fn new(p: Vec3) -> Self {
        let steps = |v: f32| ((v / p.z).clamp(-REACH, REACH) * STEPS as f32).round_ties_even() as i32;
        Self { x: steps(p.x), y: steps(p.y), nearness: 1.0 / p.z }
    }
}

/// Calls `paint` for every row of every triangle that covers the middle of a pixel, with the number of the triangle,
/// its corners, the row and the covered columns.
pub(super) fn fill(
    mesh: &Mesh,
    camera: &Camera,
    size: PictureSize,
    paint: impl Fn(u32, &[Corner; 3], usize, Range<usize>) + Sync,
) {
    let to_picture = camera.to_picture();
    let place = |i: u32| to_picture.transform_point3(mesh.positions[i as usize]);
    let corners: Vec<Option<Corner>> = (0..mesh.positions.len() as u32)
        .into_par_iter()
        .with_min_len(PORTION)
        .map(|i| Some(place(i)).filter(|p| is_drawable(*p)).map(Corner::new))
        .collect();
    mesh.triangles.par_chunks(PORTION).enumerate().for_each(|(portion, triangles)| {
        for (i, triangle) in triangles.iter().enumerate() {
            let number = (portion * PORTION + i) as u32;
            if let [Some(a), Some(b), Some(c)] = triangle.map(|i| corners[i as usize]) {
                fill_triangle([a, b, c], size, |t, row, columns| paint(number, t, row, columns));
            } else {
                let rest = clip(triangle.map(place));
                for i in 2..rest.len() {
                    let part = [rest[0], rest[i - 1], rest[i]].map(Corner::new);
                    fill_triangle(part, size, |t, row, columns| paint(number, t, row, columns));
                }
            }
        }
    });
}

/// True if a corner can be used as it is: in front of the camera and not too far outside the picture.
fn is_drawable(p: Vec3) -> bool {
    p.z >= NEAREST && p.truncate().abs().max_element() <= REACH * p.z
}

/// Calls `paint` with each row and the columns whose middles lie in the triangle. A middle exactly on an edge belongs
/// to the triangle right of the edge, or below it if the edge is level.
fn fill_triangle(corners: [Corner; 3], size: PictureSize, paint: impl Fn(&[Corner; 3], usize, Range<usize>)) {
    let [a, b, c] = corners;
    let columns = first_middle(a.x.min(b.x).min(c.x))..first_middle(a.x.max(b.x).max(c.x));
    let rows = first_middle(a.y.min(b.y).min(c.y))..first_middle(a.y.max(b.y).max(c.y));
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    let mut sorted = corners;
    sorted.sort_unstable_by_key(|c| c.y);
    let [top, middle, bottom] = sorted;
    for row in rows.start.max(0)..rows.end.min(i64::from(size.height)) {
        let y = row * STEPS + STEPS / 2;
        let one = crossing(top, bottom, y);
        let other =
            if y < i64::from(middle.y) { crossing(top, middle, y) } else { crossing(middle, bottom, y) };
        let start = one.min(other).max(0);
        let end = one.max(other).min(i64::from(size.width));
        if start < end {
            paint(&corners, row as usize, start as usize..end as usize);
        }
    }
}

/// The first row or column whose middle doesn't lie before a place given in steps.
fn first_middle(place: i32) -> i64 {
    (i64::from(place) + STEPS / 2 - 1).div_euclid(STEPS)
}

/// The first column whose middle doesn't lie left of the edge from `a` down to `b`, at the height `y` between them.
/// Both triangles of an edge get the same answer.
fn crossing(a: Corner, b: Corner, y: i64) -> i64 {
    let [ax, ay, bx, by] = [a.x, a.y, b.x, b.y].map(i64::from);
    let (over, under) = ((ax - STEPS / 2) * (by - ay) + (bx - ax) * (y - ay), (by - ay) * STEPS);
    (over + under - 1).div_euclid(under)
}

/// Nearness of a triangle in the middle of a pixel, and by how much it grows from one column to the next.
/// Unlike the distance, it changes evenly across the picture.
pub(super) fn nearness_along([a, b, c]: &[Corner; 3], row: usize, column: usize) -> (f64, f64) {
    let to = |p: &Corner| [i64::from(p.x - a.x), i64::from(p.y - a.y)];
    let ([bx, by], [cx, cy]) = (to(b), to(c));
    let x = column as i64 * STEPS + STEPS / 2 - i64::from(a.x);
    let y = row as i64 * STEPS + STEPS / 2 - i64::from(a.y);
    let area = (bx * cy - by * cx) as f64;
    let (to_b, to_c) = (f64::from(b.nearness - a.nearness) / area, f64::from(c.nearness - a.nearness) / area);
    let first = (x * cy - y * cx) as f64 * to_b + (bx * y - by * x) as f64 * to_c;
    (f64::from(a.nearness) + first, STEPS as f64 * (cy as f64 * to_b - by as f64 * to_c))
}

/// Cuts off what lies behind the camera or too far outside the picture. Returns the corners of what is left.
fn clip(corners: [Vec3; 3]) -> Vec<Vec3> {
    if !corners.iter().all(|p| p.is_finite()) {
        return Vec::new();
    }
    let reach = f64::from(REACH);
    let borders = [
        (DVec3::Z, f64::from(NEAREST)),
        (DVec3::new(1.0, 0.0, reach), 0.0),
        (DVec3::new(-1.0, 0.0, reach), 0.0),
        (DVec3::new(0.0, 1.0, reach), 0.0),
        (DVec3::new(0.0, -1.0, reach), 0.0),
    ];
    let mut polygon = corners.map(|p| p.as_dvec3()).to_vec();
    for (direction, least) in borders {
        let height = |p: DVec3| direction.dot(p) - least;
        let mut kept = Vec::new();
        for (i, &p) in polygon.iter().enumerate() {
            let q = polygon[(i + 1) % polygon.len()];
            if height(p) >= 0.0 {
                kept.push(p);
            }
            if (height(p) >= 0.0) != (height(q) >= 0.0) {
                // Always from the inside to the outside, so that both triangles of an edge get the same point.
                let (inside, outside) = if height(p) >= 0.0 { (p, q) } else { (q, p) };
                kept.push(inside.lerp(outside, height(inside) / (height(inside) - height(outside))));
            }
        }
        polygon = kept;
    }
    polygon.into_iter().map(|p| p.as_vec3()).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

    use glam::{Affine3A, Vec2, vec3};
    use proptest::prelude::*;

    use super::*;

    /// Sees the place (x, -y, -1) at (x, y) in the picture.
    const CAMERA: Camera = Camera { from_world: Affine3A::IDENTITY, focal: 1.0, center: Vec2::ZERO };

    proptest! {
        /// A rectangle cut into 32 triangles. Its points lie on half pixels, so many edges run exactly through the
        /// middles of pixels.
        #[test]
        fn neighbors_leave_no_gap_and_no_overlap(
            moves in prop::collection::vec((-3i8..=3, -3i8..=3, any::<bool>()), 25),
        ) {
            let mut mesh = Mesh::default();
            for (i, &(right, down, falling)) in moves.iter().enumerate() {
                let (column, row, i) = (i % 5, i / 5, i as u32);
                let x = if column % 4 == 0 { 0.0 } else { f32::from(right) / 2.0 };
                let y = if row % 4 == 0 { 0.0 } else { f32::from(down) / 2.0 };
                mesh.positions.push(vec3(3.5 + 8.0 * column as f32 + x, -2.5 - 6.0 * row as f32 - y, -1.0));
                if column < 4 && row < 4 {
                    let [a, b, c, d] = [i, i + 1, i + 6, i + 5];
                    mesh.triangles.extend(if falling { [[a, b, c], [a, c, d]] } else { [[a, b, d], [b, c, d]] });
                }
            }
            let hits = [const { AtomicU8::new(0) }; 40 * 30];
            fill(&mesh, &CAMERA, PictureSize { width: 40, height: 30 }, |_, _, row, columns| {
                for column in columns {
                    hits[40 * row + column].fetch_add(1, Relaxed);
                }
            });
            for (i, hits) in hits.into_iter().enumerate() {
                let inside = (3..35).contains(&(i % 40)) && (2..26).contains(&(i / 40));
                prop_assert_eq!(hits.into_inner(), u8::from(inside), "pixel {} {}", i % 40, i / 40);
            }
        }
    }
}
