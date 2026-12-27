//! What only a browser needs, because it can't open files itself: files in, figures and photos out.

use std::{
    fs, iter,
    path::{Path as FilePath, PathBuf},
    sync::Arc,
};

use axum::{
    Json, Router,
    body::{Bytes, HttpBody},
    extract::{DefaultBodyLimit, FromRequest, Path, Query, Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use image::codecs::jpeg::JpegEncoder;
use miniaturist_colours::{Source, apart};
use miniaturist_figure::Figure;
use miniaturist_geometry::{Mesh, glam::Vec3};
use serde::Deserialize;
use serde_json::json;
use tokio::task::spawn_blocking;

use crate::{
    Answer, Engine,
    cache::{self, Slot},
    changes::checked_subjects,
    colours::Coat,
    disk::write_whole,
    files, id,
    pictures::{self, View},
    project::{CutOut, PhotoFile, Project},
    refused::Refused,
};

const BYTES: &str = "application/octet-stream";

pub(crate) fn routes() -> Router<Arc<Engine>> {
    let upload = post(upload).layer(DefaultBodyLimit::max(files::LARGEST as usize));
    Router::new()
        .route("/api/upload", upload)
        .route("/api/projects/{id}/figures/{figure}/finished", get(finished))
        .route("/api/projects/{id}/figures/{figure}/fine", get(fine))
        .route("/api/projects/{id}/figures/{figure}/colours/{colours}", get(colours))
        .route("/api/projects/{id}/figures/{figure}/markings/{source}", get(markings))
        .route("/api/projects/{id}/figures/{figure}/subject", get(subject))
        .route("/api/projects/{id}/models/{model}", get(model))
        .route("/api/projects/{id}/drafts/{draft}/model", get(draft))
        .route("/api/projects/{id}/drafts/{draft}/picture", get(draft_picture))
        .route("/api/projects/{id}/photos/{photo}", get(photo))
        .route("/api/projects/{id}/photos/{photo}/cut-out", get(cut_out))
        .route("/api/projects/{id}/picture", get(picture))
        .route("/api/projects/{id}/export/{kind}", get(exported))
}

/// Answers with what `make` makes, or with 404 and a sentence that says why it isn't there. `make` tells the engine if it
/// needs memory for more than bytes from the cache.
async fn give<T: IntoResponse + Send + 'static>(
    engine: Arc<Engine>,
    make: impl FnOnce(&Engine) -> Result<T, Refused> + Send + 'static,
) -> Response {
    engine.used();
    match spawn_blocking(move || make(&engine)).await {
        Ok(Ok(made)) => made.into_response(),
        Ok(Err(refused)) => (StatusCode::NOT_FOUND, refused.text).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "The app made a mistake.").into_response(),
    }
}

/// Bytes with their type.
type Content = ([(header::HeaderName, &'static str); 1], Vec<u8>);

fn content(kind: &'static str, bytes: Vec<u8>) -> Content {
    ([(header::CONTENT_TYPE, kind)], bytes)
}

#[derive(Deserialize)]
struct Upload {
    name: String,
}

/// Takes a file for an operation, which gets its path and deletes it in the end.
async fn upload(
    State(engine): State<Arc<Engine>>,
    Query(Upload { name }): Query<Upload>,
    request: Request,
) -> Response {
    let refuse = |why| (StatusCode::BAD_REQUEST, Json(Answer::failed(why))).into_response();
    // Nobody has to send all of a file that is too large.
    if let Err(refused) = files::check_size(&name, request.body().size_hint().lower()) {
        return refuse(refused);
    }
    let bytes = match Bytes::from_request(request, &()).await {
        Ok(bytes) => bytes,
        Err(rejected) => return rejected.into_response(),
    };
    engine.worked();
    match spawn_blocking(move || files::keep_upload(engine.home(), &name, &bytes)).await {
        Ok(Ok(file)) => Json(json!({"file": file})).into_response(),
        Ok(Err(refused)) => refuse(refused),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "The app made a mistake.").into_response(),
    }
}

async fn finished(State(engine): State<Arc<Engine>>, Path((id, name)): Path<(String, String)>) -> Response {
    give(engine, move |engine| {
        let figure = engine.old_figure(&id, &name)?;
        let (points, triangles) = apart(&figure.finished, &figure.pieces);
        let normals = shown_normals(&figure.finished);
        let of = |values: &[Vec3]| points.iter().map(|&point| values[point as usize]).collect::<Vec<_>>();
        let mesh = Mesh::new(of(&figure.finished.positions), triangles);
        Ok(content(BYTES, packed_with(&mesh, &of(&normals))))
    })
    .await
}

/// The finished figure in triangles so small that each point can have a colour of its own.
async fn fine(State(engine): State<Arc<Engine>>, Path((id, name)): Path<(String, String)>) -> Response {
    give(engine, move |engine| {
        let figure = engine.old_figure(&id, &name)?;
        let fine = engine.fine(&engine.folder(&id).join("cache").join(&name), &figure)?;
        let normals = fine.normals(shown_normals(&figure.finished));
        Ok(content(BYTES, packed_with(&fine.mesh, &normals)))
    })
    .await
}

/// The colours of a figure apart from its shape, so that another one doesn't send the shape again. For each point of
/// `finished`, that is the place in the list of filaments, one byte each. If the figure itself has several of them, it is the
/// same for each point of `fine`, and if it has all its colours, red, green and blue.
async fn colours(
    State(engine): State<Arc<Engine>>,
    Path((id, name, colours)): Path<(String, String, String)>,
) -> Response {
    give(engine, move |engine| {
        let project = engine.load(&id)?;
        let slot = engine.slot(&id, &project);
        let gone = || Refused::from(format!("{id} doesn't have these colours any more."));
        if (slot.id(), slot.colours_id()) != (&*name, &*colours) {
            return Err(gone());
        }
        let figure = engine.old_figure(&id, &name)?;
        let print = match engine.coat(&id, &project, &figure, &slot)? {
            Coat::Clay => return Err(gone()),
            Coat::Full(full) => return Ok(content(BYTES, full.colors().as_flattened().to_vec())),
            Coat::Filaments(print) => print,
        };
        if let Some(filaments) = print.points() {
            return Ok(content(BYTES, filaments.to_vec()));
        }
        let (points, triangles) = apart(&figure.finished, &figure.pieces);
        let mut filaments = vec![0; points.len()];
        for (triangle, &filament) in triangles.iter().zip(&print.triangles) {
            triangle.iter().for_each(|&point| filaments[point as usize] = filament);
        }
        Ok(content(BYTES, filaments))
    })
    .await
}

/// The markings of a figure in the colours of its photo or 3D model: their number as u32, for each of them how much of the
/// figure it covers as f32, and for each point of `fine` the number of its marking as u16. On base and name, that is 65535.
async fn markings(
    State(engine): State<Arc<Engine>>,
    Path((id, name, source)): Path<(String, String, String)>,
) -> Response {
    give(engine, move |engine| {
        let project = engine.load(&id)?;
        let slot = engine.slot(&id, &project);
        let is_same = match project.state().colours.figure {
            Source::One => false,
            Source::Model => source == "model",
            Source::Photo(attempt) => source == format!("photo-{attempt}"),
        };
        if slot.id() != name || !is_same {
            return Err(format!("{id} doesn't have these colours any more.").into());
        }
        let figure = engine.old_figure(&id, &name)?;
        let marked = engine.marked(&id, &project, &figure, &slot)?;
        let mut bytes = (marked.count() as u32).to_le_bytes().to_vec();
        bytes.extend((0..marked.count()).flat_map(|marking| marked.share(marking).to_le_bytes()));
        let number = |point| marked.of(point).and_then(|it| u16::try_from(it).ok()).unwrap_or(u16::MAX);
        bytes.extend((0..marked.fine().pieces.len()).flat_map(|point| number(point).to_le_bytes()));
        Ok(content(BYTES, bytes))
    })
    .await
}

/// The figure without its base, as it was compared with the photo, but in the place of the finished one.
async fn subject(State(engine): State<Arc<Engine>>, Path((id, name)): Path<(String, String)>) -> Response {
    give(engine, move |engine| {
        let figure = engine.old_figure(&id, &name)?;
        Ok(content(BYTES, packed(&figure.stand.set_up(&figure.subject))))
    })
    .await
}

async fn model(State(engine): State<Arc<Engine>>, Path((id, name)): Path<(String, String)>) -> Response {
    give(engine, move |engine| {
        let project = engine.load(&id)?;
        let model = project.models.iter().find(|model| model.id == name);
        let model = model.ok_or_else(|| format!("There is no model \"{name}\" in {id}."))?;
        engine.worked();
        Ok(content(BYTES, packed(&*engine.raw_model(&id, model)?)))
    })
    .await
}

async fn draft(State(engine): State<Arc<Engine>>, Path((id, name)): Path<(String, String)>) -> Response {
    give(engine, move |engine| {
        let folder = engine.draft_folder(&id, &name)?;
        engine.worked();
        Ok(content(BYTES, packed(&engine.draft_shape(&folder)?)))
    })
    .await
}

/// The draft from the viewer's side, for the choice.
async fn draft_picture(
    State(engine): State<Arc<Engine>>,
    Path((id, name)): Path<(String, String)>,
) -> Response {
    give(engine, move |engine| {
        let folder = engine.draft_folder(&id, &name)?;
        let picture = kept(&folder.join("small.png"), || {
            engine.worked();
            pictures::png(pictures::small(&View::of(&engine.draft_shape(&folder)?)?))
        });
        Ok(content("image/png", picture?))
    })
    .await
}

async fn photo(State(engine): State<Arc<Engine>>, Path((id, name)): Path<(String, String)>) -> Response {
    give(engine, move |engine| {
        let project = engine.load(&id)?;
        Ok(content("image/jpeg", engine.small_photo(&id, photo_in_use(&project, &name)?.0)?))
    })
    .await
}

#[derive(Deserialize)]
struct Shape {
    /// Number of a subject. The cut-out in use if left out.
    subject: Option<u32>,
}

async fn cut_out(
    State(engine): State<Arc<Engine>>,
    Path((id, name)): Path<(String, String)>,
    Query(Shape { subject }): Query<Shape>,
) -> Response {
    give(engine, move |engine| {
        let project = engine.load(&id)?;
        let (photo, in_use) = photo_in_use(&project, &name)?;
        let shape = match subject {
            Some(number) => &CutOut::Subjects(checked_subjects(&[number], photo)?),
            None => in_use,
        };
        engine.worked();
        Ok(content("image/png", pictures::png(engine.shown_mask(&id, photo, shape)?)?))
    })
    .await
}

async fn picture(State(engine): State<Arc<Engine>>, Path(id): Path<String>) -> Response {
    give(engine, move |engine| engine.small_picture(&id)).await
}

/// A file of the last export, for a computer that has no way to its folder. The path comes from the project.
async fn exported(State(engine): State<Arc<Engine>>, Path((id, kind)): Path<(String, String)>) -> Response {
    give(engine, move |engine| {
        let file = last_export(engine, &id)?;
        if !["3mf", "zip", "stl", "png"].contains(&&*kind) {
            return Err(format!("An export has no {kind} file.").into());
        }
        let file = file.with_extension(kind);
        let bytes = fs::read(&file).map_err(|e| format!("{} can't be read: {e}.", file.display()))?;
        Ok(content(BYTES, bytes))
    })
    .await
}

/// Path of the 3MF or ZIP file that was written last.
fn last_export(engine: &Engine, id: &str) -> Result<PathBuf, Refused> {
    let export = engine.load(id)?.exports.pop().ok_or_else(|| format!("{id} was never exported."))?;
    Ok(export.file)
}

#[derive(Deserialize)]
pub(crate) struct Reveal {
    project: String,
}

/// Shows the last export of a project in its folder. It takes no path, so it can't show anything else.
pub(crate) async fn reveal(
    State(engine): State<Arc<Engine>>,
    Json(Reveal { project: id }): Json<Reveal>,
) -> Response {
    give(engine, move |engine| {
        let file = last_export(engine, &id)?;
        if !file.exists() {
            return Err(format!("{} isn't there any more.", file.display()).into());
        }
        if !(engine.screen.reveal)(&file) {
            return Err(format!("The folder could not be shown. The file is {}.", file.display()).into());
        }
        Ok(Json(json!({})))
    })
    .await
}

fn photo_in_use<'a>(project: &'a Project, name: &str) -> Result<(&'a PhotoFile, &'a CutOut), Refused> {
    let photo = project.photos_in_use().find(|(photo, _)| photo.id == name);
    photo.ok_or_else(|| format!("There is no photo \"{name}\" in this project.").into())
}

impl Engine {
    /// A figure by its id. The same id always means the same shape. Only the last few figures are kept.
    fn old_figure(&self, id: &str, figure: &str) -> Result<Arc<Figure>, Refused> {
        self.load(id)?;
        let gone = || Refused::from(format!("There is no figure \"{figure}\" in {id} any more."));
        if !id::is_valid(figure) {
            return Err(gone());
        }
        let folder = self.folder(id).join("cache").join(figure);
        let figure = self.figures.get(&folder, || cache::figure(&folder).ok_or_else(gone))?;
        self.worked();
        Ok(figure)
    }

    /// A photo as JPEG, in the size for the screen. Most browsers can't show every kind of photo that the app reads.
    fn small_photo(&self, id: &str, photo: &PhotoFile) -> Result<Vec<u8>, Refused> {
        let file = self.folder(id).join("cache").join(&photo.file).with_extension("jpg");
        kept(&file, || {
            self.worked();
            let mut bytes = Vec::new();
            let encoder = JpegEncoder::new_with_quality(&mut bytes, 90);
            let written = pictures::shown(&self.photo(id, photo)?).write_with_encoder(encoder);
            written.map_err(|e| format!("The picture could not be written: {e}."))?;
            Ok(bytes)
        })
    }

    /// The figure as it is now, for a list of projects. It isn't made for this. After an update or a change, it is the last
    /// one until then. Without a 3D model it is the first photo.
    fn small_picture(&self, id: &str) -> Result<Content, Refused> {
        let project = self.load(id)?;
        if let (None, Some((photo, _))) = (project.model(), project.photos_in_use().next()) {
            return Ok(content("image/jpeg", self.small_photo(id, photo)?));
        }
        let slot = self.slot(id, &project);
        if !project.state().is_plain()
            && let Some(picture) = self.small_in_colours(id, &project, &slot)
        {
            return Ok(content("image/png", picture));
        }
        let small = |folder: PathBuf| {
            let picture = kept(&folder.join("small.png"), || {
                let figure = cache::finished(&folder).ok_or("There is no figure.")?;
                self.worked();
                pictures::png(pictures::small(&View::of(&figure)?))
            });
            picture.ok()
        };
        let picture = iter::once(slot.folder.clone()).chain(slot.others()).find_map(small);
        Ok(content("image/png", picture.ok_or_else(|| format!("{id} has no figure yet."))?))
    }

    /// The same in the colours that a person has chosen. None if the figure isn't there.
    fn small_in_colours(&self, id: &str, project: &Project, slot: &Slot) -> Option<Vec<u8>> {
        let picture = kept(&slot.folder.join(format!("small-{}.png", slot.colours_id())), || {
            let figure = self.figures.get(&slot.folder, || {
                cache::figure(&slot.folder).ok_or_else(|| "There is no figure.".into())
            })?;
            self.worked();
            pictures::png(pictures::small(&self.coat(id, project, &figure, slot)?.view(&figure)?))
        });
        picture.ok()
    }
}

/// The content of a file in the cache. Makes it if it isn't there.
fn kept(file: &FilePath, make: impl FnOnce() -> Result<Vec<u8>, Refused>) -> Result<Vec<u8>, Refused> {
    fs::read(file).or_else(|_| {
        let bytes = make()?;
        // If that doesn't work, it is just made again.
        let _ = file.parent().map(fs::create_dir);
        let _ = write_whole(file, &bytes);
        Ok(bytes)
    })
}

/// A mesh as bare numbers that go to the graphics card as they are, little-endian: number of points, number of triangles,
/// 1 if there are colours, 0; then all points, their normals (x, y, z, 0 in parts of 32767), their colours (red, green,
/// blue, 255) and the corners of the triangles.
fn packed(mesh: &Mesh) -> Vec<u8> {
    packed_with(mesh, &shown_normals(mesh))
}

fn packed_with(mesh: &Mesh, normals: &[Vec3]) -> Vec<u8> {
    let has_colors = !mesh.colors.is_empty();
    let head = [mesh.positions.len() as u32, mesh.triangles.len() as u32, has_colors.into(), 0];
    let mut bytes = Vec::with_capacity(16 + 24 * mesh.positions.len() + 12 * mesh.triangles.len());
    let mut add = |number: &[u8]| bytes.extend_from_slice(number);
    head.iter().for_each(|number| add(&number.to_le_bytes()));
    mesh.positions.iter().flat_map(|at| at.to_array()).for_each(|number| add(&number.to_le_bytes()));
    for normal in normals {
        let parts = normal.extend(0.0).to_array().map(|part| (part * 32767.0).round() as i16);
        parts.iter().for_each(|part| add(&part.to_le_bytes()));
    }
    mesh.colors.iter().for_each(|&[red, green, blue]| add(&[red, green, blue, 255]));
    mesh.triangles.iter().flatten().for_each(|corner| add(&corner.to_le_bytes()));
    bytes
}

/// One normal per point for the light on the screen. Large triangles count far more than small ones, as in the pictures
/// that the app draws itself: the top of a base stays flat beside its rounded rim and the paws.
pub(crate) fn shown_normals(mesh: &Mesh) -> Vec<Vec3> {
    let mut sums = vec![Vec3::ZERO; mesh.positions.len()];
    for &triangle in &mesh.triangles {
        let [a, b, c] = mesh.corners(triangle);
        // As long as twice the area.
        let normal = (b - a).cross(c - a);
        for point in triangle {
            sums[point as usize] += normal * normal.length();
        }
    }
    sums.into_iter().map(Vec3::normalize_or_zero).collect()
}
