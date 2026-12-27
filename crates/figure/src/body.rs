//! Turns an open shell into a solid body.

use miniaturist_geometry::{
    Bounds, Grid, Mesh,
    glam::Vec3,
    voxel::{
        Neighbors, Parts, blur, distance_squared, enclosed, fill_holes, keep_largest, parts, surface_cells,
    },
};
use rayon::prelude::*;

use crate::{
    FigureError, Note, Spot,
    cells::{cut_out, grow, middle, minus, shrink},
    surface::REACH,
};

/// Cells along the longest side of the figure.
pub(crate) const CELLS: f32 = 480.0;

/// Empty cells around the figure.
const MARGIN: u32 = 4;

/// A solid body in cells, in the units of [`crate::place::Placed`]: the figure's height is 1.
#[derive(Clone)]
pub(crate) struct Body {
    pub cells: Grid<bool>,
    /// Cells where a repair left the raw model. The surface isn't pulled back onto it there. Empty before any repair.
    pub changed: Vec<bool>,
    /// Volumes in them are those of a figure of height 1.
    pub notes: Vec<Note>,
}

impl Body {
    /// Tells how many cells a place is away from the nearest changed one. Infinite if it is far away.
    pub fn distance_to_changes(&self) -> impl Fn(Vec3) -> f32 + Sync {
        // Only around the changes, because working out the distances takes long for the whole grid.
        let distances = Some(&self.changed).filter(|changed| !changed.is_empty()).and_then(|changed| {
            let changed = self.cells.with_cells(changed.clone());
            let bounds = Bounds::of(&changed.centers(|cell| cell))?;
            let reach = 6.0 * self.cells.pitch;
            Some(distance_squared(&cut_out(&changed, bounds.min - reach, bounds.max + reach, 0)))
        });
        move |place| {
            let distances = distances.as_ref();
            let distance = distances.and_then(|grid| Some(grid.cells[grid.index(grid.cell_at(place)?)]));
            distance.map_or(f32::INFINITY, |distance| (distance as f32).sqrt())
        }
    }
}

/// Turns the open shell of a placed model into a solid body.
pub(crate) fn close(placed: &Mesh) -> Result<Body, FigureError> {
    let nothing = || FigureError::Model("it holds no surface".into());
    let longest = placed.bounds().ok_or_else(nothing)?.size().max_element();
    let shell = surface_cells(placed, longest / CELLS, MARGIN)
        .map_err(|error| FigureError::Model(error.to_string()))?;

    // Gaps of up to 4 cells don't count as openings.
    let mut wide = grow(&shell, 2.0);
    fill_holes(&mut wide);
    let mut solid = shrink(&wide, 2.0);
    let closed_by_itself = solid.volume();
    // Large holes and a missing underside: inside is what most rays leave through an odd number of surfaces. Counted in
    // cells and not in triangles, because the skin of raw models is double in places. A ray that grazes the shell can be
    // wrong, so the cells around have a say.
    let share = blur(&enclosed(&shell), 1.5);
    add_inside(&mut solid, &shell, &share);
    fill_holes(&mut solid);
    let volume = solid.volume();
    keep_largest(&mut solid);

    let mut notes: Vec<Note> = made_up(&solid, &shell).into_iter().collect();
    let filled = volume - closed_by_itself;
    // Even more is the inside of the body itself, not a cavity.
    if (0.001..0.2).contains(&(filled / volume)) {
        notes.push(Note::FilledCavities { volume: filled });
    }
    Ok(Body { cells: solid, changed: Vec::new(), notes })
}

/// Tells how much of a body's surface is made up, because its shell is too far away to be followed. `None` if that's
/// hardly anything.
fn made_up(body: &Grid<bool>, shell: &Grid<bool>) -> Option<Note> {
    /// Smallest share of the surface worth telling.
    const LEAST: f32 = 0.01;
    let surface = minus(body, &shrink(body, 1.0));
    let made_up = minus(&surface, &grow(shell, REACH));
    let share = made_up.count() as f32 / surface.count() as f32;
    if share < LEAST {
        return None;
    }
    let Parts { labels, sizes } = parts(&made_up, Neighbors::All);
    let largest = (1..).zip(&sizes).max_by_key(|(_, size)| **size)?.0;
    let places = labels.centers(|label| label == largest);
    Some(Note::MadeUp { share, at: Spot::from_mm(middle(&places), 1.0) })
}

/// Fills the spaces within a shell that most rays call inside.
///
/// The hollow of a thin ear looks like one, because the front and the back of the ear are one surface in cells. But the
/// rays are never sure there, while somewhere in a real inside more than three quarters of them agree. Only the largest
/// space counts in any case. It is the inside of the body, which can be as flat and open as an ear.
fn add_inside(solid: &mut Grid<bool>, shell: &Grid<bool>, share: &Grid<f32>) {
    let is_inside = share.cells.par_iter().zip(&shell.cells).map(|(&share, shell)| share > 0.5 && !shell);
    let Parts { labels, sizes } = parts(&shell.with_cells(is_inside.collect()), Neighbors::Faces);
    let largest = sizes.iter().max();
    let mut is_real: Vec<bool> = sizes.iter().map(|size| Some(size) == largest).collect();
    // Label 0 means outside.
    is_real.insert(0, false);
    for (&space, &share) in labels.cells.iter().zip(&share.cells) {
        is_real[space as usize] |= space > 0 && share > 0.75;
    }
    solid.cells.par_iter_mut().zip(&labels.cells).for_each(|(cell, &space)| *cell |= is_real[space as usize]);
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use miniaturist_geometry::{
        glam::{Vec2, Vec3Swizzles, vec2, vec3},
        solid::difference,
    };

    use super::*;
    use crate::shapes::{LEGS, animal, ball, block, damaged, ellipsoid, raw, rod, sitting, without};

    fn is_solid(body: &Body, place: Vec3) -> bool {
        body.cells.cells[body.cells.index(body.cells.cell_at(place).unwrap())]
    }

    #[test]
    fn fills_an_animal_with_holes_but_not_the_space_between_its_legs() {
        // A leg has no sole, another one a slit on both sides, and there is a hole of 16 mm in the flank. Inside, there is
        // another shell with a hole.
        let solid = animal(4.0);
        let is_missing = |p: Vec3| {
            let is_slit = (p.x - LEGS[3].x).abs() < 1.5 && p.y > 2.0 && (3.0..28.0).contains(&p.z);
            (p.z < 0.3 && p.xy().distance(LEGS[1]) < 5.0)
                || is_slit
                || p.distance(vec3(0.0, 15.0, 55.0)) < 8.0
        };
        let mut model = without(&raw(&solid), is_missing);
        model.append(&without(&raw(&ball(Vec3::Z * 55.0, 5.0)), |p| p.z > 58.0));
        let body = close(&model).unwrap();
        assert!(is_solid(&body, Vec3::Z * 55.0));
        for leg in [LEGS[1], LEGS[3]] {
            assert!([1.0, 10.0, 30.0].iter().all(|&height| is_solid(&body, leg.extend(height))), "{leg}");
        }
        // Between the feet, in the corner below the haunch, and under the belly behind the bump.
        for open in [vec3(-22.0, 0.0, 5.0), vec3(-20.8, 0.3, 21.0), vec3(11.0, 0.0, 37.0)] {
            assert!(!is_solid(&body, open), "{open}");
        }
        let volume = body.cells.volume() / solid.volume();
        assert!((1.0..1.04).contains(&volume), "{volume}");
        let [Note::MadeUp { share, at }] = body.notes[..] else { panic!("{:?}", body.notes) };
        assert!((0.01..0.04).contains(&share), "{share} of the surface");
        assert!(
            at.to_mm(1.0).distance(vec3(0.0, 15.0, 55.0)) < 3.0,
            "{at:?} instead of the hole in the flank"
        );
    }

    #[test]
    fn fills_a_horn_without_a_tip() {
        // The skin of the back separates it from the inside of the body.
        let horn = without(&raw(&rod(Vec2::ZERO, [60.0, 90.0], 3.0)), |p| p.z > 89.5);
        let mut model = raw(&animal(4.0));
        model.append(&horn);
        let body = close(&model).unwrap();
        assert!([72.0, 80.0, 88.0].iter().all(|&height| is_solid(&body, Vec3::Z * height)));
        let [Note::FilledCavities { volume }] = body.notes[..] else { panic!("{:?}", body.notes) };
        let exact = PI * 3.0 * 3.0 * 20.0;
        assert!((0.8..1.0).contains(&(volume / exact)), "{volume} mm³ of {exact}");
    }

    #[test]
    fn a_cup_stays_open() {
        let cup =
            difference(&rod(Vec2::ZERO, [0.0, 50.0], 20.0), &rod(Vec2::ZERO, [8.0, 51.0], 17.0)).unwrap();
        // Its bottom is arched.
        let cup = difference(&cup, &ellipsoid(Vec3::ZERO, vec3(16.0, 16.0, 5.0))).unwrap();
        let body = close(&raw(&cup)).unwrap();
        for open in [vec3(0.0, 0.0, 10.0), vec3(-15.0, 0.0, 10.0), vec3(0.0, 0.0, 30.0), Vec3::Z * 3.0] {
            assert!(!is_solid(&body, open), "{open}");
        }
        assert_eq!(body.notes, []);
    }

    #[test]
    fn a_thin_ear_stays_hollow() {
        let middle = vec3(30.0, 0.0, 104.5);
        let [outer, inner] = [vec3(4.0, 5.0, 8.0), vec3(3.6, 4.6, 7.6)].map(|radii| ellipsoid(middle, radii));
        let front = block(middle + vec3(0.6, -9.0, -9.0), middle + 9.0);
        let mut model = raw(&animal(4.0));
        model.append(&difference(&difference(&outer, &inner).unwrap(), &front).unwrap());
        let cells = close(&model).unwrap().cells;
        let is_in_hollow = |&cell: &usize| {
            let way = cells.center_at(cell) - middle;
            way.x < 0.0 && (way / vec3(2.6, 3.6, 6.6)).length() < 1.0
        };
        let filled = (0..cells.cells.len()).filter(|&cell| cells.cells[cell]).filter(is_in_hollow).count();
        assert_eq!(filled, 0);
    }

    #[test]
    fn makes_up_a_flat_underside() {
        let flat = ellipsoid(Vec3::ZERO, vec3(60.0, 30.0, 6.0));
        for (solid, floor) in [(sitting(), 4.0), (flat, 0.0)] {
            // Many rays graze the fur, and some go through holes or meet splinters. No pit must be left of that.
            let mut furry = raw(&solid);
            let fur = |p: Vec3| 0.5 * vec3((3.0 * p.y).sin(), (3.0 * p.z).sin(), (3.0 * p.x).sin());
            furry.positions.iter_mut().for_each(|point| *point += fur(*point));
            let body = close(&damaged(&without(&furry, |place| place.z < floor))).unwrap();
            for place in (0..25 * 13).map(|i| vec2((i % 25 - 12) as f32, (i / 25 - 6) as f32)) {
                let is_solid = |above: f32| is_solid(&body, place.extend(floor + above));
                assert!(is_solid(0.6) && !is_solid(-0.6), "{place}");
            }
            assert_eq!(parts(&body.cells, Neighbors::Faces).sizes.len(), 1);
            let [Note::MadeUp { share, at }] = body.notes[..] else { panic!("{:?}", body.notes) };
            assert!((0.05..0.5).contains(&share), "{share} of the surface");
            assert!(at.to_mm(1.0).distance(Vec3::Z * floor) < 2.0, "{at:?} instead of the underside");
        }
    }

    #[test]
    fn a_narrow_crack_does_not_matter() {
        let solid = ellipsoid(Vec3::ZERO, vec3(50.0, 10.0, 10.0));
        let cracked = without(&raw(&solid), |place| (place.x - 10.0).abs() < 0.2);
        for shell in [&solid, &cracked] {
            let body = close(shell).unwrap();
            // The cells that the surface goes through are part of the body and reach half a cell further on average.
            let volume = body.cells.volume() / solid.volume();
            assert!((1.0..1.04).contains(&volume), "{volume}");
            assert_eq!(body.notes, []);
        }
    }

    #[test]
    fn refuses_an_empty_model() {
        assert!(matches!(close(&Mesh::default()), Err(FigureError::Model(_))));
    }
}
