//! Colours from the photo that a 3D model was made from. They lie beside the model, one file for each attempt, and the model
//! itself stays as it is. The app brings them to the tone of the photo. What the photo doesn't show is a guess.

use std::{cell::Cell, fs, sync::Arc};

use miniaturist_colours::{Source, Tone, onto, share_seen};
use miniaturist_compare::PhotoOutline;
use miniaturist_figure::{Figure, Recipe, Stand};
use miniaturist_geometry::{
    Mesh,
    files::{Format, read},
    glam::{Affine3A, Vec2, Vec3},
    picture::Camera,
};
use tracing::warn;

use crate::{
    Caller, Engine,
    cache::{Slot, figure},
    drafts::cant_save,
    files::add_colours,
    finished::Photos,
    helper::{MODEL_PLY, Task},
    project::{MadeFrom, ModelFile, Project},
    refused::{Refusal, Refused},
    work::{Doing, Work},
};

/// Farther beside the photo's side than this, in degrees, one mostly sees what the photo doesn't show. Chosen by eye.
const BESIDE: f32 = 60.0;

/// How a model without colours can get some.
pub(crate) const NO_PHOTO: &str = "Only 3D models that were made here from a photo can get its colours.";

/// What the photo tells about colours that were made from it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    /// Id of the photo.
    pub photo: String,
    /// How much of the figure's surface it shows, from 0 to 1, and from where, as a direction of length 1 on the finished
    /// figure. None if the comparison didn't find the side that the photo shows.
    pub side: Option<(f32, Vec3)>,
    /// Whether the colours have the tone of the photo. Not if the app didn't find the photo's side on the raw model.
    pub has_its_tone: bool,
}

impl Shown {
    /// Whether most of what one sees from a side is a guess. Both numbers in degrees, as for a picture.
    pub fn is_guess(&self, turn: f32, tilt: f32) -> bool {
        let Some((_, from)) = self.side else { return true };
        let ((sin, cos), (up, along)) = (turn.to_radians().sin_cos(), tilt.to_radians().sin_cos());
        Vec3::new(sin * along, -cos * along, up).angle_between(from) > BESIDE.to_radians()
    }
}

impl Engine {
    /// Whether the app can make colours for the model in use.
    pub(crate) fn can_colour(&self, id: &str, project: &Project) -> bool {
        self.made_model(id, project).is_some()
    }

    /// The model in use, if the app has made it from a photo and still knows how.
    fn made_model<'a>(&self, id: &str, project: &'a Project) -> Option<(&'a ModelFile, &'a MadeFrom)> {
        let model = project.model()?;
        let origin = self.model_file(id, model).with_file_name(model.origin_file());
        model.made_from.as_ref().filter(|_| origin.is_file()).map(|from| (model, from))
    }

    /// The attempt at colours that comes first for the model in use: the chosen one, or else the last.
    pub(crate) fn photo_colours(&self, id: &str, project: &Project) -> Option<u8> {
        let model = project.model()?;
        let is_there =
            |attempt| self.model_file(id, model).with_file_name(model.colours_file(attempt)).is_file();
        let chosen = match project.state().colours.figure {
            Source::Photo(attempt) => Some(attempt).filter(|&attempt| is_there(attempt)),
            _ => None,
        };
        chosen.or_else(|| self.last_attempt(id, model))
    }

    /// The number of the last attempt at colours for a model.
    pub(crate) fn last_attempt(&self, id: &str, model: &ModelFile) -> Option<u8> {
        let start = model.colours_file(0).trim_end_matches('0').to_owned();
        let files = fs::read_dir(self.folder(id).join("models")).ok()?.flatten();
        files.filter_map(|file| file.file_name().to_str()?.strip_prefix(&start)?.parse().ok()).max()
    }

    /// The colours from one attempt, one for each point of the raw model as [`Engine::raw_model`] reads it.
    pub(crate) fn read_colours(
        &self,
        id: &str,
        project: &Project,
        attempt: u8,
        points: usize,
    ) -> Result<Vec<[u8; 3]>, Refused> {
        let file = project.model().map(|model| model.colours_file(attempt)).unwrap_or_default();
        let bytes = fs::read(self.folder(id).join("models").join(&file)).unwrap_or_default();
        if bytes.len() != 3 * points {
            return Err(format!(
                "The colours in {file} are damaged or gone. set_colours(other_try=true) makes new ones, and \
                 set_colours(figure=\"one\") goes on without them."
            )
            .into());
        }
        Ok(bytes.as_chunks().0.to_vec())
    }

    /// The number of an attempt at colours for the model in use. Makes one if there is none yet, or in any case if it has to be
    /// an `other` one. The model stays in use as it is meanwhile, and everything else can be done with the project.
    pub(crate) fn make_colours(
        &self,
        id: &str,
        project: &Project,
        other: bool,
        by: &Caller,
        work: &Work,
    ) -> Result<u8, Refused> {
        let (model, _) = self.made_model(id, project).ok_or(NO_PHOTO)?;
        let known = || self.photo_colours(id, project).filter(|_| !other);
        if let Some(attempt) = known() {
            return Ok(attempt);
        }
        self.agree_to_load(id, project, true, by, work)?;
        self.load_ai_model(true, work)?;
        let desk = self.desk(id);
        let _my_turn = self.turn_to_draft(&desk, work)?;
        // Somebody else may have made some meanwhile.
        if let Some(attempt) = known() {
            return Ok(attempt);
        }
        let attempt = self.last_attempt(id, model).map_or(Some(0), |last| last.checked_add(1));
        let attempt = attempt.ok_or("There are enough attempts at the colours of this 3D model.")?;
        self.colour(id, project, attempt, work).map_err(|refused| match refused.reason {
            Refusal::Other | Refusal::NoShape => Refusal::NoColours.because(refused.text),
            _ => refused,
        })?;
        Ok(attempt)
    }

    fn colour(&self, id: &str, project: &Project, attempt: u8, work: &Work) -> Result<(), Refused> {
        let (model, from) = self.made_model(id, project).ok_or(NO_PHOTO)?;
        let photo = project.photos.iter().find(|photo| photo.id == from.photo).ok_or("The photo is gone.")?;
        let bench = self.bench(work)?;
        work.step(Doing::ReadingPhotos);
        let picture = self.cut_out_file(id, photo, &from.cut_out, &bench)?;
        let origin = self.model_file(id, model).with_file_name(model.origin_file());
        let into = bench.0.join("coloured");
        let desk = self.desk(id);
        let seen = Cell::new(None);
        let is_wanted = || {
            if seen.replace(Some(desk.changes())) == Some(desk.changes())
                || self.load(id)?.model() == Some(model)
            {
                return Ok(());
            }
            Err(Refusal::Changed
                .because("Another 3D model is in use meanwhile, so the colours don't fit it."))
        };
        let task = Task::Colour { picture, origin, attempt, into: into.clone() };
        self.make_from_photo(task, Doing::MakingColours, [None; 2], work, &is_wanted)?;
        let bytes = fs::read(into.join(MODEL_PLY)).map_err(cant_save)?;
        let coloured = read(&bytes, Format::Ply).ok().filter(|mesh| !mesh.colors.is_empty());
        let coloured = coloured.ok_or("The AI model gave no colours.")?;
        let colours = onto(&self.raw_model(id, model)?.positions, &coloured);
        add_colours(colours.as_flattened(), &self.folder(id), model, attempt)?;
        self.news.tell_change();
        Ok(())
    }

    /// What brings the colours of a raw model to the tone of the photo that it was made from. None if they don't come from a
    /// photo, or if nobody can tell which side it shows. It is measured once: neither repairs nor another height change it.
    pub(crate) fn tone(
        &self,
        id: &str,
        project: &Project,
        slot: &Slot,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<Option<Tone>>, Refused> {
        let (Some(file), Source::Photo(attempt)) = (&slot.tone, project.state().colours.figure) else {
            return Ok(Arc::default());
        };
        self.tones.get(file, || {
            if let Some(tone) = slot.tone() {
                return Ok(tone);
            }
            let tone = self.measure_tone(id, project, attempt, stopped)?;
            match slot.keep_tone(tone.as_ref()) {
                Ok(()) => self.news.tell_change(),
                Err(e) => warn!(%e, "the tone of the photo could not be kept in the cache"),
            }
            Ok(tone)
        })
    }

    fn measure_tone(
        &self,
        id: &str,
        project: &Project,
        attempt: u8,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Option<Tone>, Refused> {
        let made = project.model().and_then(|model| Some((model, model.made_from.as_ref()?)));
        let Some((model, from)) = made else { return Ok(None) };
        let photo = project.photos.iter().find(|photo| photo.id == from.photo).ok_or("The photo is gone.")?;
        let raw = self.raw_model(id, model)?;
        let colours = self.read_colours(id, project, attempt, raw.positions.len())?;

        // The figure as it comes out of the model by itself, and only this photo with the outline that the model was made from.
        // In most projects, that has been compared already.
        let mut first = project.clone();
        let mut state = first.state().clone();
        // The strands of a shaggy coat are joined as the print method needs it.
        let by_itself = Recipe { method: state.recipe.method, ..Recipe::default() };
        if state.recipe.in_photo() != by_itself {
            state.recipe = by_itself;
        }
        state.cut_outs = [(from.photo.clone(), from.cut_out.clone())].into();
        first.change(&Caller::Person, String::new(), state);
        let slot = self.slot(id, &first);
        let known = self.figures.known(&slot.folder).or_else(|| figure(&slot.folder).map(Arc::new));
        let figure = match known {
            Some(figure) => figure,
            None => {
                let made = self.workshop.make(&raw, &first.state().recipe, &|_| !stopped());
                Arc::new(made.map_err(|e| Refused::from(e.to_string()))?)
            }
        };
        let mask = self.mask(id, photo, &from.cut_out)?;
        let compared = slot.comparison().unwrap_or_else(|| {
            let outline = [PhotoOutline { mask: &mask, focal_35mm: photo.focal_35mm }];
            self.workshop.compare(&figure.subject, &outline, stopped).map_err(|_| 0)
        });
        if stopped() {
            return Err("It was stopped.".into());
        }
        let result = compared.ok().and_then(|mut comparison| comparison.photos.pop());
        let Some(result) = result.filter(|result| result.verdict.is_clear()) else { return Ok(None) };

        let mut shape = Mesh::new(raw.positions.clone(), raw.triangles.clone());
        let Stand { from_model, height_mm, .. } = figure.stand;
        shape.transform(Affine3A::from_scale(Vec3::splat(height_mm)) * from_model);
        let picture = self.photo(id, photo)?;
        // At the outline, the colours of the background mix in.
        let color = |at: Vec2| {
            let [x, y] = at.to_array().map(|along| if along < 0.0 { u32::MAX } else { along as u32 });
            mask.get_pixel_checked(x, y).filter(|pixel| pixel[0] >= 250)?;
            picture.get_pixel_checked(x, y).map(|pixel| pixel.0)
        };
        Ok(Tone::measure(&shape, &colours, &result.camera, color))
    }

    /// What the photo tells about the colours of a figure, if they come from it. None if nobody has compared or measured yet;
    /// with the `figure`, it is measured now.
    pub(crate) fn shown(
        &self,
        project: &Project,
        slot: &Slot,
        photos: &Photos,
        figure: Option<&Figure>,
    ) -> Option<Shown> {
        let from = project.model()?.made_from.as_ref()?;
        if !matches!(project.state().colours.figure, Source::Photo(_)) {
            return None;
        }
        let photo = from.photo.clone();
        if matches!(photos, Photos::NotCompared) {
            return None;
        }
        let known = slot.tone.as_ref().and_then(|file| self.tones.known(file));
        let has_its_tone =
            known.map_or_else(|| slot.tone().map(|it| it.is_some()), |it| Some(it.is_some()))?;
        let Some(camera) = clear_camera(photos, &photo) else {
            return Some(Shown { photo, side: None, has_its_tone });
        };
        let share = slot.seen().or_else(|| {
            let figure = figure?;
            let share = share_seen(&figure.finished, &figure.pieces, &camera);
            match slot.keep_seen(share) {
                Ok(()) => self.news.tell_change(),
                Err(e) => warn!(%e, "how much the photo shows could not be kept in the cache"),
            }
            Some(share)
        })?;
        let back = camera.from_world.inverse().transform_vector3(Vec3::Z).normalize_or(Vec3::NEG_Y);
        Some(Shown { photo, side: Some((share, back)), has_its_tone })
    }
}

/// From where a photo was taken, if the comparison is sure of that.
fn clear_camera(photos: &Photos, photo: &str) -> Option<Camera> {
    let Photos::Compared { ids, comparison } = photos else { return None };
    let (_, result) = ids.iter().zip(&comparison.photos).find(|(id, _)| *id == photo)?;
    result.verdict.is_clear().then_some(result.camera)
}
