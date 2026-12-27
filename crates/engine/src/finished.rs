//! From the present state of a project to its figure and the answers to both questions.

use std::{fs, path::PathBuf, sync::Arc};

use image::{
    GrayImage, RgbImage,
    imageops::{self, FilterType},
};
use miniaturist_colours::{Colours, Filaments, Source, Spread};
use miniaturist_compare::{CompareError, Comparison, PhotoOutline, PhotoResult};
use miniaturist_figure::{Figure, FigureError, Finding, Note, Severity, Step};
use miniaturist_geometry::{Mesh, files};
use miniaturist_photo::Photo;
use tracing::warn;

use crate::{
    Caller, Engine,
    cache::{self, Compared, Counted, Facts, Slot},
    colours::Coat,
    desk::Desk,
    photo_colours::Shown,
    pictures,
    project::{CutOut, ModelFile, PhotoFile, Project},
    refused::Refused,
    repairs::Planned,
    words::{self, sentence},
    work::{Doing, Work},
};

/// A project at one moment, with its figure and the answers to both questions.
pub(crate) struct Finished {
    pub project: Project,
    pub figure: Arc<Figure>,
    pub coat: Coat,
    pub known: Known,
}

/// What is known about the figure of a project without looking at its shape.
pub(crate) struct Known {
    pub slot: Slot,
    pub facts: Facts,
    pub photos: Photos,
    /// If the figure has all its colours, there are none.
    pub filaments: Filaments,
    /// What a person has chosen if the figure has all colours of its raw model or photo.
    pub full: Option<Colours>,
    /// None if nobody has counted it yet.
    pub spread: Option<Spread>,
    /// The app can make colours for the raw model from its photo.
    pub can_colour: bool,
    /// The colours from the photo are there. Set only if [`Self::can_colour`].
    pub has_photo_colours: bool,
    /// What the photo tells about them, if the figure has them. None if nobody has measured it yet.
    pub shown: Option<Shown>,
}

/// Answer to the question "Does it match the photo?".
pub(crate) enum Photos {
    /// No photo with a cut-out is in use.
    None,
    NotCompared,
    /// The cut-out of the photo with this id shows no subject, so nothing could be compared.
    Failed(String),
    Compared {
        /// Ids of the photos, in the order of the results.
        ids: Vec<String>,
        comparison: Comparison,
    },
}

impl Photos {
    /// The comparison looked at the figure before it was turned and got its base. This tells what it found for the
    /// finished one.
    pub fn of(ids: Vec<String>, result: Compared, facts: &Facts) -> Self {
        let mut comparison = match result {
            Ok(comparison) => comparison,
            Err(index) => return ids.into_iter().nth(index).map_or(Self::NotCompared, Self::Failed),
        };
        let way = facts.stand.way();
        for photo in &mut comparison.photos {
            photo.camera.from_world *= way.inverse();
            for place in &mut photo.differences {
                let at = facts.stand.on_finished(place.on_figure);
                // The feet reach into the base, where nobody can look at them.
                place.on_figure = at.with_z(at.z.max(facts.base_top));
            }
        }
        Self::Compared { ids, comparison }
    }
}

impl Known {
    /// The problems of the print check with their ids. An id holds a mark of the figure, so that nobody repairs a
    /// place on one figure that was found on another.
    pub fn problems(&self) -> Vec<(String, &Finding)> {
        let mut problems: Vec<(String, &Finding)> = Vec::new();
        for finding in &self.facts.report.findings {
            let kind = words::problem_id(&finding.kind);
            let number = 1 + problems.iter().filter(|(id, _)| id.starts_with(kind)).count();
            problems.push((format!("{kind}-{number}-{}", self.slot.mark()), finding));
        }
        problems
    }

    /// Number of problems that don't spoil the print.
    pub fn warnings(&self) -> usize {
        let findings = self.facts.report.findings.iter();
        findings.filter(|finding| finding.severity == Severity::Warning).count()
    }

    /// What each photo says about the figure.
    pub fn photo_results(&self) -> impl Iterator<Item = (&str, &PhotoResult)> + Clone {
        let (ids, results) = match &self.photos {
            Photos::Compared { ids, comparison } => (ids.as_slice(), comparison.photos.as_slice()),
            _ => (&[] as _, &[] as _),
        };
        ids.iter().map(String::as_str).zip(results)
    }
}

/// Follows the work on a figure and stops it when nobody needs it any more.
struct Watch<'a> {
    work: &'a Work,
    desk: &'a Desk,
    changes: u64,
}

impl Watch<'_> {
    fn is_outdated(&self) -> bool {
        self.desk.changes() != self.changes
    }

    /// Whether the next step is still wanted.
    fn begins(&self, step: Step) -> bool {
        self.work.step(step.into());
        !self.stopped()
    }

    fn stopped(&self) -> bool {
        self.work.is_over() || self.is_outdated()
    }
}

impl Engine {
    /// The figure of a project as it is now. Makes it if it isn't in the cache, and starts again if the project changes
    /// meanwhile. The caller holds its turn at the desk.
    pub(crate) fn finished(&self, id: &str, desk: &Desk, work: &Work) -> Result<Finished, Refused> {
        loop {
            let watch = Watch { work, desk, changes: desk.changes() };
            let result = self.make(id, &watch);
            work.go_on()?;
            if !watch.is_outdated() {
                return result;
            }
        }
    }

    fn make(&self, id: &str, watch: &Watch) -> Result<Finished, Refused> {
        let project = self.load(id)?;
        let slot = self.slot(id, &project);
        let figure = self.figure(id, &project, &slot, watch)?;
        // Not only after it was made: somebody can have deleted the cache since then.
        if slot.facts().is_none() {
            match slot.keep_figure(&figure) {
                Ok(()) => self.news.tell_change(),
                Err(e) => warn!(%e, "the figure could not be kept in the cache"),
            }
        }
        let facts = Facts::of(&figure);
        let photos = self.compare(id, &project, &figure, &facts, &slot, watch)?;
        if project.state().colours.figure != Source::One {
            watch.work.step(Doing::Colouring);
            self.tone(id, &project, &slot, &|| watch.stopped())?;
        }
        let coat = self.coat(id, &project, &figure, &slot)?;
        slot.tidy(self.slot_before_agents(id, &project).as_ref());
        let shown = self.shown(&project, &slot, &photos, Some(&figure));
        let can_colour = self.can_colour(id, &project);
        let known = Known {
            has_photo_colours: can_colour && self.photo_colours(id, &project).is_some(),
            can_colour,
            shown,
            spread: Some(match &coat {
                Coat::Filaments(print) => print.spread.clone(),
                Coat::Clay | Coat::Full(_) => Spread::single(project.state().recipe.method),
            }),
            filaments: match &coat {
                Coat::Filaments(print) => print.filaments.clone(),
                Coat::Clay | Coat::Full(_) => project.state().filaments(&[]),
            },
            full: in_full(&project),
            slot,
            facts,
            photos,
        };
        Ok(Finished { project, figure, coat, known })
    }

    fn figure(
        &self,
        id: &str,
        project: &Project,
        slot: &Slot,
        watch: &Watch,
    ) -> Result<Arc<Figure>, Refused> {
        let make = || {
            watch.work.step(Doing::ReadingModel);
            let model = self.model(id, project)?;
            let begins = |step| watch.begins(step);
            self.workshop.make(&model, &project.state().recipe, &begins).map_err(no_figure)
        };
        self.figures.get(&slot.folder, || cache::figure(&slot.folder).map_or_else(make, Ok))
    }

    /// Tries out what is planned without saving anything. Returns what finds something to work on. For all problems at once,
    /// it adds what the print check still suggests then: only once a place is thick enough, a thin one beside it may show.
    /// How the figure stands comes first then, because legs are measured where they meet the base.
    pub(crate) fn try_out(
        &self,
        planned: &Planned,
        is_for_all: bool,
        id: &str,
        before: &Finished,
        desk: &Desk,
        work: &Work,
    ) -> Result<Planned, Refused> {
        const ROUNDS: usize = 3;
        let watch = Watch { work, desk, changes: desk.changes() };
        let earlier = before.project.state().recipe.repairs.len();
        let mut done = planned.clone();
        let mut rounds = ROUNDS;
        if is_for_all && done.parts().next().is_some() {
            done.repairs.clear();
            rounds += 1;
        }
        for _ in 0..rounds {
            let mut project = before.project.clone();
            project.edit(&Caller::Person, |_, state| {
                done.carry_out(&mut state.recipe);
                Ok(String::new())
            })?;
            let trial = self.figure(id, &project, &self.slot(id, &project), &watch);
            work.go_on()?;
            if watch.is_outdated() {
                break;
            }
            let trial = trial?;
            let worked = |index| !trial.notes.contains(&Note::RepairWithoutEffect { index });
            let kept = (earlier..).zip(done.repairs).filter(|it| worked(it.0)).map(|it| it.1).collect();
            done.repairs = kept;
            let known = done.count();
            let more = trial.report.findings.iter().filter_map(|finding| finding.suggestion);
            more.filter(|_| is_for_all).for_each(|cure| done.add(cure));
            if done.count() == known {
                break;
            }
        }
        Ok(done)
    }

    /// The raw model in use.
    pub(crate) fn model(&self, id: &str, project: &Project) -> Result<Arc<Mesh>, Refused> {
        self.raw_model(id, project.model().ok_or_else(|| no_model(id))?)
    }

    pub(crate) fn model_file(&self, id: &str, model: &ModelFile) -> PathBuf {
        self.folder(id).join("models").join(&model.file)
    }

    pub(crate) fn raw_model(&self, id: &str, model: &ModelFile) -> Result<Arc<Mesh>, Refused> {
        let path = self.model_file(id, model);
        let unreadable =
            |e: String| Refused::from(sentence(format!("{} can't be read any more: {e}", path.display())));
        self.models.get(&path, || {
            let bytes = fs::read(&path).map_err(|e| unreadable(e.to_string()))?;
            let format = files::Format::detect(&model.file, &bytes)
                .ok_or_else(|| unreadable("unknown format".into()))?;
            files::read(&bytes, format).map_err(|e| unreadable(e.to_string()))
        })
    }

    fn compare(
        &self,
        id: &str,
        project: &Project,
        figure: &Figure,
        facts: &Facts,
        slot: &Slot,
        watch: &Watch,
    ) -> Result<Photos, Refused> {
        let ids = project.compared_photos();
        if ids.is_empty() {
            return Ok(Photos::None);
        }
        if let Some(result) = slot.comparison() {
            return Ok(Photos::of(ids, result, facts));
        }
        watch.work.step(Doing::Comparing);
        let photos = project.photos_in_use().filter(|(_, cut)| !cut.is_empty());
        let masks = photos.map(|(photo, cut)| Ok((self.mask(id, photo, cut)?, photo.focal_35mm)));
        let masks: Vec<_> = masks.collect::<Result<_, Refused>>()?;
        let photos: Vec<_> =
            masks.iter().map(|(mask, focal)| PhotoOutline { mask, focal_35mm: *focal }).collect();
        let result = match self.workshop.compare(&figure.subject, &photos, &|| watch.stopped()) {
            Ok(comparison) => Ok(comparison),
            Err(CompareError::NoSubject(index)) => Err(index),
            Err(error) => return Err(sentence(format!("The comparison didn't work: {error}")).into()),
        };
        match slot.keep_comparison(&result) {
            Ok(()) => self.news.tell_change(),
            Err(e) => warn!(%e, "the comparison could not be kept in the cache"),
        }
        Ok(Photos::of(ids, result, facts))
    }

    /// What is known about a project's figure without any work.
    pub(crate) fn known(&self, id: &str, project: &Project) -> Option<Known> {
        let slot = self.slot(id, project);
        let facts = slot.facts()?;
        let ids = project.compared_photos();
        let photos = match slot.comparison() {
            _ if ids.is_empty() => Photos::None,
            Some(result) => Photos::of(ids, result, &facts),
            None => Photos::NotCompared,
        };
        let (counted, state) = (slot.counted(), project.state());
        let (filaments, spread) = match counted {
            Some(Counted { filaments, spread }) => (filaments, Some(spread)),
            None => {
                let filaments = state.filaments(&[]);
                let is_single = !state.is_split() && filaments.colours.len() == 1;
                (filaments, is_single.then(|| Spread::single(state.recipe.method)))
            }
        };
        let shown = self.shown(project, &slot, &photos, None);
        let can_colour = self.can_colour(id, project);
        let has_photo_colours = can_colour && self.photo_colours(id, project).is_some();
        let full = in_full(project);
        Some(Known { slot, facts, photos, filaments, full, spread, can_colour, has_photo_colours, shown })
    }

    /// The picture of a photo. A cut-out gets a white background, because anything can be hidden in transparent parts.
    pub(crate) fn photo(&self, id: &str, photo: &PhotoFile) -> Result<RgbImage, Refused> {
        let Photo { mut pixels, mask, .. } = self.read_photo(id, &photo.file)?;
        if let Some(mask) = mask {
            pictures::fade(&mut pixels, &mask, 0.0);
        }
        Ok(pixels)
    }

    /// A photo as its file has it, also in transparent parts.
    pub(crate) fn read_photo(&self, id: &str, file: &str) -> Result<Photo, Refused> {
        let bytes = fs::read(self.folder(id).join("photos").join(file)).map_err(|e| e.to_string());
        let photo = bytes.and_then(|bytes| miniaturist_photo::read(&bytes).map_err(|e| e.to_string()));
        photo.map_err(|e| sentence(format!("{file} can't be read any more: {e}")).into())
    }

    /// The shape of the subject in a photo: 255 on it, 0 elsewhere.
    pub(crate) fn mask(&self, id: &str, photo: &PhotoFile, cut_out: &CutOut) -> Result<GrayImage, Refused> {
        Ok(fitted(self.kept_mask(id, photo, cut_out)?, photo))
    }

    /// The same shape in the size for the browser. One that was painted there goes back as it is: resized again and
    /// again, it would change a little with every correction.
    pub(crate) fn shown_mask(
        &self,
        id: &str,
        photo: &PhotoFile,
        cut_out: &CutOut,
    ) -> Result<GrayImage, Refused> {
        let mask = self.kept_mask(id, photo, cut_out)?;
        let is_shown = mask.dimensions() == pictures::shown_size(photo.size).into();
        Ok(if is_shown { mask } else { pictures::shown(&fitted(mask, photo)) })
    }

    /// The same shape in the size in which it is kept. One from the browser can be smaller than the photo.
    fn kept_mask(&self, id: &str, photo: &PhotoFile, cut_out: &CutOut) -> Result<GrayImage, Refused> {
        let numbers = match cut_out {
            CutOut::File(name) => {
                let cut_out = self.read_photo(id, name)?;
                return Ok(cut_out.mask.unwrap_or_else(|| imageops::grayscale(&cut_out.pixels)));
            }
            CutOut::Subjects(numbers) => numbers,
        };
        let mut whole = GrayImage::new(photo.size[0], photo.size[1]);
        for name in numbers.iter().map(|&number| photo.subject_file(number)) {
            let mask = image::open(self.folder(id).join("photos").join(&name));
            let mask = mask.map_err(|e| format!("{name} can't be read any more: {e}."))?.into_luma8();
            whole.iter_mut().zip(mask.iter()).for_each(|(sum, &part)| *sum = part.max(*sum));
        }
        Ok(whole)
    }
}

fn in_full(project: &Project) -> Option<Colours> {
    let state = project.state();
    state.is_full().then(|| state.colours.clone())
}

/// A shape in the size of its photo.
fn fitted(mask: GrayImage, photo: &PhotoFile) -> GrayImage {
    let [width, height] = photo.size;
    if mask.dimensions() == (width, height) {
        return mask;
    }
    imageops::resize(&mask, width, height, FilterType::Triangle)
}

/// Why no figure was made.
fn no_figure(error: FigureError) -> Refused {
    let why = match &error {
        FigureError::Stopped => return "It was stopped.".into(),
        FigureError::Model(why) => why.clone(),
        FigureError::OffBase => {
            format!("{error} set_base(automatic=[\"base\"]) puts the base back under the feet.")
        }
        _ => error.to_string(),
    };
    Refused::from(error).retold(|_| sentence(format!("No figure comes out of it: {why}")))
}

/// Why something that needs a figure can't be done yet.
pub(crate) fn no_model(id: &str) -> String {
    format!(
        "{id} has no 3D model yet. make_drafts makes one from a photo, or add_files takes one (PLY, STL, OBJ, GLB or 3MF)."
    )
}
