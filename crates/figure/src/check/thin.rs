//! Parts that are too thin to come out whole.

use miniaturist_geometry::{Bounds, Grid, glam::Vec3};
use rayon::prelude::*;

use super::{Finding, FindingKind, Severity, cure::Trial};
use crate::{
    Limits,
    cells::{middle, too_thin},
    repair::Area,
};

/// Finds the parts that are thinner than the wall of the print method, the largest first.
pub(super) fn thin_parts(cells: &Grid<bool>, trial: &Trial, limits: &Limits) -> Vec<Finding> {
    /// Volume in mm³ of the smallest part worth telling.
    const SPECK: f64 = 0.5;
    /// Length of the shortest one, as part of the figure's height.
    const SHORTEST: f32 = 0.02;
    let volume = |count: usize| count as f64 * f64::from(cells.pitch).powi(3);
    let length =
        |places: &[Vec3]| Bounds::of(places).map_or(0.0, |bounds| bounds.size().max_element() + cells.pitch);
    let thin = too_thin(cells, limits.wall);
    let mut places = vec![Vec::new(); thin.sizes.len()];
    for (i, &number) in thin.labels.cells.iter().enumerate() {
        if number > 0 {
            places[number as usize - 1].push(cells.center_at(i));
        }
    }
    places.retain(|places| volume(places.len()) >= SPECK && length(places) >= SHORTEST * trial.height);
    places.sort_by_key(|places| std::cmp::Reverse(places.len()));
    let above_base = |place: &Vec3| place.z > trial.base_top;
    let is_of_figure = |i: &usize| cells.cells[*i] && above_base(&cells.center_at(*i));
    let whole = (0..cells.cells.len()).into_par_iter().filter(is_of_figure).count();
    let finding = |places: &Vec<Vec3>| {
        let kind = FindingKind::ThinPart {
            length: length(places),
            volume: volume(places.len()),
            wanted: limits.wall,
        };
        let bounds = Bounds::of(places).expect("a part has cells");
        let center = bounds.center();
        let farthest = places.iter().map(|place| place.distance(center)).fold(0.0, f32::max);
        // How many of the places still lie in parts that are worth telling.
        let left = |cells: &Grid<bool>| {
            let thin = too_thin(cells, limits.wall);
            let part = |&place: &Vec3| thin.labels.cells[cells.index(cells.cell_at(place)?)].checked_sub(1);
            let is_told = |part: &u32| volume(thin.sizes[*part as usize]) >= SPECK;
            places.iter().filter_map(part).filter(is_told).count()
        };
        // Another part beside this one gets a repair of its own.
        let is_strong = |cells: &Grid<bool>| volume(left(cells)) < SPECK;
        let already = || places.iter().map(|&place| (trial.already)(place));
        let suggestion = if (trial.was_tried)(center, farthest + limits.wall, limits.wall) {
            // Only what is thin there got thicker, and that wasn't enough. So now everything close by does, but not on
            // top of the most that was added anywhere: that would leave a lump beside it.
            let area = Area { center, radius: farthest + 2.0 * limits.wall };
            let least = already().fold(f32::INFINITY, f32::min) + cells.pitch;
            trial.thicken(bounds, least, |_| area.clone(), is_strong)
        } else {
            // The whole part gets the full amount.
            let area = Area { center, radius: 2.0 * farthest + 1.0 };
            let least = already().fold(0.0, f32::max) + cells.pitch;
            let of_thin = trial.strengthen(bounds, least, area.clone(), limits.wall, is_strong);
            of_thin.or_else(|| trial.thicken(bounds, least, |_| area.clone(), |cells| left(cells) == 0))
        };
        // An ear may break. If the figure itself is that thin, nothing of it is left.
        let is_the_figure = 2 * places.iter().filter(|place| above_base(place)).count() > whole;
        let severity = if is_the_figure { Severity::Fails } else { Severity::Warning };
        Finding { kind, severity, at: middle(places), suggestion }
    };
    places.par_iter().map(finding).collect()
}
