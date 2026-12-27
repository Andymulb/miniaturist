//! Finds the thin part that a person points at, such as a strap or a splinter.

use miniaturist_geometry::{
    Bounds, Grid,
    glam::Vec3,
    voxel::{Neighbors, Parts, distance_squared, parts},
};
use rayon::prelude::*;

use crate::cells::{both, common_rows, cut_out, grow, map, minus, shrink, squared};

/// Radii in cells of the smallest and the largest ball that tell what is thin: a ball doesn't fit into it. So a thin part
/// is up to a twentieth of the figure's longest side thick.
const THINNEST: f32 = 3.0;
const THICKEST: f32 = 12.0;

/// The thin part nearest to a place, down to its root. None if there is none close by.
pub(crate) fn thin_part_near(body: &Grid<bool>, at: Vec3) -> Option<Grid<bool>> {
    let (mut radius, start) = nearest(body, at)?;
    let mut part = map(body, |_| false);
    part.cells[start] = true;
    part = thin_part(body, &part, radius);
    let pieces = count_pieces(&minus(body, &part));
    // A larger ball takes off more of the same part, such as its thicker root. It has reached something else once it goes
    // far beyond the part, or cuts something off, such as a foot.
    while radius < THICKEST {
        radius += 1.0;
        let Some(next) = grown(body, &part, radius) else { break };
        if count_pieces(&minus(body, &next)) > pieces {
            break;
        }
        // It adds less than a tenth.
        let is_at_the_root = 10 * next.count() < 11 * part.count();
        part = next;
        if is_at_the_root {
            break;
        }
    }
    Some(part)
}

/// Number of pieces that a body consists of. Crumbs, which are up to 3 cells wide, don't count.
fn count_pieces(body: &Grid<bool>) -> usize {
    parts(body, Neighbors::Faces).sizes.iter().filter(|&&size| size >= 30).count()
}

/// The radius of the smallest ball that finds the thin part nearest to a place, and a cell of that part.
fn nearest(body: &Grid<bool>, at: Vec3) -> Option<(f32, usize)> {
    /// How far away the part may be, in cells. A second try at the same place must not take off the next part.
    const REACH: f32 = 8.0;
    // From there on, balls that are cut off at the border don't matter.
    let margin = (REACH + 4.0 * THICKEST) * body.pitch;
    let around = cut_out(body, at - margin, at + margin, 0);
    let of_radius = |radius: f32| {
        // Edges are thin, too, but don't stick out as far.
        let parts = minus(&around, &grow(&shrink(&around, radius), 2.0 * radius));
        let cells = (0..parts.cells.len()).into_par_iter().filter(|&i| parts.cells[i]);
        // In whole cells, and the root of a splinter doesn't stick out.
        let distance = |i| (around.center_at(i).distance(at) / body.pitch - THINNEST).max(0.0) as u32;
        cells.map(|i| (distance(i), i)).min().map(|(distance, i)| (distance, radius, i))
    };
    let radii = (THINNEST as u32..=THICKEST as u32).map(|radius| radius as f32);
    let (distance, radius, start) = radii.filter_map(of_radius).min_by_key(|&(distance, ..)| distance)?;
    let start = body.cell_at(around.center_at(start))?;
    (distance as f32 <= REACH).then(|| (radius, body.index(start)))
}

/// What a larger ball makes of a thin part. None if that goes far beyond the part.
fn grown(body: &Grid<bool>, part: &Grid<bool>, radius: f32) -> Option<Grid<bool>> {
    let reach = 3.0 * radius;
    let bounds = Bounds::of(&part.centers(|cell| cell))?;
    let margin = (2.0 * reach + 2.0) * body.pitch;
    let near = |grid: &Grid<bool>| cut_out(grid, bounds.min - margin, bounds.max + margin, 0);
    let before = near(part);
    let after = thin_part(&near(body), &before, radius);
    let close = grow(&before, reach);
    if minus(&after, &close).cells.contains(&true) {
        return None;
    }
    let mut part = part.clone();
    for (whole, own) in common_rows(&part, &after) {
        part.cells[whole].iter_mut().zip(&after.cells[own]).for_each(|(cell, &new)| *cell |= new);
    }
    Some(part)
}

/// The thin part that some wanted cells belong to, with its root. Thin is what a ball of a radius in cells doesn't fit
/// into.
fn thin_part(body: &Grid<bool>, wanted: &Grid<bool>, radius: f32) -> Grid<bool> {
    let to_thick = distance_squared(&shrink(body, radius));
    let farther_than = |radius: f32| both(body, &map(&to_thick, |distance| distance > squared(radius)));
    let sticking_out = holding(&farther_than(2.0 * radius), wanted);
    let thin = both(&farther_than(radius), &grow(&sticking_out, radius + 1.0));
    holding(&thin, &sticking_out)
}

/// The connected parts of a set that hold some of the wanted cells.
fn holding(set: &Grid<bool>, wanted: &Grid<bool>) -> Grid<bool> {
    let Parts { labels, sizes } = parts(set, Neighbors::All);
    let mut holds = vec![false; sizes.len() + 1];
    labels.cells.iter().zip(&wanted.cells).for_each(|(&part, &wanted)| holds[part as usize] |= wanted);
    // Label 0 means empty.
    holds[0] = false;
    map(&labels, |part| holds[part as usize])
}
