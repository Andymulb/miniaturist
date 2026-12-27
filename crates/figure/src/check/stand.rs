//! What is wrong with the way a figure stands on its base, and with the name beside it.

use miniaturist_geometry::glam::Vec2;

use super::{Cure, Finding, FindingKind, Part, Severity};
use crate::{
    FootState, Recipe, Standing,
    base::{Beside, Layout},
};

/// Finds it in numbers that are there before figure and base are joined. Of each kind, there is one finding at the worst
/// place. `is_lost` tells that the app didn't find a way to set the figure on its feet.
pub(crate) fn how_it_stands(
    standing: &Standing,
    layout: &Layout,
    beside: &Beside,
    recipe: &Recipe,
    is_lost: bool,
) -> Vec<Finding> {
    /// The base is a little softer than the numbers: less doesn't show, in mm.
    const LEAST_BESIDE: f32 = 0.5;
    let mut findings = Vec::new();
    let mut fails = |kind, at, cure| {
        let suggestion = Some(Cure::Fit(cure));
        findings.push(Finding { suggestion, ..Finding::new(kind, Severity::Fails, at) });
    };
    let feet = |state| standing.feet.iter().filter(move |foot| foot.state == state);
    let hanging = feet(FootState::Hangs);
    if let Some(highest) = hanging.clone().max_by(|a, b| a.gap.total_cmp(&b.gap)) {
        let kind = FindingKind::FootHangs { feet: hanging.count(), gap: highest.gap };
        fails(kind, highest.at, Part::Stand);
    }
    let reaches_over = |over: &&f32| **over > LEAST_BESIDE;
    let over = beside.feet.iter().copied().fold(beside.underside, f32::max);
    if over > LEAST_BESIDE {
        let feet = beside.feet.iter().filter(reaches_over).count();
        fails(FindingKind::BesideBase { feet, over }, beside.at, Part::Base);
    }
    if let Some(name) = &standing.name {
        // Nobody can fit what is automatic already. Then it is the base that has no room for it.
        let part = if recipe.base.has_automatic_name() { Part::Base } else { Part::Name };
        let on_top = |at: Vec2| at.extend(layout.top);
        if name.is_over() {
            fails(FindingKind::NameOverEdge { over: name.over }, on_top(layout.over_edge), part);
        }
        if name.is_covered {
            fails(FindingKind::NameCovered, on_top(layout.covered), part);
        }
    }
    let has_few = || !standing.is_flat && standing.feet.len() >= 3 && feet(FootState::Stands).count() < 3;
    if is_lost || recipe.placement.is_automatic() && has_few() {
        // Without a foot, it is about the whole figure.
        let at = standing.feet.first().map_or(layout.shift, |foot| foot.at);
        findings.push(Finding::new(FindingKind::NotOnFeet, Severity::Warning, at));
    }
    findings
}
