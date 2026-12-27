//! Results on disk and in memory. They can be deleted at any time and are made again when they are needed.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use image::DynamicImage;
use miniaturist_colours::{Filaments, Source, Spread, Tone};
use miniaturist_compare::Comparison;
use miniaturist_figure::{Figure, Note, Piece, PrintReport, Stand, Standing};
use miniaturist_geometry::{Mesh, files, glam::Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    Picture,
    disk::{fingerprint, write_whole},
    pictures::png,
    project::Project,
    refused::Refused,
    work::lock,
};

/// Figures that stay in the cache folder of a project.
const KEPT_FIGURES: usize = 3;

/// The folder in the cache that holds the drafts and no figure.
pub(crate) const DRAFTS: &str = "drafts";

const FINISHED: &str = "finished.ply";
const SUBJECT: &str = "subject.ply";
/// One byte for each triangle of the finished figure, its place in [`PIECES`].
const PIECES_FILE: &str = "pieces";

const PIECES: [Piece; 3] = [Piece::Figure, Piece::Base, Piece::Name];

/// The folder with the results for one state of a project. If two are the same, figure, photos and colours are the same.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slot {
    /// Named after model and recipe. The same model with the same recipe always gives the same figure.
    pub folder: PathBuf,
    /// The comparison, named after the cut-outs and what they can show of the figure. So nothing else changes it.
    comparison: PathBuf,
    /// What the colours of the figure come to, named after them. It lies in the folder of the figure.
    pub colours: PathBuf,
    /// The tone of the colours from the photo, named after them, the raw model and the print method. Nothing else in the
    /// recipe changes it. None if the colours don't come from a photo.
    pub tone: Option<PathBuf>,
}

/// What the comparison found for the figure before it was turned and got its base. The error is the index of a photo whose
/// cut-out shows no subject.
pub(crate) type Compared = Result<Comparison, usize>;

/// What is known about a figure besides its shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Facts {
    pub base_top: f32,
    /// The raw model has colours.
    pub is_coloured: bool,
    pub stand: Stand,
    pub standing: Standing,
    /// Of the figure alone before it was tipped and turned, along x and y.
    pub length_and_width: [f32; 2],
    pub notes: Vec<Note>,
    pub report: PrintReport,
}

/// What comes of the colours of a figure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Counted {
    pub filaments: Filaments,
    pub spread: Spread,
}

impl Facts {
    pub fn of(figure: &Figure) -> Self {
        let size = figure.subject.bounds().map_or(Vec3::ZERO, |bounds| bounds.size());
        Self {
            base_top: figure.base_top,
            is_coloured: figure.is_coloured,
            stand: figure.stand.clone(),
            standing: figure.standing.clone(),
            length_and_width: size.truncate().into(),
            notes: figure.notes.clone(),
            report: figure.report.clone(),
        }
    }
}

impl Slot {
    /// `folder` is the one of the project. Another version of the program makes its own results.
    pub fn of(project: &Project, folder: &Path, version: &str) -> Self {
        // The names of the files stand for their contents. An id doesn't: in an older copy of the project that a person
        // has brought back, "model-2" can be another model.
        let model = project.model().map(|model| &model.file);
        let photos: Vec<_> = project.photos_in_use().map(|(photo, cut_out)| (&photo.file, cut_out)).collect();
        let recipe = &project.state().recipe;
        let figure = fingerprint(format!("{:?}", (version, model, recipe)));
        let comparison = fingerprint(format!("{:?}", (version, model, recipe.in_photo(), photos)));
        let colours = fingerprint(format!("{:?}", (&figure, &project.state().colours)));
        let cache = folder.join("cache");
        let folder = cache.join(figure);
        let tone = match project.state().colours.figure {
            Source::Photo(attempt) => {
                let made_from = project.model().map(|model| &model.made_from);
                let tone = fingerprint(format!("{:?}", (version, model, made_from, recipe.method, attempt)));
                Some(cache.join(format!("tone-{tone}.json")))
            }
            Source::One | Source::Model => None,
        };
        Self {
            colours: folder.join(format!("colours-{colours}.json")),
            comparison: cache.join(format!("comparison-{comparison}.json")),
            tone,
            folder,
        }
    }

    /// Whether another state has the same figure and the same photos. Its colours may differ.
    pub fn has_same_figure(&self, other: &Self) -> bool {
        (&self.folder, &self.comparison) == (&other.folder, &other.comparison)
    }

    /// Stands for the colours of this figure and for no others.
    pub fn colours_id(&self) -> &str {
        let name = self.colours.file_stem().and_then(OsStr::to_str).unwrap_or_default();
        name.trim_start_matches("colours-")
    }

    /// Stands for this figure and no other.
    pub fn id(&self) -> &str {
        self.folder.file_name().and_then(OsStr::to_str).unwrap_or_default()
    }

    /// Four characters that tell this figure from others.
    pub fn mark(&self) -> &str {
        self.id().get(..4).unwrap_or_default()
    }

    pub fn facts(&self) -> Option<Facts> {
        facts(&self.folder)
    }

    pub fn keep_figure(&self, figure: &Figure) -> io::Result<()> {
        self.make_folder()?;
        let write = |name, mesh: &Mesh| {
            let mut bytes = Vec::new();
            files::write_ply(mesh, &mut bytes)?;
            write_whole(&self.folder.join(name), &bytes)
        };
        write(FINISHED, &figure.finished)?;
        write(SUBJECT, &figure.subject)?;
        let pieces: Vec<u8> = figure.pieces.iter().map(|&piece| piece as u8).collect();
        write_whole(&self.folder.join(PIECES_FILE), &pieces)?;
        // Comes last: without it, the rest doesn't count.
        write_whole(&self.folder.join("figure.json"), &serde_json::to_vec(&Facts::of(figure))?)
    }

    pub fn comparison(&self) -> Option<Compared> {
        read(&self.comparison)
    }

    pub fn keep_comparison(&self, comparison: &Compared) -> io::Result<()> {
        self.make_folder()?;
        write_whole(&self.comparison, &serde_json::to_vec(comparison)?)
    }

    /// The tone of the colours from the photo, if somebody has looked for it before. The inner one is None if the photo's side
    /// wasn't found.
    pub fn tone(&self) -> Option<Option<Tone>> {
        read(self.tone.as_ref()?)
    }

    pub fn keep_tone(&self, tone: Option<&Tone>) -> io::Result<()> {
        let Some(file) = &self.tone else { return Ok(()) };
        self.make_folder()?;
        write_whole(file, &serde_json::to_vec(&tone)?)
    }

    /// The share of the figure that the photo of its raw model shows, if somebody has measured that before. It depends on the
    /// comparison, and lies in the folder of the figure.
    pub fn seen(&self) -> Option<f32> {
        read(&self.seen_file())
    }

    pub fn keep_seen(&self, share: f32) -> io::Result<()> {
        self.make_folder()?;
        write_whole(&self.seen_file(), &serde_json::to_vec(&share)?)
    }

    fn seen_file(&self) -> PathBuf {
        let comparison = self.comparison.file_name().and_then(OsStr::to_str).unwrap_or_default();
        self.folder.join(comparison.replace("comparison", "seen"))
    }

    /// How the filaments are spread over the figure, if somebody has counted that before.
    pub fn counted(&self) -> Option<Counted> {
        read(&self.colours)
    }

    pub fn keep_counted(&self, counted: &Counted) -> io::Result<()> {
        self.make_folder()?;
        write_whole(&self.colours, &serde_json::to_vec(counted)?)
    }

    /// Makes the folder, but never the one of the project: if a person has deleted that, it stays away.
    fn make_folder(&self) -> io::Result<()> {
        for folder in self.folder.parent().into_iter().chain([&*self.folder]) {
            fs::create_dir(folder).or_else(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => Ok(()),
                _ => Err(e),
            })?;
        }
        Ok(())
    }

    /// Saves a picture for an answer. `name` says what it shows.
    pub fn picture(
        &self,
        file: &str,
        name: &str,
        picture: impl Into<DynamicImage>,
    ) -> Result<Picture, Refused> {
        let file = self.folder.join(format!("{file}.png"));
        let bytes = png(picture)?;
        let saved = self.make_folder().and_then(|()| write_whole(&file, &bytes));
        saved.map_err(|e| format!("The picture could not be saved: {e}."))?;
        Ok(Picture { name: name.into(), file })
    }

    /// Removes the oldest figures of the project if there are many, but never this one nor `needed`.
    pub fn tidy(&self, needed: Option<&Self>) {
        let mut others = self.others();
        others.retain(|folder| needed.is_none_or(|needed| *folder != needed.folder));
        for folder in others.iter().skip(KEPT_FIGURES - 1) {
            let _ = fs::remove_dir_all(folder);
        }
    }

    /// The folders with the other figures of the project, the newest first.
    pub fn others(&self) -> Vec<PathBuf> {
        let siblings = self.folder.parent().and_then(|cache| fs::read_dir(cache).ok());
        let mut folders: Vec<_> = siblings
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().is_dir() && entry.path() != self.folder)
            .filter(|entry| entry.file_name() != DRAFTS)
            .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
            .collect();
        folders.sort_by(|a, b| b.cmp(a));
        folders.into_iter().map(|(_, folder)| folder).collect()
    }
}

/// The figure in this folder, if it is there and complete.
pub(crate) fn figure(folder: &Path) -> Option<Figure> {
    let Facts { base_top, is_coloured, stand, standing, length_and_width: _, notes, report } = facts(folder)?;
    let (finished, subject) = (mesh(&folder.join(FINISHED))?, mesh(&folder.join(SUBJECT))?);
    let pieces = fs::read(folder.join(PIECES_FILE)).ok()?;
    let pieces: Vec<Piece> =
        pieces.into_iter().map(|piece| PIECES.get(usize::from(piece)).copied()).collect::<Option<_>>()?;
    (pieces.len() == finished.triangles.len()).then_some(())?;
    Some(Figure { finished, pieces, subject, base_top, is_coloured, stand, standing, notes, report })
}

/// The shape of the finished figure in this folder. Another version of the program may have made it.
pub(crate) fn finished(folder: &Path) -> Option<Mesh> {
    mesh(&folder.join(FINISHED))
}

fn mesh(file: &Path) -> Option<Mesh> {
    files::read(&fs::read(file).ok()?, files::Format::Ply).ok()
}

fn facts(folder: &Path) -> Option<Facts> {
    read(&folder.join("figure.json"))
}

fn read<T: for<'a> Deserialize<'a>>(file: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// The three things used last, so that they needn't be read or made again.
pub(crate) struct Shelf<T>(Mutex<Vec<(PathBuf, Arc<T>)>>);

impl<T> Default for Shelf<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T> Shelf<T> {
    /// The thing with this name. Makes it if it isn't there.
    pub fn get(&self, name: &Path, make: impl FnOnce() -> Result<T, Refused>) -> Result<Arc<T>, Refused> {
        let thing = self.known(name).map_or_else(|| make().map(Arc::new), Ok)?;
        let mut things = lock(&self.0);
        things.retain(|(other, _)| other != name);
        things.insert(0, (name.into(), thing.clone()));
        things.truncate(3);
        Ok(thing)
    }

    /// The thing with this name if it is there.
    pub fn known(&self, name: &Path) -> Option<Arc<T>> {
        lock(&self.0).iter().find(|(other, _)| other == name).map(|(_, thing)| thing.clone())
    }
}
