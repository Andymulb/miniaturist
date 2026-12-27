//! Repairs of the solid body. They work in cells, so the body stays closed whatever happens.

use miniaturist_geometry::{
    Bounds, Grid,
    glam::Vec3,
    voxel::{distance_squared, fill_holes, keep_largest},
};
use rayon::prelude::*;

use crate::{
    Repair, Spot,
    body::Body,
    cells::{common_rows, cut_out, grow, map},
    remove::thin_part_near,
    strengthen::Strengths,
    thicken::thicken,
};

/// Applies the last of some repairs to a body that the ones before it were applied to. Returns false if there was nothing
/// to work on.
///
/// [`Repair::Smooth`] waits for [`crate::polish`]: as cells, thin ears would get even thinner and narrow gaps would
/// close. On the surface, opposite sides don't know of each other.
///
/// `strengths` tells how strongly each of the repairs works at a place.
pub(crate) fn apply(body: &mut Body, repairs: &[Repair], height_mm: f32, strengths: &Strengths) -> bool {
    let Some((repair, before)) = repairs.split_last() else { return false };
    let is_changed = match *repair {
        Repair::Remove { at } => remove(body, at.to_mm(1.0)),
        Repair::Thicken { at, radius, by_mm, .. } => {
            // Half a cell more than asked for. The surface still follows the raw model there, so it takes that back.
            let spare = 0.5 * body.cells.pitch * height_mm;
            let (before, after) = (added(before, spare, strengths), added(repairs, spare, strengths));
            let amount = |place| (after(place) - before(place)) / height_mm;
            let (most, floor) = ((by_mm + spare) / height_mm, floor(&body.cells));
            let bounds = Area::new(at, radius).bounds();
            rework(body, bounds, most, false, |cells| thicken(cells, amount, floor));
            // Not whether anything was added: another repair may have added as much before.
            return holds_surface(body, at, radius);
        }
        Repair::Smooth { at, radius, strength } => return strength > 0.0 && holds_surface(body, at, radius),
        Repair::CloseHole { at, radius } => {
            let area = Area::new(at, radius);
            let ball = radius.min(WIDEST_HOLE * body.cells.pitch);
            rework(body, area.bounds(), ball, true, |cells| close_hole(cells, &area, ball))
        }
        Repair::CutFlat { height, up } => cut_flat(body, height, up.map(Vec3::from)),
    };
    if is_changed {
        fill_holes(&mut body.cells);
        keep_largest(&mut body.cells);
    }
    is_changed
}

/// Tells how much material some repairs add at a place of the body, in mm. `spare` comes on top in each of them.
///
/// Where several of them reach, only the one that adds most counts. So the repairs that a check suggests help one by one
/// as well as all together.
pub(crate) fn added<'a>(
    repairs: &[Repair],
    spare: f32,
    strengths: &'a Strengths,
) -> impl Fn(Vec3) -> f32 + Sync + use<'a> {
    let thickened: Vec<(usize, Area, f32)> = (0..)
        .zip(repairs)
        .filter_map(|(index, repair)| match *repair {
            Repair::Thicken { at, radius, by_mm, .. } => Some((index, Area::new(at, radius), by_mm + spare)),
            _ => None,
        })
        .collect();
    move |place| {
        let amount = |(index, area, amount): &(usize, Area, f32)| match area.strength(place) {
            0.0 => 0.0,
            in_area => amount * in_area * strengths.at(*index, place),
        };
        thickened.iter().map(amount).fold(0.0, f32::max)
    }
}

/// A ball in which a repair works.
#[derive(Clone)]
pub(crate) struct Area {
    pub center: Vec3,
    pub radius: f32,
}

impl Area {
    /// Area of a recipe, in the units of the body.
    pub fn new(at: Spot, radius: f32) -> Self {
        Self { center: at.to_mm(1.0), radius }
    }

    /// The box around it.
    pub fn bounds(&self) -> Bounds {
        Bounds { min: self.center - self.radius, max: self.center + self.radius }
    }

    /// How strongly a repair works at a place: fully in the inner half of the ball, then less and less, and not at all
    /// from the rim on.
    pub fn strength(&self, place: Vec3) -> f32 {
        let outwards = (2.0 * place.distance(self.center) / self.radius - 1.0).clamp(0.0, 1.0);
        1.0 - outwards * outwards * (3.0 - 2.0 * outwards)
    }
}

/// Radius in cells of the largest ball that tells whether a place is part of a hole.
const WIDEST_HOLE: f32 = 48.0;

/// Lets `work` change the cells in a box. `reach` is how far a change depends on what is around it. `marks` tells whether
/// the changed cells are marked. Returns false if nothing changed.
pub(crate) fn rework(
    body: &mut Body,
    within: Bounds,
    reach: f32,
    marks: bool,
    work: impl FnOnce(&Grid<bool>) -> Grid<bool>,
) -> bool {
    /// Cells that are needed on top of that, to be safe.
    const SPARE: f32 = 4.0;
    let around = 2.0 * reach + SPARE * body.cells.pitch;
    let room = (reach / body.cells.pitch + SPARE).ceil() as i32;
    let before = cut_out(&body.cells, within.min - around, within.max + around, room);
    let after = work(&before);
    if after.cells == before.cells {
        return false;
    }
    make_room(body, &after, room);
    body.changed.resize(body.cells.cells.len(), false);
    for (whole, own) in common_rows(&body.cells, &after) {
        for (whole, own) in whole.zip(own) {
            body.changed[whole] |= marks && after.cells[own] != before.cells[own];
            body.cells.cells[whole] = after.cells[own];
        }
    }
    true
}

/// Enlarges the grid by `room` cells on every side if some new cells don't fit into it.
fn make_room(body: &mut Body, new: &Grid<bool>, room: i32) {
    const MARGIN: f32 = 3.0;
    let cells = &body.cells;
    let from = cells.origin + MARGIN * cells.pitch;
    let to = cells.origin + (cells.size.as_vec3() - MARGIN) * cells.pitch;
    let fits = |cell| (new.center(cell).cmpge(from) & new.center(cell).cmple(to)).all();
    if new.cells.par_iter().enumerate().all(|(i, &set)| !set || fits(new.cell(i))) {
        return;
    }
    let wider = |cells: &Grid<bool>| cut_out(cells, Vec3::NEG_INFINITY, Vec3::INFINITY, room);
    if !body.changed.is_empty() {
        body.changed = wider(&cells.with_cells(std::mem::take(&mut body.changed))).cells;
    }
    body.cells = wider(cells);
}

/// Height of the body's underside.
fn floor(cells: &Grid<bool>) -> f32 {
    let lowest = cells.cells.iter().position(|&cell| cell).map_or(0, |index| cells.cell(index).z);
    cells.origin.z + lowest as f32 * cells.pitch
}

/// Fills what a ball can't reach from outside. Close to the rim of the area, the filling sinks below the surface, so that
/// it ends without a step. Changes nothing if there is no hole in the middle: in a wide dent, the ball reaches the ground and
/// only a ring around it would be filled.
fn close_hole(body: &Grid<bool>, area: &Area, ball: f32) -> Grid<bool> {
    /// How deep it sinks, in cells.
    const DEEPEST: f32 = 12.0;
    /// The filling of a hole is deeper than this, in cells.
    const SHALLOW: f32 = 2.0;
    let radius = ball / body.pitch;
    let depth = distance_squared(&map(&grow(body, radius), |cell| !cell));
    let is_below = |i: usize, sunk: f32| !body.cells[i] && depth.cells[i] as f32 > (radius + sunk).powi(2);
    let is_filled = |i: usize| {
        let strength = area.strength(body.center_at(i));
        strength > 0.0 && is_below(i, DEEPEST * (1.0 - 3.0 * strength).max(0.0))
    };
    let is_in_the_middle =
        |i: usize| body.center_at(i).distance(area.center) < area.radius / 4.0 + body.pitch;
    let cells = (0..body.cells.len()).into_par_iter();
    if !cells.clone().any(|i| is_below(i, SHALLOW) && is_in_the_middle(i)) {
        return body.clone();
    }
    body.with_cells(cells.map(|i| body.cells[i] || is_filled(i)).collect())
}

/// Whether a part of the surface lies in an area.
fn holds_surface(body: &Body, at: Spot, radius: f32) -> bool {
    let area = Area::new(at, radius);
    let cells = cut_out(&body.cells, area.bounds().min, area.bounds().max, 1);
    let inside = (0..cells.cells.len()).filter(|&i| area.strength(cells.center_at(i)) > 0.0);
    let set = inside.map(|i| cells.cells[i]);
    set.clone().any(|cell| cell) && set.clone().any(|cell| !cell)
}

/// Takes off the thin part nearest to a place, and what hangs on it alone.
fn remove(body: &mut Body, at: Vec3) -> bool {
    let Some(part) = thin_part_near(&body.cells, at) else { return false };
    let mut rest = body.clone();
    take_off(&mut rest, &part);
    // What makes up half of a thin figure is the figure itself.
    if 2 * rest.cells.count() < body.cells.count() {
        return false;
    }
    *body = rest;
    true
}

/// Takes some cells off a body, and what hangs on them alone. They can lie in a larger or smaller grid with the same
/// cells.
pub(crate) fn take_off(body: &mut Body, part: &Grid<bool>) {
    let mut rest = body.cells.clone();
    for (whole, own) in common_rows(&rest, part) {
        rest.cells[whole].iter_mut().zip(&part.cells[own]).for_each(|(cell, &is_gone)| *cell &= !is_gone);
    }
    keep_largest(&mut rest);
    body.changed.resize(rest.cells.len(), false);
    let cells = body.cells.cells.iter().zip(&rest.cells);
    body.changed.iter_mut().zip(cells).for_each(|(changed, (before, after))| *changed |= before != after);
    body.cells = rest;
}

/// Takes off everything below a height above the lowest place of the body. `up` points up. Without it, the height counts
/// from the floor on which the raw model stood.
fn cut_flat(body: &mut Body, height: f32, up: Option<Vec3>) -> bool {
    body.changed.resize(body.cells.cells.len(), false);
    let cells = &body.cells;
    let floor = up.map_or(0.0, |up| lowest(cells, up.normalize_or(Vec3::Z)));
    let up = up.map_or(Vec3::Z, |up| up.normalize_or(Vec3::Z));
    let is_below = |i: usize| cells.center_at(i).dot(up) < floor + height;
    let below: Vec<bool> =
        (0..cells.cells.len()).into_par_iter().map(|i| cells.cells[i] && is_below(i)).collect();
    let is_changed = below.contains(&true);
    body.changed.iter_mut().zip(&below).for_each(|(changed, below)| *changed |= below);
    body.cells.cells.iter_mut().zip(&below).for_each(|(cell, below)| *cell &= !below);
    is_changed
}

/// The lowest place of a body in a direction that points up.
fn lowest(cells: &Grid<bool>, up: Vec3) -> f32 {
    let set = (0..cells.cells.len()).into_par_iter().filter(|&i| cells.cells[i]);
    let middle = set.map(|i| cells.center_at(i).dot(up)).reduce(|| f32::INFINITY, f32::min);
    middle - cells.pitch / 2.0
}

#[cfg(test)]
mod tests {
    use miniaturist_geometry::{
        glam::{UVec3, Vec3Swizzles, vec2, vec3},
        voxel::{Neighbors, parts},
    };
    use proptest::prelude::*;

    use super::*;

    /// The figure's height in mm: a cell is 1 mm wide.
    const HEIGHT: f32 = 100.0;

    /// Applies the last of some repairs that work everywhere in their area.
    fn apply(body: &mut Body, repairs: &[Repair], height_mm: f32) -> bool {
        super::apply(body, repairs, height_mm, &Strengths::default())
    }

    /// A body in cells of a hundredth of its height, with four empty ones around it.
    fn body(is_inside: impl Fn(Vec3) -> bool) -> Body {
        let mut cells = Grid::filled(UVec3::new(108, 68, 108), vec3(-0.54, -0.34, -0.04), 0.01, false);
        let within = |p: Vec3| p.x.abs() < 0.5 && p.y.abs() < 0.3 && (0.0..1.0).contains(&p.z);
        let places = (0..cells.cells.len()).map(|i| cells.center_at(i));
        cells.cells = places.map(|p| within(p) && is_inside(p)).collect();
        Body { cells, changed: Vec::new(), notes: Vec::new() }
    }

    /// A table: a thick plate on two round legs, half of the figure's height apart.
    fn table(radius: f32) -> Body {
        body(|p| p.z > 0.7 || p.xy().distance(vec2(p.x.signum() * 0.25, 0.0)) < radius)
    }

    fn spot(x: f32, y: f32, z: f32) -> Spot {
        Spot { x, y, z }
    }

    /// The middles of the cells for which something is true.
    fn places(body: &Body, is_wanted: impl Fn(usize) -> bool) -> Vec<Vec3> {
        let cells = &body.cells;
        (0..cells.cells.len()).filter(|&i| is_wanted(i)).map(|i| cells.center_at(i)).collect()
    }

    /// Number of set cells in the layer at a height.
    fn section(body: &Body, height: f32) -> usize {
        places(body, |i| body.cells.cells[i]).iter().filter(|p| (p.z - height).abs() < 0.0051).count()
    }

    /// Whether the same cells are set outside of a ball.
    fn same_outside(before: &Body, after: &Body, center: Vec3, radius: f32) -> bool {
        let of = |body: &Body| {
            let set = places(body, |i| body.cells.cells[i]);
            set.into_iter().filter(|p| p.distance(center) > radius).collect::<Vec<_>>()
        };
        of(before) == of(after)
    }

    #[test]
    fn takes_off_a_spike_down_to_its_root() {
        let ball = |p: Vec3| p.distance(vec3(-0.2, 0.0, 0.5)) - 0.25;
        let spike = |p: Vec3| p.x > -0.2 && p.yz().distance(vec2(0.0, 0.5)) < 0.15 * (0.35 - p.x);
        let mut figure = body(|p| ball(p) < 0.0 || spike(p));
        assert!(apply(&mut figure, &[Repair::Remove { at: spot(0.3, 0.02, 0.5) }], HEIGHT));
        let farthest =
            places(&figure, |i| figure.cells.cells[i]).into_iter().map(ball).fold(f32::MIN, f32::max);
        assert!(farthest < 0.02, "a stump of {farthest} is left");
        let deepest =
            places(&figure, |i| !figure.cells.cells[i]).into_iter().map(ball).fold(f32::MAX, f32::min);
        assert!(deepest > -0.01, "the ball itself was damaged");
    }

    #[test]
    fn removes_only_what_is_close_and_thin() {
        let mut figure = table(0.05);
        let before = figure.clone();
        // In the plate, at its edge and far away from both legs.
        for at in [spot(0.0, 0.0, 0.85), spot(0.0, 0.3, 1.0), spot(0.0, 0.3, 0.3)] {
            assert!(!apply(&mut figure, &[Repair::Remove { at }], HEIGHT), "{at:?}");
        }
        assert!(same_outside(&before, &figure, Vec3::ZERO, 0.0) && figure.changed.is_empty());
    }

    #[test]
    fn a_thin_rim_stays_when_the_bow_above_it_is_taken_off() {
        let rim = |p: Vec3| p.y.abs() < 0.02 && p.z < 0.6;
        let hinge =
            |p: Vec3| (vec2(p.x.abs(), p.z) - vec2(0.3, 0.62)).abs().max_element() < 0.06 && p.y.abs() < 0.06;
        let bow = |p: Vec3| p.x.abs() < 0.3 && p.yz().distance(vec2(0.0, 0.66)) < 0.02;
        let without_bow = body(|p| p.z < 0.5 || rim(p) || hinge(p));
        let mut figure = body(|p| p.z < 0.5 || rim(p) || hinge(p) || bow(p));
        assert!(apply(&mut figure, &[Repair::Remove { at: spot(0.0, 0.0, 0.66) }], HEIGHT));
        let differs = places(&figure, |i| figure.cells.cells[i] != without_bow.cells.cells[i]);
        assert!(differs.iter().all(|p| p.z > 0.6) && differs.len() < 200, "{} cells differ", differs.len());
    }

    #[test]
    fn takes_off_a_thick_strap() {
        // Two towers that also hang together at the bottom.
        let strap = |p: Vec3| p.x.abs() < 0.25 && p.yz().distance(vec2(0.0, 0.8)) < 0.07;
        let mut figure = body(|p| p.z < 0.2 || (p.x.abs() - 0.35).abs() < 0.13 || strap(p));
        assert!(apply(&mut figure, &[Repair::Remove { at: spot(0.0, 0.07, 0.8) }], HEIGHT));
        let left = places(&figure, |i| figure.cells.cells[i]);
        assert!(!left.iter().any(|p| p.x.abs() < 0.15 && p.z > 0.2), "the strap is still there");
        assert!([-0.35, 0.35].iter().all(|&x| left.iter().any(|p| p.distance(vec3(x, 0.0, 0.9)) < 0.01)));
    }

    #[test]
    fn takes_off_a_leg_with_its_foot() {
        let foot = |p: Vec3| p.xy().distance(vec2(0.25, 0.0)) < 0.1 && p.z < 0.15;
        let leg = |p: Vec3| p.xy().distance(vec2(p.x.signum() * 0.25, 0.0)) < 0.05;
        let mut figure = body(|p| p.z > 0.7 || leg(p) || foot(p));
        assert!(apply(&mut figure, &[Repair::Remove { at: spot(0.25, -0.05, 0.4) }], HEIGHT));
        let left = places(&figure, |i| figure.cells.cells[i]);
        assert!(!left.iter().any(|p| p.x > 0.0 && p.z < 0.65) && section(&figure, 0.005) > 50);
    }

    #[test]
    fn a_second_try_does_not_take_off_the_next_part() {
        let spike = |p: Vec3, x| p.xy().distance(vec2(x, 0.0)) < 0.03;
        let mut figure = body(|p| p.z < 0.7 || spike(p, 0.0) || spike(p, 0.2));
        let repairs = [Repair::Remove { at: spot(0.0, 0.03, 0.9) }; 2];
        assert!(apply(&mut figure, &repairs[..1], HEIGHT));
        assert_eq!(section(&figure, 0.905), section(&body(|p| spike(p, 0.2)), 0.905));
        assert!(!apply(&mut figure, &repairs, HEIGHT));
    }

    #[test]
    fn repairs_beside_the_figure_find_nothing() {
        let mut sheet = body(|p| p.y.abs() < 0.02);
        let before = sheet.clone();
        assert!(
            !apply(&mut sheet, &[Repair::Remove { at: spot(0.0, 0.0, 0.5) }], HEIGHT),
            "all of it is thin"
        );
        for at in [spot(0.0, 0.25, 0.5), spot(-90.0, 1e30, 0.5)] {
            for repair in [
                Repair::Remove { at },
                Repair::Thicken { at, radius: 0.1, by_mm: 1.0, below_mm: None },
                Repair::Smooth { at, radius: 0.1, strength: 1.0 },
                Repair::CloseHole { at, radius: 0.1 },
                Repair::CutFlat { height: 0.0, up: None },
            ] {
                assert!(!apply(&mut sheet, &[repair], HEIGHT), "{repair:?}");
            }
        }
        assert!(sheet.cells.cells == before.cells.cells && !sheet.changed.contains(&true));
    }

    #[test]
    fn a_leg_stays_when_a_splinter_is_taken_off_it() {
        let leg = |p: Vec3| p.xy().length() < 0.045;
        let splinter = |p: Vec3| p.x > 0.0 && p.yz().distance(vec2(0.0, 0.4)) < 0.02 && p.x < 0.2;
        let mut figure = body(|p| p.z > 0.7 || leg(p) || splinter(p));
        assert!(apply(&mut figure, &[Repair::Remove { at: spot(0.2, 0.0, 0.4) }], HEIGHT));
        let left = places(&figure, |i| figure.cells.cells[i]);
        assert!(!left.iter().any(|p| p.x > 0.06 && p.z < 0.7), "the splinter is still there");
        assert!(section(&figure, 0.005) > 50 && section(&figure, 0.405) > 50, "the leg is gone");
    }

    #[test]
    fn thickening_fades_out_and_stays_in_its_area() {
        let before = table(0.05);
        let mut figure = before.clone();
        let center = vec3(0.25, 0.0, 0.35);
        let repair = Repair::Thicken { at: spot(0.25, 0.0, 0.35), radius: 0.2, by_mm: 3.0, below_mm: None };
        assert!(apply(&mut figure, &[repair], HEIGHT));
        let radius = |height: f32| {
            let set = places(&figure, |i| figure.cells.cells[i]);
            let reach = set.iter().filter(|p| (p.z - height).abs() < 0.0051 && p.x > 0.0);
            reach.map(|p| p.xy().distance(vec2(0.25, 0.0))).fold(0.0, f32::max)
        };
        let radii = [0.355, 0.255, 0.205, 0.155].map(radius);
        assert!((radii[0] - 0.08).abs() < 0.01, "{radii:?}");
        assert!(radii.is_sorted_by(|a, b| a >= b) && radii[3] < 0.05, "{radii:?}");
        assert!(same_outside(&before, &figure, center, 0.2));
        assert!(!figure.changed.contains(&true));
    }

    #[test]
    fn only_the_strongest_thickening_counts() {
        let mut figure = table(0.05);
        let thicken =
            |z, by_mm| Repair::Thicken { at: spot(0.25, 0.0, z), radius: 0.2, by_mm, below_mm: None };
        let repairs = [thicken(0.35, 3.0), thicken(0.37, 3.0), thicken(0.35, 2.0), thicken(0.35, 5.0)];
        let sizes = [1, 2, 3, 4].map(|count| {
            assert!(apply(&mut figure, &repairs[..count], HEIGHT));
            section(&figure, 0.355)
        });
        assert!(sizes[0] == sizes[1] && sizes[1] == sizes[2] && sizes[2] < sizes[3], "{sizes:?}");
    }

    #[test]
    fn thickening_reaches_beyond_the_grid_but_not_below_the_floor() {
        let mut figure = table(0.05);
        for at in [spot(0.0, 0.0, 1.0), spot(0.25, 0.0, 0.0)] {
            assert!(apply(
                &mut figure,
                &[Repair::Thicken { at, radius: 0.2, by_mm: 5.0, below_mm: None }],
                50.0
            ));
        }
        assert_eq!(figure.changed.len(), figure.cells.cells.len());
        let heights = || places(&figure, |i| figure.cells.cells[i]).into_iter().map(|p| p.z);
        let (low, high) = (heights().fold(1.0, f32::min), heights().fold(0.0, f32::max));
        assert!((low - 0.005).abs() < 1e-3 && (high - 1.095).abs() < 0.011, "{low} to {high}");
    }

    #[test]
    fn closes_a_hole_and_nothing_else() {
        // A thick wall with a round hole and a groove next to it.
        let hole = |p: Vec3| p.xz().distance(vec2(0.0, 0.5)) < 0.06;
        let groove = |p: Vec3| (p.x - 0.3).abs() < 0.03 && p.y < 0.0;
        let before = body(|p| p.y.abs() < 0.1 && !hole(p) && !groove(p));
        let mut figure = before.clone();
        assert!(apply(&mut figure, &[Repair::CloseHole { at: spot(0.0, 0.0, 0.5), radius: 0.15 }], HEIGHT));
        let open = places(&figure, |i| !figure.cells.cells[i]);
        assert!(!open.iter().any(|&p| hole(p) && p.y.abs() < 0.07), "the hole is still open");
        assert!(same_outside(&before, &figure, vec3(0.0, 0.0, 0.5), 0.15));
        assert!(!apply(&mut figure, &[Repair::CloseHole { at: spot(-0.3, 0.1, 0.5), radius: 0.1 }], HEIGHT));
    }

    #[test]
    fn leaves_a_wide_dent_as_it_is() {
        let dent = |p: Vec3| p.distance(vec3(0.0, 0.37, 0.5)) < 0.3;
        let mut figure = body(|p| p.y.abs() < 0.1 && !dent(p));
        assert!(!apply(&mut figure, &[Repair::CloseHole { at: spot(0.0, 0.07, 0.5), radius: 0.2 }], HEIGHT));
    }

    #[test]
    fn cuts_flat_and_keeps_the_largest_part() {
        // Two towers of different width that only hang together at the bottom.
        let mut figure = body(|p| p.z < 0.05 || (p.x + 0.3).abs() < 0.15 || (p.x - 0.3).abs() < 0.1);
        assert!(apply(&mut figure, &[Repair::CutFlat { height: 0.1, up: None }], HEIGHT));
        let left = places(&figure, |i| figure.cells.cells[i]);
        assert!(left.iter().all(|p| p.z > 0.1 && p.x < 0.0), "something is left below or beside");
        assert!(left.len() > 100_000);
        assert!(!apply(&mut figure, &[Repair::CutFlat { height: 0.1, up: None }], HEIGHT));
    }

    #[test]
    fn smoothing_needs_a_surface() {
        let mut figure = table(0.05);
        let smooth = |at, strength| Repair::Smooth { at, radius: 0.1, strength };
        assert!(apply(&mut figure, &[smooth(spot(0.25, 0.0, 0.3), 1.0)], HEIGHT));
        for nothing in [smooth(spot(0.25, 0.0, 0.3), 0.0), smooth(spot(0.0, 0.0, 0.3), 1.0)] {
            assert!(!apply(&mut figure, &[nothing], HEIGHT));
        }
        assert!(figure.changed.is_empty());
    }

    /// Any repair that a recipe may hold.
    fn any_repair() -> impl Strategy<Value = Repair> {
        let at = (-0.5..0.5_f32, -0.3..0.3_f32, 0.0..1.0_f32).prop_map(|(x, y, z)| Spot { x, y, z });
        (0..5, at, 0.001..0.5_f32, 0.1..5.0_f32).prop_map(|(action, at, radius, by_mm)| match action {
            0 => Repair::Remove { at },
            1 => Repair::Thicken { at, radius, by_mm, below_mm: None },
            2 => Repair::Smooth { at, radius, strength: by_mm / 5.0 },
            3 => Repair::CloseHole { at, radius },
            _ => Repair::CutFlat { height: radius, up: None },
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        #[test]
        fn whatever_is_repaired_stays_one_solid_body(repairs in prop::collection::vec(any_repair(), 1..5)) {
            let hole = |p: Vec3| p.xy().length() < 0.06;
            let splinter = |p: Vec3| p.yz().distance(vec2(0.0, 0.4)) < 0.02 && p.x.abs() < 0.4;
            let leg = |p: Vec3| p.xy().distance(vec2(p.x.signum() * 0.25, 0.0)) < 0.05;
            let mut figure = body(|p| (p.z > 0.7 && !hole(p)) || leg(p) || splinter(p));
            for count in 1..=repairs.len() {
                apply(&mut figure, &repairs[..count], HEIGHT);
            }
            let cells = &figure.cells;
            let space = map(cells, |cell| !cell);
            prop_assert_eq!(parts(cells, Neighbors::All).sizes.len(), 1);
            prop_assert_eq!(parts(&space, Neighbors::Faces).sizes.len(), 1);
            let set = (0..cells.cells.len()).filter(|&i| cells.cells[i]).map(|i| cells.cell(i));
            let (low, high) = set.fold((cells.size, UVec3::ZERO), |(low, high), cell| (low.min(cell), high.max(cell)));
            prop_assert!(low.min_element() > 0 && (high + 1).cmplt(cells.size).all(), "{} to {}", low, high);
            prop_assert!([0, cells.cells.len()].contains(&figure.changed.len()));
        }
    }

    #[test]
    fn strength_fades_to_nothing_at_the_rim() {
        let area = Area { center: Vec3::ZERO, radius: 2.0 };
        let strengths = [0.0, 1.0, 1.5, 2.0, 9.0].map(|x| area.strength(Vec3::X * x));
        assert_eq!(strengths, [1.0, 1.0, 0.5, 0.0, 0.0]);
    }
}
