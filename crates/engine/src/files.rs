//! Files that a person names, on their way into a project.

use std::{
    ffi::OsStr,
    fmt::Display,
    fs, iter,
    path::{Path, PathBuf},
};

use miniaturist_geometry::files::{self, Format};

use crate::{
    Caller,
    disk::{fingerprint, write_whole},
    pictures::{png, shown_size},
    project::{CutOut, MadeFrom, ModelFile, PhotoFile, Project, State},
    refused::{Refusal, Refused},
    secret,
    words::{lines, sentence, without_repairs},
};

/// Size of the largest file that the app reads.
pub(crate) const LARGEST: u64 = 1_000_000_000;

const KNOWN: &str = "The app takes photos (JPEG, PNG, WebP, TIFF, on a Mac also HEIC) and 3D models (PLY, STL, OBJ, GLB, \
                     3MF).";

/// Folders with this beginning hold files from the browser. Like all that is incomplete, those that nobody has used
/// disappear when the next engine starts.
const UPLOAD: &str = ".incomplete-upload-";

/// Keeps a file from the browser until an operation uses it. Returns its path.
pub(crate) fn keep_upload(home: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, Refused> {
    // Without what could lead to another folder.
    let name = one_line(Path::new(name).file_name().ok_or("The file has no name.")?);
    let (name, shown) = (Path::new(&name), &name);
    if Format::detect(shown, bytes).is_none() && !miniaturist_photo::is_picture(bytes) {
        return Err(unreadable(name, format!("{shown} is neither a photo nor a 3D model. {KNOWN}")));
    }
    let unsaved = |e| Refusal::CantSave.because(format!("{shown} could not be saved: {e}."));
    let folder = home.join(format!("{UPLOAD}{}", secret::random(8).map_err(unsaved)?));
    let file = folder.join(name);
    // Not with [`write_whole`]: that needs room for a longer name.
    let written = fs::create_dir(&folder).and_then(|()| fs::write(&file, bytes));
    written.map_err(|e| {
        let _ = fs::remove_dir_all(&folder);
        unsaved(e)
    })?;
    Ok(file)
}

/// The name of a file with a space for each line break, for what turns the text around, and for characters that nobody sees.
/// In an answer to an agent or in Terminal, they could make it look like more than a name.
fn one_line(name: &OsStr) -> String {
    let is_hidden = |it: char| {
        // Persian and emojis need the two joiners U+200C and U+200D, so these stay.
        it.is_control()
            || matches!(it, '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}')
            || matches!(it, '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{e0000}'..='\u{e0fff}')
    };
    name.to_string_lossy().chars().map(|it| if is_hidden(it) { ' ' } else { it }).collect()
}

fn unreadable(file: &Path, why: String) -> Refused {
    Refusal::Unreadable { file: file.display().to_string() }.because(sentence(why))
}

/// The files of an operation that came from the browser. They are deleted when this is dropped.
pub(crate) struct Uploads(Vec<PathBuf>);

impl Uploads {
    pub fn among(files: &[PathBuf], home: &Path) -> Self {
        let uploads = files.iter().filter(|file| is_upload(file, home));
        Self(uploads.filter_map(|file| file.parent()).map(Into::into).collect())
    }
}

/// Whether [`keep_upload`] has returned this path.
pub(crate) fn is_upload(file: &Path, home: &Path) -> bool {
    file.parent().is_some_and(|folder| {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        folder.parent() == Some(home) && name.starts_with(UPLOAD)
    })
}

impl Drop for Uploads {
    fn drop(&mut self) {
        for folder in &self.0 {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// A file that was read and understood, but isn't part of a project yet.
pub(crate) struct Brought {
    original: String,
    bytes: Vec<u8>,
    /// `None` for a 3D model.
    photo: Option<Seen>,
}

/// What the app sees in a photo.
struct Seen {
    size: [u32; 2],
    focal_35mm: Option<f32>,
    /// The file is a cut-out: its transparency shows what belongs to the figure.
    is_cut_out: bool,
    /// Box and shape, as a PNG file, of each subject.
    subjects: Vec<([u32; 4], Vec<u8>)>,
    /// Why no subject was found.
    problem: Option<String>,
}

/// Reads a photo or a 3D model and checks that the app can use it.
pub(crate) fn bring(path: &Path) -> Result<Brought, Refused> {
    let (original, bytes) = read(path)?;
    let photo = match Format::detect(&original, &bytes) {
        Some(format) => {
            files::read(&bytes, format).map_err(|e| unreadable(path, format!("{original}: {e}")))?;
            None
        }
        None => Some(see(path, &original, &bytes)?),
    };
    Ok(Brought { original, bytes, photo })
}

fn see(path: &Path, original: &str, bytes: &[u8]) -> Result<Seen, Refused> {
    let photo = miniaturist_photo::read(bytes)
        .map_err(|e| unreadable(path, format!("{original}: {} {KNOWN}", sentence(e))))?;
    let is_cut_out = photo.mask.is_some();
    let found = if is_cut_out { Ok(Vec::new()) } else { miniaturist_photo::find_subjects(&photo) };
    let (subjects, problem) = match found {
        Ok(subjects) => (subjects, None),
        Err(e) => (Vec::new(), Some(sentence(e))),
    };
    let subjects = subjects.into_iter().map(|subject| Ok((subject.bounds, png(subject.mask)?)));
    Ok(Seen {
        size: photo.pixels.dimensions().into(),
        focal_35mm: photo.focal_35mm,
        is_cut_out,
        subjects: subjects.collect::<Result<_, Refused>>()?,
        problem,
    })
}

/// Reads the shape of a subject from a cut-out that was made elsewhere: a transparent background, or white on black like
/// the shapes that the app keeps itself.
pub(crate) fn bring_cut_out(path: &Path, photo: &PhotoFile) -> Result<Vec<u8>, Refused> {
    let (original, bytes) = read(path)?;
    let cut_out =
        miniaturist_photo::read(&bytes).map_err(|e| unreadable(path, format!("{original}: {e}")))?;
    let is_colored = cut_out.pixels.pixels().any(|pixel| pixel.0 != [pixel.0[0]; 3]);
    if cut_out.mask.is_none() && is_colored {
        return Err(format!(
            "{original} has no transparency. Save the cut-out as PNG with a transparent background, or in white on \
             black."
        )
        .into());
    }
    let ([width, height], (w, h)) = (photo.size, cut_out.pixels.dimensions());
    let fits = |[width, height]: [u32; 2]| w.abs_diff(width) <= 1 && h.abs_diff(height) <= 1;
    if !fits(photo.size) && !fits(shown_size(photo.size)) {
        return Err(format!(
            "{original} has {w} x {h} pixels, but {} has {width} x {height}. The cut-out needs the same size, or a \
             longest side of 2048 pixels. Don't crop it.",
            photo.id
        )
        .into());
    }
    Ok(bytes)
}

/// Refuses a file with more bytes than the app reads.
pub(crate) fn check_size(shown: &dyn Display, bytes: u64) -> Result<(), Refused> {
    if bytes <= LARGEST {
        return Ok(());
    }
    Err(format!("{shown} has {:.1} GB. The app reads files up to 1 GB.", bytes as f64 / 1e9).into())
}

fn read(path: &Path) -> Result<(String, Vec<u8>), Refused> {
    let shown = path.display();
    if !path.is_absolute() {
        return Err(format!(
            "\"{shown}\" isn't an absolute path. Start with /, for example /Users/me/luna.jpg."
        )
        .into());
    }
    let info = fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("There is no file {shown}."),
        _ => format!("{shown} can't be read: {e}."),
    })?;
    if info.is_dir() {
        return Err(format!("{shown} is a folder. Name the files in it one by one.").into());
    }
    if !info.is_file() {
        return Err(format!("{shown} isn't a regular file.").into());
    }
    check_size(&shown, info.len())?;
    let bytes = fs::read(path).map_err(|e| format!("{shown} can't be read: {e}."))?;
    Ok((one_line(path.file_name().unwrap_or_default()), bytes))
}

/// Copies files into the folder of a project and puts them to use. Returns sentences about it and the ids of the new
/// photos.
pub(crate) fn add(
    files: &[Brought],
    folder: &Path,
    project: &mut Project,
    by: &Caller,
) -> Result<(String, Vec<String>), Refused> {
    if files.is_empty() {
        return Ok(Default::default());
    }
    let (mut photos, mut remarks) = (Vec::new(), Vec::new());
    let done = project.edit(by, |project, state| {
        let (mut ids, mut had_repairs) = (Vec::new(), false);
        for file in files {
            ids.push(match &file.photo {
                None => {
                    let entry = add_model(file, folder, project)?;
                    had_repairs |= state.use_model(entry);
                    entry.id.clone()
                }
                Some(photo) => {
                    let id = add_photo(file, photo, folder, project, state)?;
                    remarks.push(remark(&id, photo));
                    photos.push(id.clone());
                    id
                }
            });
        }
        Ok(format!("added {}{}", ids.join(", "), without_repairs(had_repairs)))
    })?;
    Ok((lines(iter::once(done).chain(remarks)), photos))
}

fn add_model<'a>(file: &Brought, folder: &Path, project: &'a mut Project) -> Result<&'a ModelFile, Refused> {
    let id = format!("model-{}", project.models.len() + 1);
    let (name, original) = (own_name(&id, &file.original, &file.bytes), file.original.clone());
    write(folder, "models", &name, &file.bytes)?;
    Ok(project.models.push_mut(ModelFile { id, file: name, original, made_from: None, turn: None }))
}

/// Copies a model that the app has made from a photo into the project, with its origin beside it. `turn` is the one of
/// [`ModelFile`].
pub(crate) fn add_made_model<'a>(
    made_from: MadeFrom,
    [model, origin]: &[Vec<u8>; 2],
    turn: Option<f32>,
    folder: &Path,
    project: &'a mut Project,
) -> Result<&'a ModelFile, Refused> {
    let id = format!("model-{}", project.models.len() + 1);
    let photo = project.photos.iter().find(|photo| photo.id == made_from.photo);
    let original = photo.map(|photo| photo.original.clone()).unwrap_or_default();
    let file = own_name(&id, "model.ply", model);
    let entry = ModelFile { id, file, original, made_from: Some(made_from), turn };
    write(folder, "models", &entry.file, model)?;
    write(folder, "models", &entry.origin_file(), origin)?;
    Ok(project.models.push_mut(entry))
}

/// Puts colours beside a model that the app has made: 3 bytes for each of its points.
pub(crate) fn add_colours(
    colours: &[u8],
    folder: &Path,
    model: &ModelFile,
    attempt: u8,
) -> Result<(), Refused> {
    write(folder, "models", &model.colours_file(attempt), colours)
}

fn add_photo(
    file: &Brought,
    photo: &Seen,
    folder: &Path,
    project: &mut Project,
    state: &mut State,
) -> Result<String, Refused> {
    let id = format!("photo-{}", project.photos.len() + 1);
    let entry = PhotoFile {
        id: id.clone(),
        file: own_name(&id, &file.original, &file.bytes),
        original: file.original.clone(),
        size: photo.size,
        focal_35mm: photo.focal_35mm,
        subjects: photo.subjects.iter().map(|(bounds, _)| *bounds).collect(),
    };
    write(folder, "photos", &entry.file, &file.bytes)?;
    let numbers: Vec<u32> = (1..).take(photo.subjects.len()).collect();
    for (&number, (_, shape)) in numbers.iter().zip(&photo.subjects) {
        write(folder, "photos", &entry.subject_file(number), shape)?;
    }
    let cut_out = if photo.is_cut_out { CutOut::File(entry.file.clone()) } else { CutOut::Subjects(numbers) };
    state.cut_outs.insert(id.clone(), cut_out);
    project.photos.push(entry);
    Ok(id)
}

/// What a person should know about a new photo.
fn remark(id: &str, photo: &Seen) -> String {
    match (&photo.problem, photo.subjects.len()) {
        _ if photo.is_cut_out => {
            format!("{id} is a cut-out: its transparency shows what belongs to the figure.")
        }
        (Some(problem), _) => format!("{id}: {problem} cut_out takes such a PNG for this photo."),
        (None, 1) => format!("{id}: 1 subject found."),
        (None, count) => {
            format!(
                "{id}: {count} subjects found. All of them belong to the figure until cut_out picks some."
            )
        }
    }
}

/// Copies a cut-out into a project and returns its name there.
pub(crate) fn add_cut_out(bytes: &[u8], folder: &Path, photo: &PhotoFile) -> Result<String, Refused> {
    let name = format!("{}-cut-out-{}.png", photo.id, fingerprint(bytes));
    write(folder, "photos", &name, bytes)?;
    Ok(name)
}

fn write(folder: &Path, part: &str, name: &str, bytes: &[u8]) -> Result<(), Refused> {
    let folder = folder.join(part);
    fs::create_dir_all(&folder).and_then(|()| write_whole(&folder.join(name), bytes)).map_err(|e| {
        Refusal::CantSave.because(format!("The files could not be copied into the project: {e}."))
    })
}

/// The name of a file in the project: its id, its contents in short, and its ending in small letters.
fn own_name(id: &str, original: &str, bytes: &[u8]) -> String {
    let name = PathBuf::from(format!("{id}-{}", fingerprint(bytes)));
    let ending = Path::new(original).extension().unwrap_or_default();
    name.with_extension(ending.to_ascii_lowercase()).display().to_string()
}
