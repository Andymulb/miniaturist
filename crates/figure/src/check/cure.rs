//! Tries repairs out on the cells of the finished figure, so that only those are suggested that help.

use miniaturist_geometry::{Bounds, Grid, glam::Vec3};

use crate::{
    Cure, Repair, Stand,
    cells::cut_out,
    repair::Area,
    strengthen::{between, thin_in_cells},
    thicken::thicken,
    values::{THICKEST, WIDEST},
};

/// What a trial needs to know about the finished figure.
pub(super) struct Trial<'a> {
    pub cells: &'a Grid<bool>,
    /// Upper side of the base in mm. Repairs don't change what is below.
    pub base_top: f32,
    /// Height of the figure in mm.
    pub height: f32,
    /// How it stands, which leads to the spots of the recipe.
    pub stand: &'a Stand,
    /// Tells how much material the recipe already adds at a place, in mm.
    pub already: &'a (dyn Fn(Vec3) -> f32 + Sync),
    /// Whether the recipe has a repair that thickens only what is thinner than a wall in mm, with its middle within a
    /// distance in mm of a place.
    pub was_tried: &'a (dyn Fn(Vec3, f32, f32) -> bool + Sync),
}

impl Trial<'_> {
    /// The least thickening that cures a problem. Tries amounts in mm from `least` on, `area` gives the place for each.
    /// The amounts include what the recipe already adds there. `is_cured` gets the cells in and closely around `place`.
    pub fn thicken(
        &self,
        place: Bounds,
        least: f32,
        area: impl Fn(f32) -> Area,
        is_cured: impl Fn(&Grid<bool>) -> bool,
    ) -> Option<Cure> {
        const TRIES: u32 = 6;
        let (pitch, height) = (self.cells.pitch, self.stand.height_mm);
        let amounts = (0..TRIES).map(|step| least + step as f32 * pitch);
        amounts.take_while(|amount| amount + pitch <= THICKEST).find_map(|amount| {
            let mut area = area(amount);
            area.radius = area.radius.min(WIDEST * height);
            /// Whether something is thin depends on what is closer than this, in mm.
            const NEAR: f32 = 4.0;
            let before = self.around(place, &area, amount + NEAR)?;
            is_cured(&self.thicker(&before, |place| amount * area.strength(place))).then(|| {
                Cure::Repair(Repair::Thicken {
                    at: self.stand.spot_unturned(area.center),
                    radius: area.radius / height,
                    // The trial can be wrong by half a cell, and so can the check that comes after the repair.
                    by_mm: amount + pitch,
                    below_mm: None,
                })
            })
        })
    }

    /// The same, but only what is thinner than `below` mm gets thicker.
    pub fn strengthen(
        &self,
        place: Bounds,
        least: f32,
        mut area: Area,
        below: f32,
        is_cured: impl Fn(&Grid<bool>) -> bool,
    ) -> Option<Cure> {
        const TRIES: u32 = 12;
        let (pitch, height) = (self.cells.pitch, self.stand.height_mm);
        area.radius = area.radius.min(WIDEST * height);
        // As far as the soft end of the strengths depends on what is around it, and the most material on top.
        let before = self.around(place, &area, 2.0 * below + 6.0)?;
        let strengths = thin_in_cells(&before, below);
        let amounts = (0..TRIES).map(|step| least + step as f32 * pitch);
        let helps = |amount: &f32| {
            is_cured(&self.thicker(&before, |place| match amount * area.strength(place) {
                0.0 => 0.0,
                amount => amount * between(&strengths, place),
            }))
        };
        amounts.take_while(|amount| amount + pitch <= THICKEST).find(helps).map(|amount| {
            Cure::Repair(Repair::Thicken {
                at: self.stand.spot_unturned(area.center),
                radius: area.radius / height,
                by_mm: amount + pitch,
                below_mm: Some(below),
            })
        })
    }

    /// The cells in an area and `around` mm around it, but not farther away from `place`. `None` if that would take too much
    /// memory.
    fn around(&self, place: Bounds, area: &Area, around: f32) -> Option<Grid<bool>> {
        const MOST_CELLS: usize = 60_000_000;
        let changed = area.bounds();
        let (from, to) = (changed.min.max(place.min) - around, changed.max.min(place.max) + around);
        let room = (around / self.cells.pitch).ceil() as i32 + 1;
        Some(cut_out(self.cells, from, to, room)).filter(|cells| cells.cells.len() <= MOST_CELLS)
    }

    /// What some cells look like after thickening the figure in them. `amount` tells the material at a place in mm, with what
    /// is there already. The base stays as it is.
    fn thicker(&self, before: &Grid<bool>, amount: impl Fn(Vec3) -> f32 + Sync) -> Grid<bool> {
        let is_figure = |i: usize| before.cells[i] && before.center_at(i).z > self.base_top;
        let figure = before.with_cells((0..before.cells.len()).map(is_figure).collect());
        let more = |place| (amount(place) - (self.already)(place)).max(0.0);
        let mut after = thicken(&figure, more, self.base_top);
        after.cells.iter_mut().zip(&before.cells).for_each(|(cell, &before)| *cell |= before);
        after
    }
}
