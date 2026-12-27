//! From a photo to a 3D model: a few quick drafts to choose from, then the finished model from one of them.

use std::{
    cell::Cell,
    fs::{self, File},
    path::{Path, PathBuf},
    time::SystemTime,
};

use image::{Rgba, RgbaImage};
use miniaturist_compare::PhotoOutline;
use miniaturist_figure::{Recipe, loose_share, stance};
use miniaturist_generate::VERSION;
use miniaturist_geometry::{
    Mesh, files as shapes,
    glam::{Affine3A, Vec3},
};
use schemars::JsonSchema;
use serde::{Serialize, de::IgnoredAny};
use serde_json::json;
use tracing::warn;

use crate::{
    Answer, Caller, Engine, Picture,
    cache::DRAFTS,
    disk::{fingerprint, write_whole},
    facts,
    files::add_made_model,
    finished::Finished,
    helper::{DRAFT, MODEL_PLY, ORIGIN, Task},
    next::{Next, sentence},
    operations::{FigureColours, FinishDraft, MakeDrafts, SetColours},
    pictures::{self, Side, View},
    project::{CutOut, MadeFrom, PhotoFile, Project},
    refused::{Refusal, Refused},
    words::{self, list},
    work::{Asks, Doing, Work},
};

/// How many drafts are made at a time. Some of them have a serious fault, such as a leg too many.
const ROUND: usize = 3;

/// Beside a draft: from where its photo shows it, in degrees around it.
const SEEN_FROM: &str = "seen-from.json";

/// Beside a draft: the version of the generator that made it. The oldest drafts have none: that was version 1.
const MADE_BY: &str = "version";

/// Beside a draft: the surface of its largest loose piece as a share of the body's. The oldest drafts have none.
const LOOSE: &str = "loose.json";
/// Smaller loose pieces aren't worth a word.
const LEAST_LOOSE: f64 = 0.01;

/// A draft from four sides.
const FOUR_SIDES: &str = "four-sides.png";

/// Sets of drafts that stay in a project. Every other outline has its own.
const KEPT_SETS: usize = 3;

/// The drafts from one photo with one outline. They lie in the cache: the same number gives the same draft again.
#[derive(Clone)]
pub(crate) struct DraftSet {
    /// Id of the photo.
    pub photo: String,
    cut_out: CutOut,
    folder: PathBuf,
}

/// A quick 3D model that shows what the finished one would be like.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct DraftFact {
    /// Counts the drafts of a photo with one outline.
    pub number: u32,
    /// Stands for this draft and no other. Names it for "finish_draft" and in the addresses of its picture and shape.
    pub id: String,
    /// Id of the photo that it was made from.
    pub photo: String,
    /// Id of the finished 3D model that was made from it. None if nobody has finished it yet.
    pub model: Option<String>,
    /// How large the largest piece is that doesn't touch the body: its surface in percent of the body's. Measured. The
    /// figure leaves this piece out. If it is missing here, that doesn't mean that the draft is sound: extra or missing
    /// legs, tails, ears and jaws aren't noticed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loose_percent: Option<f64>,
}

/// What "make_drafts" answers.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Drafts {
    /// Id of the project.
    pub project: String,
    pub drafts: Vec<DraftFact>,
    /// What makes sense next.
    pub next: Vec<Next>,
}

impl DraftSet {
    /// `folder` is the one of the project.
    fn of(folder: &Path, photo: &PhotoFile, cut_out: &CutOut) -> Self {
        // The 1 was the version of the generator once. It stays, so that older drafts are still found.
        let name = fingerprint(format!("{:?}", (1, &photo.file, cut_out)));
        let folder = folder.join("cache").join(DRAFTS).join(name);
        Self { photo: photo.id.clone(), cut_out: cut_out.clone(), folder }
    }

    /// Numbers of the drafts that are there.
    pub fn numbers(&self) -> Vec<u32> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut numbers: Vec<_> =
            entries.filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok()).collect();
        numbers.sort_unstable();
        numbers
    }

    pub fn facts(&self, project: &Project) -> Vec<DraftFact> {
        let fact = |number| DraftFact {
            number,
            id: self.id_of(number),
            photo: self.photo.clone(),
            model: self.finished(number, project),
            loose_percent: self.loose(number).map(|share| 100.0 * share),
        };
        self.numbers().into_iter().map(fact).collect()
    }

    fn id_of(&self, number: u32) -> String {
        format!("{}-{number}", self.folder.file_name().unwrap_or_default().display())
    }

    fn origin(&self, number: u32) -> MadeFrom {
        let version = fs::read_to_string(self.draft(number).join(MADE_BY)).ok();
        let version = version.and_then(|version| version.trim().parse().ok()).unwrap_or(1);
        MadeFrom { photo: self.photo.clone(), cut_out: self.cut_out.clone(), draft: number, version }
    }

    /// Id of the finished model from a draft, if the project has it.
    fn finished(&self, number: u32, project: &Project) -> Option<String> {
        let origin = self.origin(number);
        let model = project.models.iter().find(|model| model.made_from.as_ref() == Some(&origin));
        model.map(|model| model.id.clone())
    }

    /// The share of a loose piece that is worth a word, see [`LOOSE`].
    fn loose(&self, number: u32) -> Option<f64> {
        let text = fs::read(self.draft(number).join(LOOSE)).ok()?;
        serde_json::from_slice(&text).ok().filter(|share| *share >= LEAST_LOOSE)
    }

    fn draft(&self, number: u32) -> PathBuf {
        self.folder.join(number.to_string())
    }

    /// Fails if a draft can't be read any more, and removes it, so that the next round makes it again.
    fn check(&self, number: u32) -> Result<(), Refused> {
        let folder = self.draft(number);
        let read = |name| fs::read(folder.join(name)).unwrap_or_default();
        let has_shape = || {
            folder.join(FOUR_SIDES).exists() || shapes::read(&read(MODEL_PLY), shapes::Format::Ply).is_ok()
        };
        if serde_json::from_slice::<IgnoredAny>(&read(DRAFT)).is_ok() && has_shape() {
            return Ok(());
        }
        warn!(number, "a draft was damaged and is removed");
        let _ = fs::remove_dir_all(&folder);
        Err(damaged())
    }

    /// Makes this the set that the project shows.
    fn use_now(&self) {
        let _ = File::open(&self.folder).and_then(|folder| folder.set_modified(SystemTime::now()));
    }

    fn last_use(&self) -> Option<SystemTime> {
        self.folder.metadata().ok()?.modified().ok()
    }

    /// Removes the sets of a project that nobody has used for longest.
    fn tidy(&self) {
        let sets =
            self.folder.parent().and_then(|all| fs::read_dir(all).ok()).into_iter().flatten().flatten();
        let mut sets: Vec<_> =
            sets.filter_map(|set| Some((set.metadata().ok()?.modified().ok()?, set.path()))).collect();
        sets.sort_by(|a, b| b.cmp(a));
        for (_, folder) in sets.iter().skip(KEPT_SETS) {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// A folder for unfinished files. It goes when this is dropped.
pub(crate) struct Bench(pub PathBuf);

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Engine {
    /// The drafts that a person can choose from: those made or asked for last, as long as their outline is in use.
    pub(crate) fn drafts(&self, id: &str, project: &Project) -> Option<DraftSet> {
        self.draft_sets(id, project).max_by_key(DraftSet::last_use)
    }

    /// The sets of drafts whose outline is in use.
    fn draft_sets(&self, id: &str, project: &Project) -> impl Iterator<Item = DraftSet> {
        let folder = self.folder(id);
        let sets =
            project.cut_out_photos().map(move |(photo, cut_out)| DraftSet::of(&folder, photo, cut_out));
        sets.filter(|set| !set.numbers().is_empty())
    }

    /// The draft that somebody means, by its id or by its number.
    fn named_draft(&self, id: &str, project: &Project, name: &str) -> Result<(DraftSet, u32), Refused> {
        let all = self.draft_sets(id, project).flat_map(|set| {
            let numbers = set.numbers().into_iter();
            numbers.map(move |number| (set.clone(), number))
        });
        let mut meant: Vec<_> = all
            .filter(|(set, number)| [set.id_of(*number), number.to_string()].contains(&name.into()))
            .collect();
        if meant.len() > 1 {
            let ids = meant.iter().map(|(set, number)| format!("{} from {}", set.id_of(*number), set.photo));
            return Err(format!(
                "Several photos have a draft {name}. Name the one you mean by its id: {}.",
                list(ids)
            )
            .into());
        }
        meant.pop().ok_or_else(|| {
            Refusal::Changed.because(format!(
                "There is no draft {name} in {id}. make_drafts shows those that are there, and makes them."
            ))
        })
    }

    /// What makes sense next in a project without a 3D model.
    pub(crate) fn way_to_model(&self, id: &str, project: &Project) -> Next {
        match (project.photos_in_use().next(), project.cut_out_photos().next()) {
            (None, _) => Next::AddModel,
            _ if self.ai.check_computer().is_err() => Next::AddModel,
            (Some((photo, _)), None) => Next::GiveCutOut { photo: photo.id.clone() },
            _ if self.drafts(id, project).is_some() => Next::ChooseDraft,
            _ => Next::MakeDrafts,
        }
    }

    pub(crate) fn make_drafts(
        &self,
        input: &MakeDrafts,
        by: &Caller,
        work: &Work,
    ) -> Result<Answer, Refused> {
        let id = &input.project;
        let project = self.load(id)?;
        work.belongs_to(id);
        let (photo, cut_out) = chosen_photo(&project, input.photo.as_deref())?;
        let set = DraftSet::of(&self.folder(id), photo, cut_out);
        for number in set.numbers() {
            // Without a damaged one, there is a gap for this round to fill.
            let _ = set.check(number);
        }
        let wanted = || -> Vec<u32> {
            let there = set.numbers();
            let new = (1..).filter(|number| !there.contains(number));
            if input.more {
                new.take(ROUND).collect()
            } else {
                new.take_while(|n| *n <= ROUND as u32).collect()
            }
        };
        if !wanted().is_empty() {
            // Before its turn: while an agent's question is open, the person can make them at once.
            self.agree_to_load(id, &project, false, by, work)?;
            self.load_ai_model(false, work)?;
            let desk = self.desk(id);
            let _my_turn = self.turn_to_draft(&desk, work)?;
            self.make_missing(id, photo, cut_out, &set, &wanted(), work)?;
        }
        set.use_now();
        set.tidy();
        self.news.tell_change();

        work.step(Doing::Drawing);
        let numbers = set.numbers();
        let pictures =
            numbers.iter().map(|&number| self.draft_picture(&set, number)).collect::<Result<_, _>>()?;
        let loose = numbers.iter().filter_map(|&number| {
            let percent = 100.0 * set.loose(number)?;
            Some(format!(
                "\nA large piece of draft {number} is loose ({percent:.0} % of its surface). The figure would leave it out."
            ))
        });
        let text = format!(
            "{id} has {} drafts from {}: {}.{}\nNext: {}",
            numbers.len(),
            set.photo,
            list(&numbers),
            loose.collect::<String>(),
            sentence(&Next::ChooseDraft)
        );
        let data = Drafts { project: id.clone(), drafts: set.facts(&project), next: vec![Next::ChooseDraft] };
        Ok(Answer { text, data: facts::data(data), pictures, ..Answer::default() })
    }

    fn make_missing(
        &self,
        id: &str,
        photo: &PhotoFile,
        cut_out: &CutOut,
        set: &DraftSet,
        wanted: &[u32],
        work: &Work,
    ) -> Result<(), Refused> {
        let Some(&last) = wanted.last() else { return Ok(()) };
        let bench = self.bench(work)?;
        work.step(Doing::ReadingPhotos);
        let picture = self.cut_out_file(id, photo, cut_out, &bench)?;
        let (desk, seen) = (self.desk(id), Cell::new(None));
        let is_wanted = || {
            if seen.replace(Some(desk.changes())) == Some(desk.changes()) {
                return Ok(());
            }
            let now = self.load(id)?;
            let is_same = now.state().cut_outs.get(&photo.id) == Some(cut_out);
            let text =
                "The outline was changed meanwhile, so these drafts don't fit it any more. Make them again.";
            if is_same { Ok(()) } else { Err(Refusal::Changed.because(text)) }
        };
        for (i, &number) in wanted.iter().enumerate() {
            let into = bench.0.join(number.to_string());
            let task = Task::Draft { picture: picture.clone(), seed: number, into: into.clone() };
            let drafts = [Some(number), Some(last)];
            self.make_from_photo(task, Doing::Drafting, drafts, work, &is_wanted)?;
            fs::write(into.join(MADE_BY), VERSION.to_string()).map_err(cant_save)?;
            let shape = read_shape(&into)?;
            fs::write(into.join(LOOSE), json!(loose_share(&shape)).to_string()).map_err(cant_save)?;
            if let Some(from) = self.seen_from(id, photo, cut_out, &shape, work)? {
                fs::write(into.join(SEEN_FROM), json!(from).to_string()).map_err(cant_save)?;
            }
            let place = || {
                fs::create_dir_all(&set.folder)?;
                fs::rename(&into, set.draft(number))
            };
            place().map_err(cant_save)?;
            work.done(&format!("Made so far: draft {}.", list(&wanted[..=i])));
            self.news.tell_change();
        }
        Ok(())
    }

    pub(crate) fn finish_draft(
        &self,
        input: &FinishDraft,
        by: &Caller,
        work: &Work,
    ) -> Result<Answer, Refused> {
        let id = &input.project;
        let project = self.load(id)?;
        work.belongs_to(id);
        let (set, number) = self.named_draft(id, &project, &input.draft)?;
        set.use_now();
        let photo = project.cut_out_photos().find(|(photo, _)| photo.id == set.photo);
        let (photo, cut_out) = photo.ok_or("The photo is gone.")?;
        let what = |had_repairs| {
            let without = words::without_repairs(had_repairs);
            format!("made the 3D model from draft {number} of {}{without}", set.photo)
        };
        let known = set.finished(number, &project);
        if known.is_none() {
            set.check(number)?;
        }
        if *by == Caller::Person {
            self.set_with_colours(input.colours);
        }
        let model = project.models.iter().find(|model| Some(&model.id) == known.as_ref());
        let makes_colours = input.colours && model.is_none_or(|model| self.last_attempt(id, model).is_none());
        // Only one question for everything, before anything is done.
        if known.is_none() || makes_colours {
            self.agree_to_load(id, &project, makes_colours, by, work)?;
        }
        // Not before somebody has agreed: an agent's question alone stops nothing.
        self.works.stop_operation(
            "make_drafts",
            id,
            &format!("Draft {number} was chosen, so no more are needed."),
        );
        if known.as_ref() != project.model().map(|model| &model.id) {
            let why =
                format!("Draft {number} was chosen, so the colours of the other 3D model aren't needed.");
            self.works.stop_beside(id, &why);
        }
        let use_known = |name: String| {
            self.change(id, by, work, |project, state| {
                let model =
                    project.models.iter().find(|model| model.id == name).ok_or("The model is gone.")?;
                Ok(what(state.use_model(model)))
            })
        };
        let done = if let Some(model) = known {
            use_known(model)?
        } else {
            if !self.ai.is_there() {
                self.load_ai_model(input.colours, work)?;
            }
            let desk = self.desk(id);
            let _my_turn = self.turn_to_draft(&desk, work)?;
            // Somebody else may have finished the same one meanwhile.
            if let Some(model) = set.finished(number, &self.load(id)?) {
                use_known(model)?
            } else {
                let bench = self.bench(work)?;
                work.step(Doing::ReadingPhotos);
                let picture = self.cut_out_file(id, photo, cut_out, &bench)?;
                let (draft, into) = (set.draft(number).join(DRAFT), bench.0.join("finished"));
                let task = Task::Finish { picture, draft, into: into.clone() };
                self.make_from_photo(task, Doing::Finishing, [Some(number), None], work, &|| Ok(()))?;
                let read = |name| fs::read(into.join(name)).map_err(cant_save);
                let files = [read(MODEL_PLY)?, read(ORIGIN)?];
                let shape = read_shape(&into)?;
                let from = self.seen_from(id, photo, cut_out, &shape, work)?;
                let size = shape.bounds().map_or(Vec3::ZERO, |bounds| bounds.size());
                let turn = from.map(|from| facts::front_turn(from, size.truncate().into()));
                self.change(id, by, work, |project, state| {
                    let model = add_made_model(set.origin(number), &files, turn, &self.folder(id), project)?;
                    Ok(what(state.use_model(model)))
                })?
            }
        };
        if input.colours {
            work.done(&done);
            // The figure is there without its colours meanwhile, and stays if they don't work out.
            self.outcome(id, work, &done, |_| Ok(Vec::new()))?;
            let photo =
                SetColours { project: id.clone(), figure: Some(FigureColours::Photo), ..Default::default() };
            let colour = || {
                if makes_colours {
                    work.beside(true);
                    self.load_ai_model(true, work)?;
                }
                self.choose_colours(&photo, by, work)
            };
            let coloured = colour().map_err(|refused| {
                refused.retold(|why| {
                    format!(
                        "The figure is there, but without the colours from the photo. {why} \
                         set_colours(figure=\"photo\") tries again."
                    )
                })
            })?;
            return self.outcome(id, work, &words::lines([done, coloured]), Finished::coloured);
        }
        self.outcome(id, work, &done, |_| Ok(Vec::new()))
    }

    /// From where a photo shows a shape as [`read_shape`] returns it, in degrees around it. This only decides how somebody
    /// sees it first, so the best guess is good enough. None if the photo wasn't taken from the side.
    fn seen_from(
        &self,
        id: &str,
        photo: &PhotoFile,
        cut_out: &CutOut,
        shape: &Mesh,
        work: &Work,
    ) -> Result<Option<f32>, Refused> {
        let mut figure = shape.clone();
        figure.transform(Affine3A::from_scale(Vec3::splat(Recipe::default().height_mm)));
        let mask = self.mask(id, photo, cut_out)?;
        let photos = [PhotoOutline { mask: &mask, focal_35mm: photo.focal_35mm }];
        let compared = self.workshop.compare(&figure, &photos, &|| work.is_over());
        work.go_on()?;
        let camera = compared.ok().and_then(|mut compared| compared.photos.pop()).map(|photo| photo.camera);
        Ok(camera.filter(facts::stands_in).map(|camera| facts::seen_from(&camera)))
    }

    /// Makes sure that this computer has what it needs for a 3D model, or for its colours too. If something of the AI model has
    /// to be loaded for it, a person has to agree to that first if an agent asks for it.
    pub(crate) fn agree_to_load(
        &self,
        id: &str,
        project: &Project,
        with_colours: bool,
        by: &Caller,
        work: &Work,
    ) -> Result<(), Refused> {
        self.ai.check_computer()?;
        let Some(bytes) = self.ai.check_disk(with_colours)? else { return Ok(()) };
        let (name, with_licence) = (project.name.clone(), !self.ai.is_there());
        let asks = Asks { name, load_bytes: Some(bytes), with_licence, ..Asks::default() };
        self.confirm(id, project, by, work, asks).map(drop)
    }

    pub(crate) fn bench(&self, work: &Work) -> Result<Bench, Refused> {
        let folder = self.hidden_folder(work);
        fs::create_dir(&folder).map_err(cant_save)?;
        Ok(Bench(folder))
    }

    /// Writes the photo with its outline as transparency, as the AI model wants it.
    pub(crate) fn cut_out_file(
        &self,
        id: &str,
        photo: &PhotoFile,
        cut_out: &CutOut,
        bench: &Bench,
    ) -> Result<PathBuf, Refused> {
        let (pixels, mask) = (self.read_photo(id, &photo.file)?.pixels, self.mask(id, photo, cut_out)?);
        let picture = RgbaImage::from_fn(pixels.width(), pixels.height(), |x, y| {
            let [red, green, blue] = pixels.get_pixel(x, y).0;
            Rgba([red, green, blue, mask.get_pixel(x, y).0[0]])
        });
        let file = bench.0.join("cut-out.png");
        fs::write(&file, pictures::png(picture)?).map_err(cant_save)?;
        Ok(file)
    }

    /// A draft from four sides, as an agent has to see it to count its legs.
    fn draft_picture(&self, set: &DraftSet, number: u32) -> Result<Picture, Refused> {
        let file = set.draft(number).join(FOUR_SIDES);
        if !file.exists() {
            let picture = View::of(&self.draft_shape(&set.draft(number))?)?.from(&Side::four());
            write_whole(&file, &pictures::png(picture)?).map_err(cant_save)?;
        }
        Ok(Picture { name: format!("draft {number}"), file })
    }

    /// The shape in the folder of a draft, see [`read_shape`]. A damaged draft goes, so that the next round makes it again.
    pub(crate) fn draft_shape(&self, folder: &Path) -> Result<Mesh, Refused> {
        read_shape(folder).inspect_err(|_| {
            warn!(folder = %folder.display(), "a draft was damaged and is removed");
            let _ = fs::remove_dir_all(folder);
            self.news.tell_change();
        })
    }

    /// The folder of a draft by its id, see [`DraftFact`].
    pub(crate) fn draft_folder(&self, id: &str, draft: &str) -> Result<PathBuf, Refused> {
        let found = self.draft_sets(id, &self.load(id)?).find_map(|set| {
            set.numbers().into_iter().find(|&number| set.id_of(number) == draft).map(|it| set.draft(it))
        });
        found.ok_or_else(|| format!("There is no draft \"{draft}\" in {id} any more.").into())
    }
}

/// The shape of a draft or of a finished model, one unit high. It stands like the figure that would come out of it, and the
/// side that the photo shows faces the viewer. The AI model turns each one another way, and then nobody could compare them.
pub(crate) fn read_shape(folder: &Path) -> Result<Mesh, Refused> {
    let bytes = fs::read(folder.join(MODEL_PLY)).map_err(|_| damaged())?;
    let mut shape = shapes::read(&bytes, shapes::Format::Ply).map_err(|_| damaged())?;
    if let Some(way) = stance(&shape) {
        shape.transform(way);
    }
    let from = fs::read(folder.join(SEEN_FROM)).ok();
    if let Some(from) = from.and_then(|text| serde_json::from_slice::<f32>(&text).ok()) {
        shape.transform(Affine3A::from_rotation_z(-from.to_radians()));
    }
    Ok(shape)
}

fn damaged() -> Refused {
    "The draft was damaged, so it was removed. make_drafts makes it again.".into()
}

/// The photo that is named, or the only one that a 3D model can be made from.
fn chosen_photo<'a>(
    project: &'a Project,
    name: Option<&str>,
) -> Result<(&'a PhotoFile, &'a CutOut), Refused> {
    if project.photos_in_use().next().is_none() {
        return Err("There is no photo yet. add_files takes one.".into());
    }
    let mut photos = project.cut_out_photos().filter(|(photo, _)| name.is_none_or(|name| name == photo.id));
    match (photos.next(), photos.next()) {
        (Some(photo), None) => Ok(photo),
        (Some(_), Some(_)) => Err(format!(
            "Name the photo that shows all of the subject best: {}.",
            words::list(project.compared_photos())
        )
        .into()),
        (None, _) => Err(match name.filter(|name| !project.photos_in_use().any(|(it, _)| it.id == *name)) {
            Some(name) => format!("There is no photo \"{name}\" in this project.").into(),
            None => Refusal::NoSubject
                .because("No subject was found in the photo. Give it a cut-out first (cut_out)."),
        }),
    }
}

pub(crate) fn cant_save(error: std::io::Error) -> Refused {
    Refusal::CantSave.because(format!("The files could not be written: {error}."))
}
