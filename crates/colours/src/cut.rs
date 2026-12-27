//! Cuts triangles along the borders between filaments, so that each of them has one and the surface stays closed.

use std::collections::HashMap;

use miniaturist_figure::Piece;
use miniaturist_geometry::{Mesh, glam::Vec3};

use crate::{Fine, MOST_FILAMENTS, fine::split};

/// How much each filament counts at a point.
pub(crate) type Shares = [f32; MOST_FILAMENTS];

/// A cut surface. Its first points are those of the fine one before they were doubled.
pub(crate) struct Cut {
    pub mesh: Mesh,
    /// For each triangle a point of the fine surface with the same piece and filament.
    pub like: Vec<u32>,
}

/// `filaments` and `shares` hold one value for each point of `fine`. Only the figure itself is cut; base and name have one
/// filament each. A border lies where two filaments count the same.
pub(crate) fn cut(fine: &Fine, filaments: &[u8], shares: &[Shares]) -> Cut {
    let points = fine.points();
    let is_figure = |triangle: &[u32; 3]| fine.pieces[triangle[0] as usize] == Piece::Figure;
    let mut positions = fine.mesh.positions[..fine.single_points()].to_vec();
    let mut on_sides = HashMap::new();
    for &[a, b, c] in fine.mesh.triangles.iter().filter(|triangle| is_figure(triangle)) {
        for [a, b] in [[a, b], [b, c], [c, a]].map(|side| side.map(|point| point as usize)) {
            let (one, other) = (usize::from(filaments[a]), usize::from(filaments[b]));
            if one == other {
                continue;
            }
            let ends = [points[a].min(points[b]), points[a].max(points[b])];
            on_sides.entry(ends).or_insert_with(|| {
                let lead = (shares[a][one] - shares[a][other]).max(0.0);
                let other_lead = (shares[b][other] - shares[b][one]).max(0.0);
                let sum = lead + other_lead;
                // Not too close to an end, or the triangles there would have no area.
                let at = if sum > 1e-6 { (lead / sum).clamp(0.12, 0.88) } else { 0.5 };
                positions.push(fine.mesh.positions[a].lerp(fine.mesh.positions[b], at));
                positions.len() as u32 - 1
            });
        }
    }

    let mut triangles = Vec::with_capacity(fine.mesh.triangles.len() * 5 / 4);
    let mut like = Vec::with_capacity(triangles.capacity());
    for of_fine in &fine.mesh.triangles {
        let of = of_fine.map(|point| filaments[point as usize]);
        let triangle = of_fine.map(|point| points[point as usize]);
        if is_figure(of_fine) && of[0] == of[1] && of[1] == of[2] {
            triangles.push(triangle);
            like.push(of_fine[0]);
            continue;
        }
        let [a, b, c] = triangle;
        let on_side = |a: u32, b: u32| on_sides.get(&[a.min(b), a.max(b)]).copied();
        if let (true, [Some(ab), Some(bc), Some(ca)]) =
            (is_figure(of_fine), [on_side(a, b), on_side(b, c), on_side(c, a)])
        {
            // All three meet in the middle.
            let middle = positions.len() as u32;
            positions.push([ab, bc, ca].map(|point| positions[point as usize]).iter().sum::<Vec3>() / 3.0);
            for (corner, before, after, point) in [(a, ca, ab, 0), (b, ab, bc, 1), (c, bc, ca, 2)] {
                triangles.extend([[corner, after, middle], [corner, middle, before]]);
                like.extend([of_fine[point]; 2]);
            }
            continue;
        }
        split(triangle, &on_sides, &positions, &mut triangles);
        for part in &triangles[like.len()..] {
            // Its corners that are corners of the whole triangle always agree.
            let corner = part.iter().find_map(|point| triangle.iter().position(|corner| corner == point));
            like.push(of_fine[corner.unwrap_or(0)]);
        }
    }
    Cut { mesh: Mesh::new(positions, triangles), like }
}
