//! From a request to repair something to a repair in the recipe.

use std::slice;

use miniaturist_figure::{Cure, Finding, NameFit, Part, Recipe, Repair, Stand, THICKEST, WIDEST};
use miniaturist_geometry::glam::Vec3;

use crate::{
    Answer, Caller, Engine, Picture,
    changes::needed,
    desk::{changed, is_meant},
    disk::fingerprint,
    facts::{self, Repaired},
    finished::{Finished, Known},
    next::advice,
    operations::{Place, RepairAction, RepairFigure},
    pictures::{Side, View},
    refused::{Refusal, Refused},
    words::{self, place},
    work::Work,
};

/// What a request to repair something comes down to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Planned {
    /// Parts that the app sets by itself again.
    pub parts: Vec<Part>,
    /// Another place, direction or size for the name.
    pub name: Option<NameFit>,
    pub repairs: Vec<Repair>,
}

impl Planned {
    /// Adds what helps against a problem, unless it is there already.
    pub fn add(&mut self, cure: Cure) {
        match cure {
            Cure::Repair(repair) => self.repairs.push(repair),
            Cure::Fit(part) => {
                self.parts.push(part);
                self.parts.sort_unstable();
                self.parts.dedup();
            }
            Cure::FitName(name) => self.name = Some(name),
        }
    }

    pub fn count(&self) -> usize {
        self.parts().count() + self.repairs.len()
    }

    /// Every part that fits afterwards.
    pub fn parts(&self) -> impl Iterator<Item = Part> {
        self.parts.iter().copied().chain(self.name.map(|_| Part::Name))
    }

    pub fn carry_out(&self, recipe: &mut Recipe) {
        self.parts.iter().for_each(|&part| recipe.fit(part));
        self.name.into_iter().for_each(|name| Cure::FitName(name).apply(recipe));
        if self.repairs.iter().any(|repair| matches!(repair, Repair::CutFlat { .. })) {
            // The figure stands on its cut from now on, so that holds how it was tipped.
            (recipe.placement.tip_lengthwise, recipe.placement.tip_sideways) = (0.0, 0.0);
        }
        recipe.repairs.extend(&self.repairs);
    }

    /// What was done, for the history.
    fn told(&self, stand: &Stand, later: usize) -> String {
        let count = self.repairs.len();
        let repaired = match self.repairs.as_slice() {
            [] => None,
            [repair] => Some(words::repair(repair, stand, true)),
            _ if self.parts().next().is_some() => Some(format!("carried out {count} repairs")),
            _ if later == 0 => {
                Some(format!("carried out all {count} repairs that the print check suggested"))
            }
            _ => Some(format!(
                "carried out {count} repairs: the {} suggested and {later} that showed up afterwards",
                count - later
            )),
        };
        let parts = self.parts().map(|part| words::fitted(part, true).to_owned());
        parts.chain(repaired).collect::<Vec<_>>().join(", ")
    }
}

impl Engine {
    pub(crate) fn repair(&self, input: &RepairFigure, by: &Caller, work: &Work) -> Result<Answer, Refused> {
        let id = &input.project;
        work.belongs_to(id);
        let desk = self.desk(id);
        let my_turn = self.turn(&desk, work)?;
        let before = self.finished(id, &desk, work)?;
        is_meant(input.figure.as_deref(), None, &before.known.slot)?;
        let planned = plan(input, &before)?;
        let is_for_all = input.action == RepairAction::Fix && input.problem.is_none();
        let done = self.try_out(&planned, is_for_all, id, &before, &desk, work)?;
        let stand = &before.figure.stand;
        let later = done.count().saturating_sub(planned.count());
        let beside = input.at.and_then(|at| words::beside(at.into(), &before.figure));
        if done == Planned::default() {
            let why =
                planned.repairs.first().map(|repair| words::no_effect(repair, stand)).unwrap_or_default();
            let why = format!("Nothing changed: {why}.");
            return Err(Refusal::NoEffect.because(words::lines([why, beside.unwrap_or_default()])));
        }
        let what = done.told(stand, later);
        let count = done.count();
        let repairs = done.clone();
        let told = self.change(id, by, work, |project, state| {
            if !self.slot(id, project).has_same_figure(&before.known.slot) {
                return Err(changed());
            }
            repairs.carry_out(&mut state.recipe);
            Ok(what)
        })?;
        drop(my_turn);
        let told = words::lines([told, beside.unwrap_or_default()]);
        let mut answer = self.outcome(id, work, &told, |after| {
            after.map(|after| picture(&done, &before, after)).into_iter().collect()
        })?;
        answer.data["repaired"] = facts::data(Repaired { count, later });
        Ok(answer)
    }
}

/// The repaired place before and after, or the whole figure if more than one place changed.
fn picture(done: &Planned, before: &Finished, after: &Finished) -> Result<Picture, Refused> {
    let mut view = View::of(&after.figure.finished)?;
    let stand = &after.figure.stand;
    let place = match done.repairs[..] {
        _ if done.parts().next().is_some() => None,
        [Repair::Remove { at }] => Some((at, stand.height_mm / 6.0)),
        [
            Repair::Thicken { at, radius, .. }
            | Repair::Smooth { at, radius, .. }
            | Repair::CloseHole { at, radius },
        ] => Some((at, 1.5 * radius * stand.height_mm)),
        _ => None,
    };
    let (sides, name) = match place {
        Some((at, radius_mm)) => {
            let at = stand.place(at);
            view.close_up = Some(Place { at: at.into(), radius_mm });
            (vec![Side::new(Side::facing(at, view.bounds), 10.0, "")], "the repaired place")
        }
        None => ([30.0, 210.0].map(Side::around).to_vec(), "the repaired figure"),
    };
    let file = format!("repair-{}", fingerprint(format!("{done:?}")));
    after.known.slot.picture(&file, name, view.with_before(&before.figure.finished, &sides))
}

/// Turns the request into repairs. Places on the finished figure become spots relative to its height.
fn plan(input: &RepairFigure, before: &Finished) -> Result<Planned, Refused> {
    let stand = &before.figure.stand;
    let height = stand.height_mm;
    let problem = input.problem.as_deref().map(|id| find(id, &before.known)).transpose()?;
    let at = || match (problem, input.at) {
        (Some(problem), _) => Ok(stand.spot(problem.at)),
        (None, Some(at)) => on_figure(at.into(), before).map(|at| stand.spot(at)),
        (None, None) => {
            Err(Refused::from("Say where: name a problem from check_print, or a place with at: [x, y, z]."))
        }
    };
    // These two work on the surface. A place that somebody has read off a picture is often a little beside it.
    let on_surface = || match problem {
        Some(_) => at(),
        None => at().map(|at| stand.spot(before.figure.nearest(stand.place(at)))),
    };
    let radius = || Ok::<_, Refused>(needed("radius_mm", input.radius_mm, 0.5, WIDEST * height)? / height);
    let amount = |least, most| needed("amount_mm", input.amount_mm, least, most);
    let repair = match input.action {
        RepairAction::Fix => {
            let problems = &before.known.facts.report.findings;
            let problems = problem.map_or(problems.as_slice(), slice::from_ref);
            let mut planned = Planned::default();
            problems.iter().filter_map(|problem| problem.suggestion).for_each(|cure| planned.add(cure));
            return match (problems.len(), planned.count()) {
                (0, _) => Err("The print check found nothing to repair.".into()),
                (_, 0) => {
                    let advice = advice(&before.project, Some(&before.known));
                    Err(format!("The app has no ready repair for this.\n{advice}").into())
                }
                _ => Ok(planned),
            };
        }
        RepairAction::Remove => Repair::Remove { at: at()? },
        RepairAction::Thicken => {
            let (at, radius, amount) = (on_surface()?, radius()?, amount(0.1, THICKEST)?);
            // Of several such repairs at one place, only the one that adds most counts.
            let there = before.figure.added_at(&before.project.state().recipe, at);
            Repair::Thicken { at, radius, by_mm: (there + amount).min(THICKEST), below_mm: None }
        }
        RepairAction::Smooth => {
            Repair::Smooth { at: on_surface()?, radius: radius()?, strength: input.strength.unwrap_or(0.5) }
        }
        RepairAction::CloseHole => Repair::CloseHole { at: at()?, radius: radius()? },
        RepairAction::CutFlat => {
            Repair::CutFlat { height: amount(0.1, height / 3.0)? / height, up: Some(stand.up().into()) }
        }
    };
    Ok(Planned { repairs: vec![repair], ..Planned::default() })
}

fn find<'a>(id: &str, known: &'a Known) -> Result<&'a Finding, Refused> {
    let problems = known.problems();
    problems.into_iter().find(|(other, _)| other == id).map(|(_, finding)| finding).ok_or_else(|| {
        Refusal::ProblemGone.because(format!(
            "The figure as it is now has no problem \"{id}\". The ids change with the figure, so call check_print \
             again and use the new ones."
        ))
    })
}

/// Refuses places far away from the figure.
pub(crate) fn on_figure(at: Vec3, finished: &Finished) -> Result<Vec3, Refused> {
    let bounds = finished.figure.finished.bounds().ok_or("The figure is empty.")?;
    let near = at.is_finite() && at.distance(at.clamp(bounds.min, bounds.max)) <= 5.0;
    near.then_some(at).ok_or_else(|| {
        format!(
            "{} is not on the figure, which reaches from {} to {} mm.",
            place(at),
            place(bounds.min),
            place(bounds.max)
        )
        .into()
    })
}
