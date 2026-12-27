//! `project.json`: the files a person brought and the history of everything decided since.

use std::{
    collections::BTreeMap,
    fs, mem,
    path::{Path, PathBuf},
};

use jiff::{Timestamp, Unit};
use miniaturist_colours::{Colour, Colours, Filaments, Source};
use miniaturist_figure::{BaseShape, Placement, Recipe, Up};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    Caller,
    disk::{fingerprint, write_whole},
    refused::{Refusal, Refused},
};

/// Name of the file in the folder of a project.
pub(crate) const FILE: &str = "project.json";

/// Layout of the file. A higher number means that this version of the app can't read it. Since 2, exports name the change
/// that they show. Since 3, a model can come from a photo. Since 4, stand, base and name can be set by hand.
/// Since 5, a figure can have colours.
const FORMAT: u32 = 5;

/// What a project stores. Everything else is computed from it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Project {
    format: u32,
    pub name: String,
    pub created: Timestamp,
    /// All photos that were ever added. Those in use have a cut-out in the present state.
    pub photos: Vec<PhotoFile>,
    /// All models that were ever added.
    pub models: Vec<ModelFile>,
    /// All changes, starting with the creation of the project.
    pub history: Vec<Change>,
    /// The change that led to the present state. Those after it have been undone.
    pub position: usize,
    /// Exports don't change the figure, so they can't be undone and have a list of their own.
    pub exports: Vec<Export>,
}

/// A photo in the folder `photos`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PhotoFile {
    /// For example "photo-1".
    pub id: String,
    /// For example `photo-1-5d41402abc4b2a76.jpg`. No other photo has this name, because it stands for the contents.
    pub file: String,
    /// Name of the file it was copied from.
    pub original: String,
    /// Width and height in pixels.
    pub size: [u32; 2],
    /// Focal length as if taken with a 35 mm film camera, in mm, if known.
    pub focal_35mm: Option<f32>,
    /// Boxes around the subjects that were found: left, top, width, height in pixels. The shape of each is in a file, see
    /// [`Self::subject_file`].
    pub subjects: Vec<[u32; 4]>,
}

/// A 3D model in the folder `models`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModelFile {
    /// For example "model-1".
    pub id: String,
    /// For example `model-1-5d41402abc4b2a76.stl`. No other model has this name, because it stands for the contents.
    pub file: String,
    /// Name of the file it was copied from. If the app has made it, that of the photo.
    pub original: String,
    /// Set if the app has made it from a photo. Beside it lies a file with its draft, see [`Self::origin_file`],
    /// and one for each attempt to colour it, see [`Self::colours_file`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_from: Option<MadeFrom>,
    /// How to turn it on its base so that the side in its photo faces the viewer, in degrees. None if it wasn't made from a
    /// photo, or if the photo doesn't tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<f32>,
}

/// What the app has made a model from. The same once more gives the same model, but only on the same kind of Mac.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MadeFrom {
    /// Id of the photo.
    pub photo: String,
    pub cut_out: CutOut,
    /// Number of the draft, from which all its randomness came.
    pub draft: u32,
    /// Version of the generator that made the draft.
    pub version: u32,
}

/// A step of the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Change {
    pub time: Timestamp,
    pub by: Caller,
    /// What was done, for example "set the height to 80 mm".
    pub what: String,
    /// How everything was afterwards.
    pub state: State,
}

/// What a figure is made from and compared with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct State {
    /// The model in use.
    pub model: Option<String>,
    /// The photos in use, each with the part of it that belongs to the figure.
    pub cut_outs: BTreeMap<String, CutOut>,
    pub recipe: Recipe,
    /// Not in the recipe, because the figure keeps its shape whatever colours it has.
    #[serde(default, skip_serializing_if = "Colours::is_preset")]
    pub colours: Colours,
}

impl State {
    /// The filaments that the print needs. `suggested` holds those that the app has chosen for the figure, if it had to.
    pub fn filaments(&self, suggested: &[Colour]) -> Filaments {
        let [has_base, has_name] = self.has_base_and_name();
        self.colours.filaments(suggested, has_base, has_name)
    }

    /// The colours that the print needs in any case, besides those that the app chooses for the figure.
    pub fn other_colours(&self) -> Vec<Colour> {
        let [has_base, has_name] = self.has_base_and_name();
        self.colours.others(has_base, has_name)
    }

    pub fn has_base_and_name(&self) -> [bool; 2] {
        let base = &self.recipe.base;
        let has_base = base.shape != BaseShape::None;
        [has_base, has_base && !base.name.is_empty()]
    }

    /// Whether the figure gets all colours of its raw model.
    pub fn is_full(&self) -> bool {
        self.colours.is_full(self.recipe.method)
    }

    /// Whether the figure gets the colours of its raw model in a few filaments.
    pub fn is_split(&self) -> bool {
        self.colours.is_split(self.recipe.method)
    }

    /// Whether everything has one colour, and nobody has said which.
    pub fn is_plain(&self) -> bool {
        self.colours.figure == Source::One && self.filaments(&[]).is_open()
    }
}

/// The part of a photo that belongs to the figure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CutOut {
    /// Numbers of the found subjects, counted from 1. Empty if none was found.
    Subjects(Vec<u32>),
    /// A picture in the folder `photos` whose transparency gives the shape.
    File(String),
}

/// Files that were written for printing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Export {
    #[schemars(with = "String")]
    pub time: Timestamp,
    pub by: Caller,
    /// A person agreed to it with a click. Not asked if a person exports, or if agents have full control.
    pub confirmed: bool,
    /// Path of the 3MF file, or of the ZIP file for a print service.
    pub file: PathBuf,
    /// Id of the last change before it. None if an earlier version of the app wrote the files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
}

impl Project {
    pub fn new(name: String, by: &Caller, recipe: Recipe) -> Self {
        let created = now();
        let state = State { recipe, ..State::default() };
        Self {
            format: FORMAT,
            name,
            created,
            photos: Vec::new(),
            models: Vec::new(),
            history: vec![Change {
                time: created,
                by: by.clone(),
                what: "started the project".into(),
                state,
            }],
            position: 0,
            exports: Vec::new(),
        }
    }

    /// Reads the project in a folder. The error is a sentence for the caller.
    pub fn load(folder: &Path) -> Result<Self, Refused> {
        #[derive(Deserialize)]
        struct Header {
            format: u32,
        }
        let file = folder.join(FILE);
        let damaged = |e: &dyn std::fmt::Display| {
            format!(
                "{} is damaged ({e}). It was left as it is. Bring back an older copy of it, for example from Time \
                 Machine.",
                file.display()
            )
        };
        let text = fs::read(&file).map_err(|e| format!("{} can't be read: {e}.", file.display()))?;
        let header: Header = serde_json::from_slice(&text).map_err(|e| damaged(&e))?;
        if header.format > FORMAT {
            return Err(format!(
                "{} was written by a newer version of Miniaturist. It was left as it is. Update the app to go on.",
                file.display()
            )
            .into());
        }
        let mut project: Self = serde_json::from_slice(&text).map_err(|e| damaged(&e))?;
        project.check().map_err(|e| damaged(&e))?;
        if project.format < 4 {
            // All names stood in front. A name that comes later goes where it is read best.
            let bases = project.history.iter_mut().map(|change| &mut change.state.recipe.base);
            bases.filter(|base| !base.name.is_empty()).for_each(|base| base.name_turn = Some(0.0));
        }
        project.format = FORMAT;
        Ok(project)
    }

    /// Finds what a readable file can still have wrong.
    fn check(&self) -> Result<(), String> {
        if self.position >= self.history.len() {
            return Err(format!("the history has no entry {}", self.position));
        }
        for state in self.history.iter().map(|change| &change.state) {
            let models = state.model.iter().filter(|id| !self.models.iter().any(|m| m.id == **id));
            let photos = state.cut_outs.keys().filter(|id| !self.photos.iter().any(|p| p.id == **id));
            if let Some(id) = models.chain(photos).next() {
                return Err(format!("it names {id}, which isn't in its lists"));
            }
        }
        Ok(())
    }

    /// Writes the project into its folder.
    pub fn save(&self, folder: &Path) -> Result<(), Refused> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| unsaved(&e))?;
        write_whole(&folder.join(FILE), &text).map_err(|e| unsaved(&e))
    }

    /// How everything is now.
    pub fn state(&self) -> &State {
        &self.history[self.position].state
    }

    /// Makes a change that can be undone. `edit` changes the state and says what it did, for example "set the height to
    /// 80 mm". Returns a sentence for the caller.
    pub fn edit(
        &mut self,
        by: &Caller,
        edit: impl FnOnce(&mut Self, &mut State) -> Result<String, Refused>,
    ) -> Result<String, Refused> {
        let mut state = self.state().clone();
        let what = edit(self, &mut state)?;
        if state == *self.state() {
            return Ok("Everything was already like that.".into());
        }
        if state.recipe != self.state().recipe {
            state.recipe.check()?;
        }
        let done = format!("Done: {what}.");
        self.change(by, what, state);
        Ok(done)
    }

    /// Adds a change. Changes that had been undone are dropped.
    pub fn change(&mut self, by: &Caller, what: String, state: State) {
        self.history.truncate(self.position + 1);
        self.history.push(Change { time: now(), by: by.clone(), what, state });
        self.position += 1;
    }

    /// Takes back some changes and returns them, the last one first.
    pub fn undo(&mut self, steps: usize) -> Result<Vec<&Change>, Refused> {
        if steps > self.position {
            return Err(match self.position {
                0 => "There is nothing to undo.".into(),
                1 => "Only one change can be undone.".into(),
                n => format!("Only {n} changes can be undone.").into(),
            });
        }
        self.position -= steps;
        Ok(self.history[self.position + 1..].iter().take(steps).rev().collect())
    }

    /// Brings back changes that were undone and returns them in their order.
    pub fn redo(&mut self, steps: usize) -> Result<Vec<&Change>, Refused> {
        let undone = self.history.len() - 1 - self.position;
        if steps > undone {
            return Err(match undone {
                0 => "There is nothing to bring back.".into(),
                1 => "Only one change can be brought back.".into(),
                n => format!("Only {n} changes can be brought back.").into(),
            });
        }
        let from = self.position + 1;
        self.position += steps;
        Ok(self.history[from..=self.position].iter().collect())
    }

    /// Makes everything as it was after an earlier change. That is a new change: nothing since then gets lost, only what had
    /// been undone.
    pub fn go_back(&mut self, by: &Caller, index: usize) -> Result<String, Refused> {
        let (id, Change { what, state, .. }) = (self.change_id(index), self.history[index].clone());
        self.edit(by, |_, now| {
            *now = state;
            Ok(format!("went back to how it was after {id} ({what})"))
        })
    }

    /// The position of a change in the history.
    pub fn find(&self, id: &str) -> Option<usize> {
        (0..self.history.len()).find(|&index| self.change_id(index) == id)
    }

    /// Names a change. Its mark tells it from another one that took its place in the list after it was undone.
    pub fn change_id(&self, index: usize) -> String {
        let change = &self.history[index];
        let mark = fingerprint(format!("{:?}", (change.time, &change.what)));
        format!("{index}-{}", &mark[..4])
    }

    /// Whether the last export shows another figure than the present one, or other colours. None if there is none, or if nobody noted what
    /// it shows.
    pub fn changed_since_export(&self) -> Option<bool> {
        let exported = self.exports.last()?.change.as_deref()?;
        let figure = |state: &State| (state.model.clone(), state.recipe.clone(), state.colours.clone());
        // If its change is gone, it was undone and something else was done instead.
        let then = self.find(exported).map(|index| figure(&self.history[index].state));
        Some(then != Some(figure(self.state())))
    }

    /// The colours of the figure when they came from this source the last time, if the raw model was the same.
    pub fn earlier_colours(&self, source: Source) -> Option<&Colours> {
        let earlier = self.history[..=self.position].iter().rev().map(|change| &change.state);
        let mut same = earlier.filter(|it| it.model == self.state().model && it.colours.figure == source);
        same.next().map(|it| &it.colours)
    }

    /// The photos in use with their cut-outs, in the order in which they were added.
    pub fn photos_in_use(&self) -> impl Iterator<Item = (&PhotoFile, &CutOut)> {
        self.photos.iter().filter_map(|photo| Some((photo, self.state().cut_outs.get(&photo.id)?)))
    }

    /// Ids of the photos whose cut-out shows something, so that the figure can be compared with them.
    pub fn compared_photos(&self) -> Vec<String> {
        self.cut_out_photos().map(|(photo, _)| photo.id.clone()).collect()
    }

    /// The photos that a 3D model can be made from, with their cut-outs.
    pub fn cut_out_photos(&self) -> impl Iterator<Item = (&PhotoFile, &CutOut)> {
        self.photos_in_use().filter(|(_, cut)| !cut.is_empty())
    }

    /// The model in use.
    pub fn model(&self) -> Option<&ModelFile> {
        let id = self.state().model.as_ref()?;
        self.models.iter().find(|model| model.id == *id)
    }
}

impl State {
    /// Puts a model to use. Repairs name places on the shape before it, so they go, and so does what somebody has done to its
    /// stand. The figure gets one colour, because the others belong to the model before. Returns whether there were any
    /// repairs.
    pub fn use_model(&mut self, model: &ModelFile) -> bool {
        if self.model.as_ref() == Some(&model.id) {
            return false;
        }
        self.model = Some(model.id.clone());
        self.colours.take_from(Source::One);
        let Recipe { placement, base, .. } = &mut self.recipe;
        *placement = Placement { turn: placement.turn, up: placement.up, ..Placement::default() };
        base.move_mm = [0.0; 2];
        if model.made_from.is_some() {
            // The AI model always knows what is up.
            placement.up = Up::Z;
        }
        placement.turn = model.turn.unwrap_or(placement.turn);
        !mem::take(&mut self.recipe.repairs).is_empty()
    }
}

impl PhotoFile {
    /// Name of the file with the shape of a found subject.
    pub fn subject_file(&self, number: u32) -> String {
        let name = Path::new(&self.file).file_stem().unwrap_or_default();
        format!("{}-subject-{number}.png", name.display())
    }
}

impl ModelFile {
    /// Name of the file with the draft and the shape as the AI model sees it. Its colours are made from them.
    pub fn origin_file(&self) -> String {
        Path::new(&self.file).with_extension("origin").display().to_string()
    }

    /// Name of the file with the colours from one attempt: 3 bytes for each point of the model.
    pub fn colours_file(&self, attempt: u8) -> String {
        Path::new(&self.file).with_extension(format!("colours-{attempt}")).display().to_string()
    }
}

impl CutOut {
    /// True if nothing in the photo belongs to the figure.
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Subjects(numbers) if numbers.is_empty())
    }
}

pub(crate) fn unsaved(reason: &dyn std::fmt::Display) -> Refused {
    Refusal::CantSave.because(format!("The project could not be saved: {reason}."))
}

/// The present time, to a thousandth of a second.
pub(crate) fn now() -> Timestamp {
    let now = Timestamp::now();
    now.round(Unit::Millisecond).unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(height_mm: f32) -> State {
        State { recipe: Recipe { height_mm, ..Recipe::default() }, ..State::default() }
    }

    fn sample() -> Project {
        let mut project = Project::new("Luna".into(), &Caller::Person, Recipe::default());
        for height in [80.0, 90.0] {
            project.change(&Caller::Person, format!("set the height to {height} mm"), state(height));
        }
        project
    }

    #[test]
    fn goes_back_and_forth() {
        let mut project = sample();
        assert_eq!(project.undo(3).unwrap_err().text, "Only 2 changes can be undone.");
        let undone: Vec<_> = project.undo(2).unwrap().iter().map(|c| c.what.clone()).collect();
        assert_eq!(undone, ["set the height to 90 mm", "set the height to 80 mm"]);
        assert_eq!(project.state().recipe.height_mm, 70.0);
        assert_eq!(project.undo(1).unwrap_err().text, "There is nothing to undo.");
        assert_eq!(project.redo(1).unwrap()[0].what, "set the height to 80 mm");
        assert_eq!(project.redo(2).unwrap_err().text, "Only one change can be brought back.");
    }

    #[test]
    fn a_new_change_drops_what_was_undone() {
        let mut project = sample();
        project.undo(1).unwrap();
        project.change(&Caller::Person, "set the height to 100 mm".into(), state(100.0));
        let heights: Vec<_> = project.history.iter().map(|c| c.state.recipe.height_mm).collect();
        assert_eq!(heights, [70.0, 80.0, 100.0]);
        assert_eq!(project.redo(1).unwrap_err().text, "There is nothing to bring back.");
    }

    #[test]
    fn comes_back_from_disk_as_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let project = sample();
        project.save(folder.path()).unwrap();
        assert_eq!(Project::load(folder.path()).unwrap(), project);
    }

    /// The power fails while a change is being saved: beside the old file lies half of the new one.
    #[test]
    fn a_half_written_change_does_no_harm() {
        let folder = tempfile::tempdir().unwrap();
        let mut project = sample();
        project.save(folder.path()).unwrap();
        fs::write(folder.path().join("project.json.new"), &serde_json::to_vec(&project).unwrap()[..99])
            .unwrap();
        assert_eq!(Project::load(folder.path()).unwrap(), project);
        project.undo(1).unwrap();
        project.save(folder.path()).unwrap();
        assert_eq!(Project::load(folder.path()).unwrap(), project);
    }
}
