//! Operations that change a project.

use std::{fs, path::PathBuf, slice};

use miniaturist_figure::Recipe;

use crate::{
    Answer, Caller, Engine, Picture,
    base::followed,
    desk::changed,
    disk::fingerprint,
    facts::{self, Answers},
    files::{self, Brought, Uploads},
    finished::Finished,
    next::advice_without_model,
    operations::{AddFiles, ChangeSettings, CreateProject, CutOut, Undo},
    pictures,
    project::{self, PhotoFile, Project, State, unsaved},
    refused::{Refusal, Refused},
    words::{self, About, mm, number},
    work::{Doing, Work},
};

impl Engine {
    pub(crate) fn create_project(
        &self,
        input: &CreateProject,
        by: &Caller,
        work: &Work,
    ) -> Result<Answer, Refused> {
        let _uploads = Uploads::among(&input.files, self.home());
        let name = checked_name(&input.name, "The name of the project")?;
        let mut recipe = Recipe { method: input.method.unwrap_or_default(), ..Recipe::default() };
        recipe.height_mm = input.height_mm.unwrap_or(recipe.height_mm);
        recipe.check()?;
        let files = bring(&input.files, work)?;

        let mut project = Project::new(name.clone(), by, recipe);
        let folder = self.hidden_folder(work);
        work.commit()?;
        let mut build = || {
            fs::create_dir(&folder).map_err(|e| unsaved(&e))?;
            let added = files::add(&files, &folder, &mut project, by)?;
            project.save(&folder)?;
            Ok((self.move_in(&folder, &name)?, added))
        };
        let (id, (added, photos)) = build().inspect_err(|_: &Refused| {
            let _ = fs::remove_dir_all(&folder);
        })?;
        let done = format!("Started the project \"{name}\" with the id {id}.\n{added}");
        self.outcome(&id, work, done.trim_end(), |_| self.cut_out_pictures(&id, &photos))
    }

    pub(crate) fn add_files(&self, input: &AddFiles, by: &Caller, work: &Work) -> Result<Answer, Refused> {
        let _uploads = Uploads::among(&input.files, self.home());
        if input.files.is_empty() {
            return Err("Name at least one file.".into());
        }
        self.load(&input.project)?;
        work.belongs_to(&input.project);
        let files = bring(&input.files, work)?;
        let folder = self.folder(&input.project);
        let (added, photos) =
            self.update(&input.project, work, |project| files::add(&files, &folder, project, by))?;
        self.outcome(&input.project, work, &added, |_| self.cut_out_pictures(&input.project, &photos))
    }

    pub(crate) fn cut_out(&self, input: &CutOut, by: &Caller, work: &Work) -> Result<Answer, Refused> {
        let _upload = Uploads::among(input.file.as_slice(), self.home());
        let (id, name) = (&input.project, &input.photo);
        let project = self.load(id)?;
        let Some((photo, _)) = project.photos_in_use().find(|(photo, _)| photo.id == *name) else {
            let photos: Vec<_> = project.photos_in_use().map(|(photo, _)| photo.id.as_str()).collect();
            return Err(format!(
                "There is no photo \"{name}\" in {id}. Its photos: {}.",
                words::list(photos)
            )
            .into());
        };
        let done = match &input.file {
            Some(_) if !input.subjects.is_empty() => {
                return Err("Give either subjects or a file, not both.".into());
            }
            Some(file) => {
                let bytes = files::bring_cut_out(file, photo)?;
                self.change(id, by, work, |_, state| {
                    let file = files::add_cut_out(&bytes, &self.folder(id), photo)?;
                    state.cut_outs.insert(name.clone(), project::CutOut::File(file));
                    Ok(format!("gave {name} another cut-out"))
                })?
            }
            None if input.subjects == [0] => self.change(id, by, work, |_, state| {
                state.cut_outs.remove(name);
                Ok(format!("took {name} out of the project"))
            })?,
            None => {
                let numbers = checked_subjects(&input.subjects, photo)?;
                self.change(id, by, work, |_, state| {
                    let what = format!("picked subject {} of {name}", words::list(&numbers));
                    state.cut_outs.insert(name.clone(), project::CutOut::Subjects(numbers));
                    Ok(what)
                })?
            }
        };
        self.outcome(id, work, &done, |_| self.cut_out_pictures(id, slice::from_ref(name)))
    }

    pub(crate) fn change_settings(
        &self,
        input: &ChangeSettings,
        by: &Caller,
        work: &Work,
    ) -> Result<Answer, Refused> {
        let done = self.update(&input.project, work, |project| {
            let renamed = input.name.as_ref().map(|name| rename(project, name)).transpose()?;
            if let Some(renamed) = &renamed
                && !names_settings(input)
            {
                return Ok(renamed.clone());
            }
            let changed = project.edit(by, |project, state| edit(project, state, input))?;
            Ok(words::lines(renamed.into_iter().chain([changed])))
        })?;
        self.outcome(&input.project, work, &done, |_| Ok(Vec::new()))
    }

    pub(crate) fn undo(&self, input: &Undo, by: &Caller, work: &Work) -> Result<Answer, Refused> {
        let done = self.update(&input.project, work, |project| match &input.back_to {
            Some(_) if input.steps.is_some() || input.redo || input.change.is_some() => {
                Err("back_to takes no other values.".into())
            }
            Some(id) => go_back(project, by, id),
            None => undo(project, by, input),
        })?;
        self.outcome(&input.project, work, &done, |_| Ok(Vec::new()))
    }

    /// Ends an operation that has changed a project: makes the figure as it is now and tells how it turned out.
    pub(crate) fn outcome(
        &self,
        id: &str,
        work: &Work,
        done: &str,
        show: impl FnOnce(Option<&Finished>) -> Result<Vec<Picture>, Refused>,
    ) -> Result<Answer, Refused> {
        work.belongs_to(id);
        work.done(done);
        let desk = self.desk(id);
        let changes = desk.changes();
        let _my_turn = self.turn(&desk, work)?;
        let project = self.load(id)?;
        if project.model().is_none() {
            let next = self.way_to_model(id, &project);
            return Ok(Answer {
                text: format!("{done}\n{}", advice_without_model(id, &next)),
                data: facts::data(Answers::without_model(id, &project, next)),
                pictures: show(None)?,
                ..Answer::default()
            });
        }
        let finished = self
            .finished(id, &desk, work)
            .map_err(|refused| refused.retold(|why| format!("{why} undo takes the last change back.")))?;
        work.step(Doing::Drawing);
        let mut texts = vec![done.to_owned()];
        if desk.changes() != changes {
            texts
                .push("Meanwhile, the project was changed again. This is how it is with all changes.".into());
        }
        texts.extend(words::report(&finished.project, &finished.known, About::Everything));
        let data = facts::data(Answers::of(id, &finished.project, Some(&finished.known)));
        let pictures = show(Some(&finished))?;
        Ok(Answer { text: words::lines(texts), data, pictures, ..Answer::default() })
    }

    /// Pictures of photos that show what is cut out of them.
    fn cut_out_pictures(&self, id: &str, photos: &[String]) -> Result<Vec<Picture>, Refused> {
        let project = self.load(id)?;
        let shown = project.photos_in_use().filter(|(photo, _)| photos.contains(&photo.id));
        shown.map(|(photo, cut_out)| self.cut_out_picture(id, &project, photo, cut_out)).collect()
    }

    fn cut_out_picture(
        &self,
        id: &str,
        project: &Project,
        photo: &PhotoFile,
        cut_out: &project::CutOut,
    ) -> Result<Picture, Refused> {
        let mut masks = vec![("belongs to the figure".to_owned(), self.mask(id, photo, cut_out)?)];
        if photo.subjects.len() > 1 {
            for number in 1..=photo.subjects.len() as u32 {
                let mask = self.mask(id, photo, &project::CutOut::Subjects(vec![number]))?;
                masks.push((format!("subject {number}"), mask));
            }
        }
        let picture = pictures::cut_outs(&self.photo(id, photo)?, &masks);
        let file = format!("cut-out-{}", fingerprint(format!("{:?}", (&photo.file, cut_out))));
        self.slot(id, project).picture(&file, &format!("cut-out of {}", photo.id), picture)
    }
}

/// Takes changes back or brings them back, and says which.
fn undo(project: &mut Project, by: &Caller, input: &Undo) -> Result<String, Refused> {
    let steps = input.steps.unwrap_or(1) as usize;
    if steps == 0 {
        return Err("steps has to be at least 1.".into());
    }
    let first = if input.redo { project.position + 1 } else { project.position };
    if input.change.as_ref().is_some_and(|id| project.find(id) != Some(first)) {
        return Err(changed());
    }
    let before = project.position;
    let changes = if input.redo { project.redo(steps)? } else { project.undo(steps)? };
    let is_own = changes.iter().all(|change| change.by == *by);
    let told: Vec<_> = changes.iter().map(|c| format!("{} ({})", c.what, c.by.name())).collect();
    let told = told.join("; ");
    let [done, what] = if input.redo { ["Brought back", "brought back"] } else { ["Undone", "took back"] };
    if is_own || *by == Caller::Person {
        return Ok(format!("{done}: {told}."));
    }
    // Before a person allows an export, they look at what the agent has changed since. So this belongs in the history.
    let state = project.state().clone();
    project.position = before;
    project.change(by, format!("{what}: {told}"), state);
    Ok(format!("{done}: {told}. This is a change of its own, which undo takes back."))
}

fn go_back(project: &mut Project, by: &Caller, id: &str) -> Result<String, Refused> {
    match project.find(id) {
        None => Err(Refusal::Changed.because(format!(
            "There is no change \"{id}\" in this project. get_project lists the last ones."
        ))),
        // A new change would drop those that were undone.
        Some(index) if index > project.position => {
            Err(format!("The change {id} was undone. Bring it back with redo.").into())
        }
        Some(index) => project.go_back(by, index),
    }
}

/// Gives a project another name and says so. Its folder stays, and so does everything that was computed.
fn rename(project: &mut Project, name: &str) -> Result<String, Refused> {
    let name = checked_name(name, "The name of the project")?;
    if name == project.name {
        return Ok("The project already has this name.".into());
    }
    let done = format!("Done: renamed the project from \"{}\" to \"{name}\".", project.name);
    project.name = name;
    Ok(done)
}

/// Whether there is anything to change that belongs to the figure.
fn names_settings(input: &ChangeSettings) -> bool {
    let ChangeSettings {
        project: _,
        name: _,
        model,
        height_mm,
        method,
        turn,
        up,
        level,
        tip_lengthwise,
        tip_sideways,
    } = input;
    let any_number = [height_mm, turn, tip_lengthwise, tip_sideways].iter().any(|number| number.is_some());
    any_number || model.is_some() || method.is_some() || up.is_some() || level.is_some()
}

/// Changes the settings and says how.
pub(crate) fn edit(project: &Project, state: &mut State, input: &ChangeSettings) -> Result<String, Refused> {
    if !names_settings(input) {
        return Err(
            "Name what to change: name, model, height_mm, method, turn, up, level, tip_lengthwise or \
                    tip_sideways."
                .into(),
        );
    }
    let mut what = Vec::new();
    if let Some(name) = &input.model
        && state.model != input.model
    {
        let model = project.models.iter().find(|model| model.id == *name).ok_or_else(|| {
            let models = words::list(project.models.iter().map(|model| &model.id));
            format!("There is no model \"{name}\" in {}. Its models: {models}.", input.project)
        })?;
        let had_repairs = state.use_model(model);
        what.push(format!("switched to {name}{}", words::without_repairs(had_repairs)));
    }
    let Recipe { height_mm: height, method, placement, .. } = &mut state.recipe;
    if replaced(height, &input.height_mm) {
        what.push(format!("set the height to {}", mm(*height)));
    }
    if replaced(method, &input.method) {
        what.push(format!("set the print method to {}", words::method(*method)));
    }
    if replaced(&mut placement.turn, &input.turn) {
        what.push(format!("turned the figure to {}°", words::number(placement.turn)));
    }
    if replaced(&mut placement.up, &input.up) {
        what.push(format!("put the {} side of the model up", words::word(placement.up)));
    }
    let was_tipped = placement.tip_lengthwise != 0.0 || placement.tip_sideways != 0.0;
    if input.level == Some(true) {
        (placement.tip_lengthwise, placement.tip_sideways) = (0.0, 0.0);
    }
    let is_other = replaced(&mut placement.level, &input.level);
    let tips = [input.tip_lengthwise, input.tip_sideways];
    let is_tipped = [
        replaced(&mut placement.tip_lengthwise, &input.tip_lengthwise),
        replaced(&mut placement.tip_sideways, &input.tip_sideways),
    ];
    if is_other || (input.level == Some(true) && was_tipped && tips == [None; 2]) {
        let how = if placement.level { "set the figure on its feet" } else { "kept the tilt of the model" };
        what.push(how.into());
    }
    if is_tipped.contains(&true) {
        what.push(match words::tips(placement) {
            None => "took back how the figure was tipped by hand".into(),
            Some(tips) => format!("tipped the figure {tips}"),
        });
    }
    let before = state.recipe.base.clone();
    state.recipe.follow()?;
    what.extend(followed(&before, &state.recipe.base));
    Ok(what.join(", "))
}

/// Puts a new value in the place of an old one. False if there is none, or if it is the same.
pub(crate) fn replaced<T: Clone + PartialEq>(old: &mut T, new: &Option<T>) -> bool {
    let is_new = new.as_ref().is_some_and(|new| new != old);
    if let Some(new) = new {
        old.clone_from(new);
    }
    is_new
}

fn bring(paths: &[PathBuf], work: &Work) -> Result<Vec<Brought>, Refused> {
    work.step(Doing::ReadingPhotos);
    let files = paths.iter().map(|path| files::bring(path)).collect::<Result<_, _>>()?;
    work.go_on()?;
    Ok(files)
}

/// The numbers of the subjects in order, each of them once.
pub(crate) fn checked_subjects(numbers: &[u32], photo: &PhotoFile) -> Result<Vec<u32>, Refused> {
    let found = photo.subjects.len() as u32;
    if numbers.is_empty() || numbers.iter().any(|number| !(1..=found).contains(number)) {
        let photo = &photo.id;
        return Err(match found {
            0 => Refusal::NoSubject.because(format!(
                "No subject was found in {photo}. Give a file with a cut-out: a PNG with transparency."
            )),
            _ => format!("Name subjects of {photo} by their numbers, from 1 to {found}, or give a file.")
                .into(),
        });
    }
    let mut numbers = numbers.to_vec();
    numbers.sort_unstable();
    numbers.dedup();
    Ok(numbers)
}

/// A length in mm that an operation can't do without.
pub(crate) fn needed(name: &'static str, value: Option<f32>, from: f32, to: f32) -> Result<f32, Refused> {
    let told = |value| if name.ends_with("_mm") { mm(value) } else { number(value) };
    let range = format!("between {} and {}", told(from), told(to));
    let why = match value {
        Some(value) if (from..=to).contains(&value) => return Ok(value),
        Some(value) => format!("{name} has to be {range}, not {}.", told(value)),
        None => format!("This action needs {name}, {range}."),
    };
    Err(Refusal::OutOfRange { name, from, to }.because(why))
}

pub(crate) fn checked_name(name: &str, what: &str) -> Result<String, Refused> {
    let name = name.trim();
    match name.chars().count() {
        0 => Err(format!("{what} is empty.").into()),
        1..=60 if !name.chars().any(char::is_control) => Ok(name.into()),
        _ => Err(format!("{what} has to be one line of up to 60 letters.").into()),
    }
}
