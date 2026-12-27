//! Finds out from where a photo was taken.

use glam::Vec2;
use rayon::prelude::*;

use crate::{
    figure::Figure,
    fit::{Fit, Fitter, Hints, Part},
    look::Look,
    outline::Outline,
    search::{distinct, search},
};

/// The figure at three levels of detail, for the photo in three sizes.
pub struct Figures<'a> {
    pub whole: Figure<'a>,
    middle: Figure<'static>,
    small: Figure<'static>,
}

impl<'a> Figures<'a> {
    pub fn new(whole: Figure<'a>) -> Self {
        // Details smaller than about a pixel don't show.
        Self { middle: whole.coarser(100.0), small: whole.coarser(50.0), whole }
    }
}

/// Usual distance between the two outlines in pixels of the large picture, once the camera is right: about 0.3 mm on
/// a figure 70 mm high.
const SCATTER: f64 = 3.0;
/// Directions that are closer than this count as the same, in degrees.
const SAME: f64 = 6.0;

/// The poses that explain a photo best, the best first. They look from clearly different directions. Worthless if
/// `stopped` returns true.
pub fn locate(
    figures: &Figures,
    look: &Look,
    hints: &Hints,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Vec<Fit> {
    let (middle, small) = (look.smaller(3), look.smaller(9));
    let found = search(&figures.small, &small, &hints.enlarged(1.0 / 9.0), stopped);
    let whole =
        Fitter { figure: &figures.whole, look, hints: *hints, every: 3, scatter: SCATTER, without: None };
    let fitter = Fitter {
        figure: &figures.middle,
        look: &middle,
        hints: hints.enlarged(1.0 / 3.0),
        every: 2,
        scatter: SCATTER / 3.0,
        ..whole
    };
    let refine = |fits: Vec<Fit>, one: &(dyn Fn(&Fit) -> Fit + Sync)| {
        let mut fits: Vec<Fit> = fits.par_iter().map(|fit| if stopped() { *fit } else { one(fit) }).collect();
        fits.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        fits
    };
    // At first everything pulls, then less and less of what doesn't fit.
    let fits = refine(distinct(&found, 5.0, 20), &|fit| {
        let mut pose = fit.pose.enlarged(3.0);
        for scatter in [10.0, 7.0, 5.0, 3.5, 2.5] {
            pose = Fitter { scatter, ..fitter }.step(&pose).1;
        }
        fitter.improve(&pose, 2)
    });
    let fits = refine(distinct(&fits, SAME, 4), &|fit| fitter.improve(&fit.pose, 12));
    let fits = refine(distinct(&fits, SAME, 3), &|fit| without_worst_part(&fitter, fit));
    let fits = refine(distinct(&fits, SAME, 3), &|fit| {
        let without = fit.without.map(|part| Part { middle: part.middle * 3.0, radius: part.radius * 3.0 });
        let better = Fitter { without, ..whole }.improve(&fit.pose.enlarged(3.0), 20);
        // With and without a part left out, the new costs can't be compared.
        Fit { cost: fit.cost, ..better }
    });
    distinct(&fits, SAME, 3)
}

/// How much the cost of the rest has to fall before a part of the outline is left out. On figures without a fault, it
/// falls by up to 5, because one of about 20 parts always helps a little.
const CLEARLY: f64 = 8.0;

/// Fits the outline without the part that fits worst. A whole handle or tail that is wrong pulls the camera away until
/// everything is a little wrong. Without it, the rest fits clearly better. The cost is always that of the rest, so that
/// poses can be compared.
fn without_worst_part(fitter: &Fitter, fit: &Fit) -> Fit {
    let radius = 0.2 * fitter.look.side();
    let best = middles(&fitter.look.outline, 0.75 * radius)
        .into_par_iter()
        .map(|middle| Fitter { without: Some(Part { middle, radius }), ..*fitter }.improve(&fit.pose, 6))
        .min_by(|a, b| a.cost.total_cmp(&b.cost));
    let Some(best) = best else { return *fit };
    let before = Fitter { without: best.without, ..*fitter }.step(&fit.pose).0;
    if before - best.cost > CLEARLY { best } else { Fit { cost: best.cost, ..*fit } }
}

/// Places on an outline that are at least `apart` pixels away from each other, so that none is farther from all.
fn middles(outline: &Outline, apart: f32) -> Vec<Vec2> {
    let mut middles: Vec<Vec2> = Vec::new();
    for rim in &outline.rims {
        if middles.iter().all(|m| m.distance(rim.at) >= apart) {
            middles.push(rim.at);
        }
    }
    middles
}
