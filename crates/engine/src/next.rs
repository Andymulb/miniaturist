//! What makes sense next. It is decided here for everybody: programs get it as a code, people and agents in a sentence.

use miniaturist_compare::{PhotoResult, Verdict};
use miniaturist_figure::{Cure, Finding, FindingKind, Note, Part, Severity, Up};
use schemars::JsonSchema;
use serde::Serialize;

use crate::{
    facts::{InPhoto, up_in_photos},
    finished::{Known, Photos},
    project::Project,
    words::word,
};

/// Something that makes sense next.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "next", rename_all = "snake_case")]
pub(crate) enum Next {
    /// The project has no 3D model yet, and there is no photo to make one from.
    AddModel,
    /// Make drafts of a 3D model from the photo.
    MakeDrafts,
    /// Choose the best of the drafts and finish it.
    ChooseDraft,
    /// The figure as it is now hasn't been made yet.
    MakeFigure,
    /// Another side of the raw model is up in the photo.
    TurnUp {
        /// The value for `change_settings(up)`.
        up: Up,
        /// The photo can also have been taken from straight above or below. Then the figure is right as it is.
        only_if_from_side: bool,
    },
    /// The figure leans so far that the wrong side may be up.
    LookHowItStands,
    /// Let the app set a part by itself again, because it spoils the print as somebody has set it by hand. `repair(fix)` does
    /// it.
    Fit { part: Part },
    /// The outline differs from a photo for sure.
    LookAtDifferences,
    /// The figure falls over.
    ChangeStand,
    /// A place spoils the print, and the app has no repair for it.
    LookAt {
        /// Id of the problem.
        problem: String,
    },
    /// Carry out everything that the print check suggests.
    Fix {
        /// False if the figure passed its check with warnings.
        must: bool,
        /// Look for legs, ears and tails that shouldn't be there first. The repair would only make them thicker.
        count_first: bool,
    },
    /// Give a photo a cut-out, because no subject was found in it.
    GiveCutOut {
        /// Id of the photo.
        photo: String,
    },
    /// The comparison didn't work, because the cut-out of a photo shows no subject.
    CorrectCutOut {
        /// Id of the photo.
        photo: String,
    },
    /// Compare the figure with the photo.
    Compare,
    /// The figure fits well from no side the photo that its 3D model was made from. So this draft may have a fault.
    ChooseAnotherDraft,
    /// The outline fits well from no side.
    CheckCutOut,
    /// The outline fits from several sides.
    AddPhoto,
    /// Count legs, ears and tails, then export.
    CountAndExport,
}

/// What makes sense next, then what comes next if a person leaves that as it is, and so on. Never empty. As long
/// as there is no 3D model, [`Engine::way_to_model`](crate::Engine::way_to_model) knows it.
pub(crate) fn next(project: &Project, known: Option<&Known>) -> Vec<Next> {
    let mut steps = match known {
        None => vec![Next::MakeFigure],
        Some(known) => all(project, known),
    };
    let last = steps.iter().position(|step| !step.can_be_left()).unwrap_or(steps.len());
    steps.truncate(last + 1);
    steps
}

/// Everything that is still to be done, in the order that makes sense.
fn all(project: &Project, known: &Known) -> Vec<Next> {
    let up_now = project.state().recipe.placement.up;
    let leans = known.facts.notes.iter().any(|note| matches!(note, Note::NotLevelled { .. }));
    // First whatever makes repairs useless: another side is up, or another model fits better.
    let turn = match up_in_photos(known, project) {
        Some(InPhoto { up, is_steep: false, .. }) if up != up_now => {
            Some(Next::TurnUp { up, only_if_from_side: false })
        }
        None | Some(InPhoto { is_steep: true, .. }) if leans => Some(Next::LookHowItStands),
        Some(InPhoto { up, is_steep: true, .. }) => Some(Next::TurnUp { up, only_if_from_side: true }),
        _ => None,
    };
    let differs = known.photo_results().any(|(_, photo)| photo.verdict == Verdict::Differs);
    let (print, photo) = (for_print(known), for_photo(project, known));
    let is_photo_first = known.facts.report.passed || photo == Some(Next::ChooseAnotherDraft);
    let (first, second) = if is_photo_first { (photo, print) } else { (print, photo) };
    let mut parts: Vec<Part> = known.facts.report.findings.iter().filter_map(part_to_fit).collect();
    parts.sort_unstable();
    parts.dedup();
    let fits = parts.into_iter().map(|part| Next::Fit { part });
    let others = [differs.then_some(Next::LookAtDifferences), first, second];
    let steps = turn.into_iter().chain(fits).chain(others.into_iter().flatten());
    steps.chain([Next::CountAndExport]).collect()
}

/// The part that has to become automatic again to cure a problem.
fn part_to_fit(finding: &Finding) -> Option<Part> {
    finding.suggestion.and_then(Cure::part)
}

fn for_print(known: &Known) -> Option<Next> {
    let mut problems = known.problems();
    problems.retain(|(_, finding)| part_to_fit(finding).is_none());
    let (problem, worst) = problems.first()?;
    let count_first = problems.iter().any(|(_, it)| matches!(it.kind, FindingKind::ThinPart { .. }));
    match worst {
        Finding { kind: FindingKind::Topples { .. }, .. } => Some(Next::ChangeStand),
        Finding { severity: Severity::Fails, suggestion: None, .. } => {
            Some(Next::LookAt { problem: problem.clone() })
        }
        Finding { severity: Severity::Fails, .. } => Some(Next::Fix { must: true, count_first }),
        _ => {
            let can_be_fixed = problems.iter().any(|(_, finding)| finding.suggestion.is_some());
            can_be_fixed.then_some(Next::Fix { must: false, count_first })
        }
    }
}

fn for_photo(project: &Project, known: &Known) -> Option<Next> {
    // One photo with a cut-out is enough. The others may stay without.
    if project.compared_photos().is_empty() {
        let photo = project.photos_in_use().next()?.0;
        return Some(Next::GiveCutOut { photo: photo.id.clone() });
    }
    let any = |verdict| known.photo_results().any(|(_, photo)| photo.verdict == verdict);
    match &known.photos {
        Photos::Failed(photo) => Some(Next::CorrectCutOut { photo: photo.clone() }),
        Photos::NotCompared => Some(Next::Compare),
        // One photo that tells something is enough.
        _ if any(Verdict::Matches) || any(Verdict::Differs) => None,
        _ if any(Verdict::NoFit) => {
            Some(if fits_not_its_own(project, known) { Next::ChooseAnotherDraft } else { Next::CheckCutOut })
        }
        _ if any(Verdict::SeveralPlaces) => Some(Next::AddPhoto),
        _ => None,
    }
}

/// Whether the figure doesn't fit the photo that its model was made from, with the outline that is still in use.
fn fits_not_its_own(project: &Project, known: &Known) -> bool {
    let Some(from) = project.model().and_then(|model| model.made_from.as_ref()) else { return false };
    let is_no_fit = |(id, photo): (&str, &PhotoResult)| id == from.photo && photo.verdict == Verdict::NoFit;
    project.state().cut_outs.get(&from.photo) == Some(&from.cut_out) && known.photo_results().any(is_no_fit)
}

impl Next {
    /// Whether only a person can say if there is anything to do.
    fn can_be_left(&self) -> bool {
        matches!(
            self,
            Self::TurnUp { only_if_from_side: true, .. }
                | Self::Fit { .. }
                | Self::LookAtDifferences
                | Self::Fix { must: false, .. }
                | Self::ChooseAnotherDraft
                | Self::CheckCutOut
                | Self::AddPhoto
        )
    }
}

const COUNT: &str = "look at the figure and count its legs, ears and tails in every view. AI models sometimes have one too \
                     many or too few, and no check finds it.";

/// The same in a sentence.
pub(crate) fn advice(project: &Project, known: Option<&Known>) -> String {
    let steps = next(project, known);
    let from_photo = known.is_some_and(|known| known.shown.is_some());
    let told = |step: &Next| match step {
        Next::CountAndExport if from_photo => {
            format!(
                "{COUNT} Look at the eyes too, and at the colours on the sides that the photo doesn't show. Then export it."
            )
        }
        step => sentence(step),
    };
    let first = match &steps[0] {
        Next::MakeFigure => {
            return "The figure as it is now hasn't been made yet. check_print or look make it.".into();
        }
        first => format!("Next: {}", told(first)),
    };
    match steps.get(1) {
        // It says so itself.
        Some(_) if matches!(steps[0], Next::Fix { .. }) => first,
        Some(second) => format!("{first} To go on without that: {}", told(second)),
        None => first,
    }
}

/// What makes sense next in a project without a 3D model.
pub(crate) fn advice_without_model(id: &str, next: &Next) -> String {
    match next {
        Next::AddModel => {
            format!(
                "{id} has no 3D model yet. add_files takes one (PLY, STL, OBJ, GLB or 3MF). On a Mac with enough memory, \
                 it also takes a photo to make one from."
            )
        }
        next => format!("{id} has no 3D model yet. Next: {}", sentence(next)),
    }
}

/// The step as the end of a sentence that begins with "Next:".
pub(crate) fn sentence(next: &Next) -> String {
    // Grass beside a figure would only become thicker.
    let count = |first: bool| match first {
        true => {
            " First count its legs, ears and tails in every view. AI models sometimes have one too many, and \
             \"remove\" takes it off. If one is missing, only another draft or 3D model helps."
        }
        false => "",
    };
    match next {
        Next::AddModel => "give it a 3D model (add_files).".into(),
        Next::MakeDrafts => "let the app make drafts of a 3D model from the photo (make_drafts). First look whether the \
                             outline in the photo is right, and correct it if not (cut_out)."
            .into(),
        Next::ChooseDraft => "look at the drafts (make_drafts shows them), compare the pose with the photo and count \
                              legs, ears and tails, from behind too. Face and fur only come in the next step. Then \
                              finish the best one (finish_draft). If none fits, make_drafts(more=true) makes 3 more."
            .into(),
        Next::MakeFigure => "make the figure (check_print).".into(),
        Next::TurnUp { up, only_if_from_side: false } => format!(
            "turn the figure with change_settings(up=\"{}\"), because that side is up in the photo.",
            word(up)
        ),
        Next::TurnUp { up, only_if_from_side: true } => format!(
            "if the photo was taken from the side, the figure lies down. Then turn it with change_settings(up=\"{}\").",
            word(up)
        ),
        Next::LookHowItStands => "look at the figure. If the wrong side is up, name the right one with up \
                                  (change_settings). If it leans on purpose, say so with change_settings(level=false)."
            .into(),
        Next::Fit { part } => {
            let how = match part {
                Part::Stand => "sets the figure back on its feet",
                Part::Base => "makes the base fit",
                Part::Name => "makes the name fit",
            };
            format!(
                "repair(action=\"fix\") {how}, together with everything else that check_print suggests; name the problem \
                 to do only that. Or change it by hand (change_settings, set_base)."
            )
        }
        Next::LookAtDifferences => "look at the places where the outline differs (compare_with_photos). If the cut-out is \
                                    right and nothing hid them, another draft or 3D model may fit better. Decide that before any \
                                    repair, because another model starts without repairs."
            .into(),
        Next::ChangeStand => {
            "change how it stands (change_settings), or give it a base or a wider rim (set_base).".into()
        }
        Next::LookAt { problem } => format!(
            "look closely at the place of \"{problem}\" and repair it, or make the figure larger (change_settings)."
        ),
        Next::Fix { must: true, count_first } => format!(
            "repair(action=\"fix\") carries out everything that check_print suggests, or one repair if you name its \
             problem.{}",
            count(*count_first)
        ),
        Next::Fix { must: false, count_first } => format!(
            "repair(action=\"fix\") carries out everything that check_print suggests.{} Or look at the figure and export \
             it as it is.",
            count(*count_first)
        ),
        Next::GiveCutOut { photo } => {
            format!("give {photo} a cut-out (cut_out), so that the app knows what belongs to the figure.")
        }
        Next::CorrectCutOut { photo } => {
            format!("correct the cut-out of {photo} (cut_out), so that the figure can be compared with it.")
        }
        Next::Compare => "compare the figure with the photo (compare_with_photos).".into(),
        Next::ChooseAnotherDraft => "look at the figure and count its legs, ears and tails. It was made from this photo, but \
                                     fits it from no side, so its draft may have a fault. Then finish another one \
                                     (finish_draft), or make more (make_drafts). If nothing is wrong with it, check the \
                                     cut-out (cut_out)."
            .into(),
        Next::CheckCutOut => {
            "check the cut-out (cut_out). If it is right and shows the whole subject, another model may fit better."
                .into()
        }
        Next::AddPhoto => "add a photo from another side (add_files).".into(),
        Next::CountAndExport => format!("{COUNT} Then export it."),
    }
}
