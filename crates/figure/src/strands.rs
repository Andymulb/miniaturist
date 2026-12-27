//! Joins strands of fur that are too thin to be printed one by one.

use miniaturist_geometry::{Bounds, Grid, voxel::fill_holes};
use rayon::prelude::*;

use crate::{
    Note,
    body::Body,
    cells::{both, grow, relief, shrink, sticking_out, too_thin},
    repair::rework,
};

/// Closes the gaps between the strands of a shaggy coat, so that they become locks that can be printed. Returns `None`
/// if there is no such coat. `wall` is the thinnest wall in mm.
///
/// On a figure without a coat, everything stays as it is: an open beak or the tines of antlers must not grow together.
/// On one with a coat, only gaps between thin parts are closed, not that between a thin lower jaw and the snout.
pub(crate) fn join_strands(body: &Body, height_mm: f32, wall: f32) -> Option<Body> {
    /// A coat has more strands than this. An animal with antlers or a beard has at most 18 thin parts.
    const FEW: usize = 20;
    /// Number of cells below which a thin part is only the texture of fur.
    const SPECK: usize = 60;
    /// Width of the widest gap that is closed, in walls.
    const WIDEST: f32 = 3.0;

    let radius = WIDEST / 2.0 * wall;
    let (from, size) = (body.cells.origin, body.cells.size.as_vec3() * body.cells.pitch);
    let everything = Bounds { min: from, max: from + size };
    let mut joined = body.clone();
    let has_coat = rework(&mut joined, everything, radius / height_mm, true, |body| {
        let cells = Grid { pitch: body.pitch * height_mm, ..body.clone() };
        let thin = too_thin(&cells, wall);
        let is_strand = |part: usize| thin.sizes[part - 1] >= SPECK;
        if (1..=thin.sizes.len()).filter(|&part| is_strand(part)).count() <= FEW {
            return body.clone();
        }
        let strands = thin.labels.cells.par_iter().map(|&part| part > 0 && is_strand(part as usize));
        // Down to their roots, but no further, so that the relief of the fur elsewhere stays.
        let to_root = grow(&cells.with_cells(strands.collect()), relief(wall) / cells.pitch + 2.0);
        let strands = both(&sticking_out(&cells, wall, 0.5 * cells.pitch), &to_root);
        let radius = radius / cells.pitch;
        let locks = shrink(&grow(&strands, radius), radius);
        let with_locks = body.cells.par_iter().zip(&locks.cells).map(|(&cell, &lock)| cell || lock);
        let mut after = body.with_cells(with_locks.collect());
        fill_holes(&mut after);
        after
    });
    let volume = joined.cells.volume() - body.cells.volume();
    joined.notes.push(Note::JoinedStrands { volume });
    has_coat.then_some(joined)
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::glam::{UVec3, Vec2, Vec3, Vec3Swizzles, vec2, vec3};

    use super::*;

    /// The figure's height in mm: a cell is 0.2 mm wide.
    const HEIGHT: f32 = 40.0;
    const WALL: f32 = 1.2;

    /// A thick body with ridges of 0.8 mm on its flanks, a snout, a thin lower jaw 1.6 mm below it, and two rows of strands
    /// under the belly.
    fn animal(strands: usize) -> Body {
        let mut cells = Grid::filled(UVec3::new(170, 60, 210), vec3(-0.35, -0.15, -0.025), 0.005, false);
        let hangs = |p: Vec2| {
            (0..strands).any(|i| p.distance(vec2((i / 2) as f32 * 1.5 - 12.0, (i % 2) as f32 * 1.6)) < 0.35)
        };
        let is_inside = |p: Vec3| {
            let is_ridge = p.x.rem_euclid(1.6) < 0.6 && (26.0..36.0).contains(&p.z);
            let is_body = p.x < 9.0 && p.z > 20.0;
            let is_snout = p.x < 18.0 && p.z > 26.0;
            let is_jaw = p.x < 18.0 && (23.6..24.4).contains(&p.z);
            let is_strand = (8.0..21.0).contains(&p.z) && hangs(p.xy());
            let width = if is_body && is_ridge { 5.8 } else { 5.0 };
            p.x > -13.0 && p.y.abs() < width && p.z < HEIGHT && (is_body || is_snout || is_jaw || is_strand)
        };
        cells.cells = (0..cells.cells.len()).map(|i| is_inside(cells.center_at(i) * HEIGHT)).collect();
        Body { cells, changed: Vec::new(), notes: Vec::new() }
    }

    fn is_solid(body: &Body, place: Vec3) -> bool {
        body.cells.cells[body.cells.index(body.cells.cell_at(place / HEIGHT).unwrap())]
    }

    #[test]
    fn a_shaggy_coat_becomes_locks() {
        let before = animal(26);
        let after = join_strands(&before, HEIGHT, WALL).unwrap();
        let between = [vec3(-11.2, 0.8, 9.0), vec3(-2.3, 0.0, 14.0), vec3(5.2, 1.6, 19.5)];
        assert!(between.iter().all(|&place| !is_solid(&before, place) && is_solid(&after, place)));
        // The mouth and the relief of the fur stay open, and beside the coat nothing is added.
        let mouth = [vec3(14.0, 0.0, 25.2), vec3(14.0, 4.8, 25.2)];
        let others = [vec3(-3.7, 5.4, 30.0), vec3(-2.3, -1.0, 14.0), vec3(-2.3, 2.6, 14.0)];
        for open in mouth.into_iter().chain(others) {
            assert!(!is_solid(&after, open), "{open}");
        }
        let changed = after.changed.iter().filter(|&&changed| changed).count();
        assert_eq!(changed, after.cells.count() - before.cells.count());
        let [Note::JoinedStrands { volume }] = after.notes[..] else { panic!("{:?}", after.notes) };
        // Between two strands, the outside of a lock is a bit hollow.
        let block = 18.7 * 2.3 * 12.0;
        let strands = 26.0 * std::f64::consts::PI * 0.35 * 0.35 * 12.0;
        let share = volume * f64::from(HEIGHT).powi(3) / (block - strands);
        assert!((0.75..1.0).contains(&share), "{share} of the space between the strands");
    }

    #[test]
    fn a_few_strands_are_no_coat() {
        assert!(join_strands(&animal(16), HEIGHT, WALL).is_none());
        // Nor are strands that are thick enough on a larger figure.
        assert!(join_strands(&animal(26), 3.0 * HEIGHT, WALL).is_none());
    }
}
