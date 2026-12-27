//! What each change of a project was, as facts. `project.json` keeps it only as a sentence, but it also keeps how
//! everything was before and after it. So the facts come from comparing the two.

use jiff::Timestamp;
use miniaturist_colours::{Colour, Colours, Place, Source};
use miniaturist_figure::{Base, BaseShape, Font, Method, Part, Recipe, Repair, Up};
use schemars::JsonSchema;
use serde::Serialize;

use crate::{
    Caller,
    facts::{NEAR, NamedColour, PlaceFact, RepairFact},
    finished::Known,
    project::{CutOut, Project, State},
};

/// A step of the history.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct HistoryEntry {
    /// Names the change for "undo".
    pub id: String,
    #[schemars(with = "String")]
    pub time: Timestamp,
    pub by: Caller,
    /// What was done, in a sentence.
    pub what: String,
    /// It was taken back and can be brought back.
    pub undone: bool,
    /// Whether a 3D model was in use afterwards. Without one there is no figure to go back to.
    pub has_model: bool,
    pub changed: Changed,
}

/// What was different afterwards. Everything that stayed the same is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Changed {
    /// This was the beginning of the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<bool>,
    /// The model in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<Method>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up: Option<Up>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip_lengthwise: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip_sideways: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<BaseChange>,
    /// Parts that the app sets by itself again. What that has changed is told as well.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub automatic: Vec<Part>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colours: Option<ColoursChange>,
    /// Photos that weren't in use before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub photos_added: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub photos_taken_out: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cut_outs: Vec<NewCutOut>,
    /// Repairs, with their places on the figure as it is now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repairs_added: Vec<RepairFact>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repairs_taken_back: Vec<RepairFact>,
}

/// A photo with another cut-out than before.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct NewCutOut {
    /// Id of the photo.
    pub photo: String,
    /// What belongs to the figure since then.
    pub cut_out: CutOut,
}

/// What was different about the base.
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub(crate) struct BaseChange {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<BaseShape>,
    /// Empty if the name was taken off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<Font>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_mm: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sink_mm: Option<f32>,
    /// None inside of this and the next ones means that the app sets it by itself again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_mm: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter_mm: Option<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_turn: Option<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_at_mm: Option<Option<[f32; 2]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relief_mm: Option<Option<f32>>,
}

/// What was different about the colours.
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub(crate) struct ColoursChange {
    /// Where the colours of the figure come from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure: Option<Source>,
    /// The figure went to full colour, or no longer has it. That comes with another print method.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full: Option<bool>,
    /// The filaments of the figure. None inside of this one means that any one colour will do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filaments: Option<Option<Vec<NamedColour>>>,
    /// The app chooses the filaments of a figure in several of them, or it did so again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filaments_by_app: Option<bool>,
    /// None inside of this and the next one means that the app chooses the colour by itself again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<Option<NamedColour>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<Option<NamedColour>>,
    /// So many times as much light in full colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f32>,
    /// A place that got another colour by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<PlaceFact>,
}

/// The changes around the present state.
pub(crate) fn entries(project: &Project, known: Option<&Known>) -> Vec<HistoryEntry> {
    let (from, to) = ((project.position + 1).saturating_sub(NEAR), project.position + 1 + NEAR);
    let changed = |index: usize| changed(project, index, &project.history[index].state, known);
    (from..to.min(project.history.len())).map(|index| entry(project, index, changed(index))).collect()
}

/// What agents have changed since the last export that the person made or allowed, as far as it still counts. Before they
/// allow another one, they should see all of it, whatever they have changed themselves since.
pub(crate) fn by_agents(project: &Project, known: Option<&Known>) -> Vec<HistoryEntry> {
    let unseen = unseen(project).into_iter();
    unseen.map(|index| entry(project, index, changed(project, index, project.state(), known))).collect()
}

/// The last change before those of [`by_agents`] that has a figure, or else the first one that has. That figure shows what
/// all of them have changed.
pub(crate) fn before_agents(project: &Project) -> Option<usize> {
    let first = *unseen(project).first()?;
    let mut later = first.saturating_sub(1)..project.position;
    later.find(|&index| project.history[index].state.model.is_some())
}

fn unseen(project: &Project) -> Vec<usize> {
    let (history, now) = (&project.history, project.position);
    // Under full control, an agent exports without anybody who looks at it.
    let allowed =
        project.exports.iter().rev().filter(|export| export.confirmed || export.by == Caller::Person);
    let seen = allowed.filter_map(|export| project.find(export.change.as_deref()?)).find(|&seen| seen <= now);
    let still_counts = |index: usize| changed(project, index, project.state(), None) != Changed::default();
    let from = seen.map_or(0, |seen| seen + 1);
    (from..=now).filter(|&index| history[index].by != Caller::Person && still_counts(index)).collect()
}

fn entry(project: &Project, index: usize, changed: Changed) -> HistoryEntry {
    let change = &project.history[index];
    HistoryEntry {
        id: project.change_id(index),
        time: change.time,
        by: change.by.clone(),
        what: change.what.clone(),
        undone: index > project.position,
        has_model: change.state.model.is_some(),
        changed,
    }
}

/// What one change made different, as far as it is still like that in `now`.
fn changed(project: &Project, index: usize, now: &State, known: Option<&Known>) -> Changed {
    let nothing = State::default();
    let before = index.checked_sub(1).map_or(&nothing, |before| &project.history[before].state);
    let after = &project.history[index].state;
    let (old, new, last) = (&before.recipe, &after.recipe, &now.recipe);
    // Those of `state` that weren't in use before and are since then, or the other way around.
    let photos = |state: &State, is_in: bool| -> Vec<String> {
        let is_one = |id: &&String| {
            [before, after, now].map(|it| it.cut_outs.contains_key(*id)) == [!is_in, is_in, is_in]
        };
        state.cut_outs.keys().filter(is_one).cloned().collect()
    };
    let new_cut_out = |(photo, cut_out): (&String, &CutOut)| {
        let is_new = before.cut_outs.get(photo).is_some_and(|old| old != cut_out);
        let is_left = now.cut_outs.get(photo) == Some(cut_out);
        (is_new && is_left).then(|| NewCutOut { photo: photo.clone(), cut_out: cut_out.clone() })
    };
    let same = in_common(&old.repairs, &new.repairs);
    let left = in_common(&new.repairs, &last.repairs).max(same);
    let gone: Vec<_> = old.repairs[same..].iter().filter(|it| !last.repairs.contains(it)).copied().collect();
    let base = base_change(&old.base, &new.base, &last.base);
    let place =
        |place: &Place| PlaceFact::of(place, now.recipe.height_mm, known.map(|known| &known.facts.stand));
    let colours = ColoursChange {
        full: other(&before.is_full(), &after.is_full(), &now.is_full()),
        ..colours_change(&before.colours, &after.colours, &now.colours, place)
    };
    let [set_before, set_after, set_now] = [old, new, last].map(Recipe::by_hand);
    let is_gone = |part: &Part| *part == Part::Name && new.base.name.is_empty();
    let is_automatic_again =
        |part: &Part| !set_after.contains(part) && !set_now.contains(part) && !is_gone(part);
    Changed {
        started: (index == 0).then_some(true),
        model: other(&before.model, &after.model, &now.model),
        height_mm: other(&old.height_mm, &new.height_mm, &last.height_mm),
        method: other(&old.method, &new.method, &last.method),
        turn: other(&old.placement.turn, &new.placement.turn, &last.placement.turn),
        up: other(&old.placement.up, &new.placement.up, &last.placement.up),
        level: other(&old.placement.level, &new.placement.level, &last.placement.level),
        tip_lengthwise: other(
            &old.placement.tip_lengthwise,
            &new.placement.tip_lengthwise,
            &last.placement.tip_lengthwise,
        ),
        tip_sideways: other(
            &old.placement.tip_sideways,
            &new.placement.tip_sideways,
            &last.placement.tip_sideways,
        ),
        automatic: set_before.into_iter().filter(is_automatic_again).collect(),
        base: (base != BaseChange::default()).then_some(base),
        colours: (colours != ColoursChange::default()).then_some(colours),
        photos_added: photos(after, true),
        photos_taken_out: photos(before, false),
        cut_outs: after.cut_outs.iter().filter_map(new_cut_out).collect(),
        repairs_added: RepairFact::all(&new.repairs[same..left], project, known),
        repairs_taken_back: RepairFact::all(&gone, project, known),
    }
}

fn base_change(old: &Base, new: &Base, now: &Base) -> BaseChange {
    BaseChange {
        shape: other(&old.shape, &new.shape, &now.shape),
        name: other(&old.name, &new.name, &now.name),
        font: other(&old.font, &new.font, &now.font),
        height_mm: other(&old.height_mm, &new.height_mm, &now.height_mm),
        margin_mm: other(&old.margin_mm, &new.margin_mm, &now.margin_mm),
        sink_mm: other(&old.sink_mm, &new.sink_mm, &now.sink_mm),
        length_mm: other(&old.length_mm, &new.length_mm, &now.length_mm),
        width_mm: other(&old.width_mm, &new.width_mm, &now.width_mm),
        move_mm: other(&old.move_mm, &new.move_mm, &now.move_mm),
        letter_mm: other(&old.letter_mm, &new.letter_mm, &now.letter_mm),
        // Projects from before a name could be turned keep the direction together with the name. Nobody has turned it then.
        name_turn: other(&old.name_turn, &new.name_turn, &now.name_turn)
            .filter(|_| old.name.is_empty() == new.name.is_empty()),
        name_at_mm: other(&old.name_at_mm, &new.name_at_mm, &now.name_at_mm),
        relief_mm: other(&old.relief_mm, &new.relief_mm, &now.relief_mm),
    }
}

fn colours_change(
    old: &Colours,
    new: &Colours,
    now: &Colours,
    place: impl Fn(&Place) -> PlaceFact,
) -> ColoursChange {
    let named = |colour: Option<Colour>| colour.map(NamedColour::of);
    let filaments = |it: &Colours| (it.filaments.clone(), it.owned.clone());
    let (is_one, is_same) = (new.figure == Source::One, old.figure == new.figure);
    // Another source brings its own filaments along, and that needn't be told.
    let filaments = other(&filaments(old), &filaments(new), &filaments(now)).map(|(chosen, _)| chosen);
    let filaments = filaments.filter(|chosen| chosen.is_some() || is_same);
    ColoursChange {
        figure: other(&old.figure, &new.figure, &now.figure),
        full: None,
        filaments_by_app: filaments.as_ref().filter(|chosen| chosen.is_none() && !is_one).map(|_| true),
        filaments: filaments
            .filter(|chosen| chosen.is_some() || is_one)
            .map(|chosen| chosen.as_deref().map(NamedColour::all)),
        base: other(&old.base, &new.base, &now.base).map(named),
        name: other(&old.name, &new.name, &now.name).map(named),
        // Another source brings its own along, and its places by hand.
        brightness: other(&old.brightness, &new.brightness, &now.brightness)
            .filter(|_| is_same)
            .map(|it| it.unwrap_or(1.0)),
        // The latest one comes last.
        place: (new.places.last().filter(|_| is_same))
            .filter(|it| !old.places.contains(it) && now.places.contains(it))
            .map(place),
    }
}

/// The new value if it is another one and still counts.
fn other<T: Clone + PartialEq>(old: &T, new: &T, now: &T) -> Option<T> {
    (old != new && new == now).then(|| new.clone())
}

/// How many repairs two lists have in common, from the first one on.
fn in_common(some: &[Repair], others: &[Repair]) -> usize {
    some.iter().zip(others).take_while(|(one, other)| one == other).count()
}
