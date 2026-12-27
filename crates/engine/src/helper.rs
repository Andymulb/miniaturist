//! The helper: this program once more, in a process of its own. It loads the AI model and makes 3D models from photos.
//! So all its memory is free afterwards, a crash of the graphics chip harms no project, and stopping it means to end the
//! process.
//!
//! It reads one [`Request`] as a line of JSON and answers with lines, too, see [`Said`]. Its results are files. It ends as
//! soon as its input closes, because then the engine is gone.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    thread::{self, sleep},
    time::{Duration, Instant},
};

use image::ImageReader;
use miniaturist_generate::{
    CutOut, Error, Origin, Progress, color, draft,
    files::{COLOR_MODEL, Files, MODEL, ModelFile},
    finish,
};
use miniaturist_geometry::{Mesh, files::write_ply};
use nix::libc::O_NONBLOCK;
use serde::{Deserialize, Serialize};

use crate::ai::chosen_folder;

/// Names of the results. The model has colours after [`Task::Colour`].
pub(crate) const MODEL_PLY: &str = "model.ply";
pub(crate) const DRAFT: &str = "draft.json";
pub(crate) const ORIGIN: &str = "model.origin";

/// How often it tells how much has been loaded.
const BETWEEN_NEWS: Duration = Duration::from_millis(500);

/// So long it waits each time before it tries to go on with a download from which nothing more arrives. Then it gives up.
const PAUSES: [Duration; 2] = if cfg!(test) {
    [Duration::from_millis(5); 2]
} else {
    [Duration::from_secs(3), Duration::from_secs(20)]
};

/// What the engine wants.
#[derive(Serialize, Deserialize)]
pub(crate) struct Request {
    /// The folder of the AI model.
    pub model: PathBuf,
    /// Locked while a helper works, so that there is only one on the whole computer.
    pub lock: PathBuf,
    pub task: Task,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Task {
    /// Loads those of these files of the AI model that aren't there yet.
    Load { files: Vec<String> },
    /// Makes a draft of a cut-out photo.
    Draft { picture: PathBuf, seed: u32, into: PathBuf },
    /// Makes the finished model from a draft.
    Finish { picture: PathBuf, draft: PathBuf, into: PathBuf },
    /// Makes a finished model again, now with colours. Its `origin` tells how it was made.
    Colour { picture: PathBuf, origin: PathBuf, attempt: u8, into: PathBuf },
}

/// What the helper says.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Said {
    /// Another helper works.
    Waits,
    Begins,
    /// Bytes that are there, or passes through the networks.
    Did {
        done: u64,
        of: u64,
    },
    Finished,
    Failed(Trouble),
}

/// Why it has no result.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Trouble {
    pub kind: Kind,
    /// A sentence without its full stop.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    PhotoRefused,
    NoSubject,
    NoShape,
    NotLoaded,
    CantSave,
    Other,
}

impl Kind {
    fn because(self, text: impl Into<String>) -> Trouble {
        Trouble { kind: self, text: text.into() }
    }
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        let kind = match error {
            Error::Refused => Kind::PhotoRefused,
            Error::Empty | Error::NotCutOut => Kind::NoSubject,
            Error::NoShape => Kind::NoShape,
            _ => Kind::Other,
        };
        kind.because(error.to_string())
    }
}

/// Carries out the one request that comes in on stdin. Only the engine calls this, in a process of its own.
pub fn help() -> io::Result<()> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let Request { model, lock, task } = serde_json::from_str(&line)?;
    thread::spawn(|| {
        let _ = io::copy(&mut io::stdin(), &mut io::sink());
        process::exit(1);
    });
    let lock = match shared(&lock) {
        Ok(lock) => lock,
        Err(e) => {
            say(&Said::Failed(Kind::Other.because(format!("{} can't be used: {e}", lock.display()))));
            return Ok(());
        }
    };
    if lock.try_lock().is_err() {
        say(&Said::Waits);
        lock.lock()?;
    }
    say(&Said::Begins);
    say(&match carry_out(&model, &task) {
        Ok(()) => Said::Finished,
        Err(trouble) => Said::Failed(trouble),
    });
    Ok(())
}

/// Opens the file that all helpers lock. Another person on this Mac may have made it, and then it can only be read. If they
/// have put something else there, such as a pipe, this neither waits for it nor uses it.
fn shared(lock: &Path) -> io::Result<File> {
    let open = |options: &mut OpenOptions| options.custom_flags(O_NONBLOCK).open(lock);
    let file = open(OpenOptions::new().read(true))
        .or_else(|_| open(OpenOptions::new().create(true).append(true)))?;
    if file.metadata()?.is_file() { Ok(file) } else { Err(io::Error::other("it isn't a regular file")) }
}

fn say(said: &Said) {
    let line = serde_json::to_string(said).unwrap_or_default();
    let mut out = io::stdout();
    if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
        // Nobody listens any more.
        process::exit(1);
    }
}

fn carry_out(model: &Path, task: &Task) -> Result<(), Trouble> {
    let files = Files::new(model);
    let go_on = |Progress { done, of }| {
        say(&Said::Did { done: done.into(), of: of.into() });
        true
    };
    let told = |error| explained(error, model, &all_files().collect::<Vec<_>>(), chosen_folder().is_some());
    match task {
        Task::Load { files } => {
            let files: Vec<_> =
                all_files().filter(|file| files.iter().any(|name| name == file.name)).collect();
            load(model, &files, &mut |done, of| say(&Said::Did { done, of }))
        }
        Task::Draft { picture, seed, into } => {
            let made = draft(&files, &cut_out(picture)?, *seed, &go_on);
            let (draft, mesh) = made.map_err(told)?;
            let draft = serde_json::to_vec(&draft).map_err(|e| Kind::Other.because(e.to_string()))?;
            keep(into, &mesh, Some((DRAFT, &*draft)))
        }
        Task::Finish { picture, draft, into } => {
            let known = fs::read(draft).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
            let draft = known.ok_or(Error::Draft)?;
            let made = finish(&files, &cut_out(picture)?, &draft, &go_on);
            let (finished, mesh) = made.map_err(told)?;
            let origin = Origin { draft, finished }.to_bytes();
            keep(into, &mesh, Some((ORIGIN, &origin)))
        }
        Task::Colour { picture, origin, attempt, into } => {
            let known = fs::read(origin).ok().and_then(|bytes| Origin::from_bytes(&bytes));
            let made = color(&files, &cut_out(picture)?, &known.ok_or(Error::Shape)?, *attempt, &go_on);
            keep(into, &made.map_err(told)?, None)
        }
    }
}

/// Both parts of the AI model.
fn all_files() -> impl Iterator<Item = ModelFile> {
    MODEL.into_iter().chain(COLOR_MODEL)
}

/// Why there is no 3D model. A file of the AI model that is damaged goes, so that the next try loads it again. In a folder
/// that a person has chosen, only they may replace it.
fn explained(error: Error, folder: &Path, files: &[ModelFile], is_chosen: bool) -> Trouble {
    if let Error::File(name, _) = &error
        && let Some(file) = files.iter().find(|file| name.ends_with(file.name) && file.is_in(folder))
        && file.check(&folder.join(file.name)).is_err()
    {
        let name = file.name;
        return if is_chosen {
            Kind::Other.because(format!("{} is damaged. Replace it", folder.join(name).display()))
        } else {
            let _ = fs::remove_file(folder.join(name));
            Kind::NotLoaded.because(format!(
                "the AI model's file {name} was damaged, so it was deleted. The next try loads it again"
            ))
        };
    }
    error.into()
}

fn cut_out(picture: &Path) -> Result<CutOut, Trouble> {
    let read = || {
        let mut reader = ImageReader::open(picture)?.with_guessed_format()?;
        // The engine has written it, so it isn't larger than any photo that the app takes.
        reader.no_limits();
        reader.decode().map_err(io::Error::other)
    };
    let picture = read().map_err(|e| Kind::Other.because(format!("the cut-out can't be read: {e}")))?;
    Ok(CutOut { rgba: picture.into_rgba8() })
}

/// Writes the results. They are on the disk before the engine moves them into place: after a power cut, half a draft would
/// look like a whole one.
fn keep(into: &Path, mesh: &Mesh, beside: Option<(&str, &[u8])>) -> Result<(), Trouble> {
    let write = || {
        fs::create_dir_all(into)?;
        let model = File::create(into.join(MODEL_PLY))?;
        write_ply(mesh, &model)?;
        model.sync_all()?;
        let Some((name, bytes)) = beside else { return Ok(()) };
        let mut other = File::create(into.join(name))?;
        other.write_all(bytes)?;
        other.sync_all()
    };
    write().map_err(cant_save)
}

fn cant_save(error: io::Error) -> Trouble {
    Kind::CantSave.because(format!("the files could not be written: {error}"))
}

/// Where a file grows until it is whole.
pub(crate) fn part(folder: &Path, file: &ModelFile) -> PathBuf {
    folder.join(format!("{}.part", file.name))
}

/// How many bytes of the files are there already.
pub(crate) fn loaded(folder: &Path, files: &[ModelFile]) -> u64 {
    let part = |file| part(folder, file).metadata().map_or(0, |info| info.len());
    files.iter().map(|file| if file.is_in(folder) { file.size } else { part(file).min(file.size) }).sum()
}

/// Loads the files that aren't in the folder yet. What has arrived stays, so that the next try can go on from there. `hear`
/// gets the bytes that are there, and how many there will be.
fn load(folder: &Path, files: &[ModelFile], hear: &mut dyn FnMut(u64, u64)) -> Result<(), Trouble> {
    fs::create_dir_all(folder).map_err(cant_save)?;
    let of = files.iter().map(|file| file.size).sum();
    let mut before = loaded(folder, files);
    hear(before, of);
    for file in files.iter().filter(|file| !file.is_in(folder)) {
        let part = part(folder, file);
        // If it arrives damaged, it is loaded once more.
        let mut is_second = false;
        loop {
            let begun = part.metadata().map_or(0, |info| info.len()).min(file.size);
            let mut last = Instant::now();
            fetch(file, &part, &mut |size| {
                if last.elapsed() > BETWEEN_NEWS {
                    last = Instant::now();
                    hear(before - begun + size, of);
                }
            })?;
            if file.check(&part).is_ok() {
                before = before - begun + file.size;
                break;
            }
            fs::remove_file(&part).map_err(cant_save)?;
            if is_second {
                let text = format!("the file {} arrived damaged twice. Try again later", file.name);
                return Err(Kind::NotLoaded.because(text));
            }
            before -= begun;
            is_second = true;
        }
        fs::rename(&part, folder.join(file.name)).map_err(cant_save)?;
        hear(before, of);
    }
    Ok(())
}

/// Lets a file grow to its full size. Goes on by itself where the connection broke, as long as more arrives.
fn fetch(file: &ModelFile, part: &Path, hear: &mut dyn FnMut(u64)) -> Result<(), Trouble> {
    let (mut without_more, mut is_anew) = (0, false);
    loop {
        let mut out = OpenOptions::new().create(true).append(true).open(part).map_err(cant_save)?;
        let begun = out.metadata().map_err(cant_save)?.len();
        if begun >= file.size {
            // Too much is as damaged as wrong bytes, and the check says so.
            return Ok(());
        }
        let (mut end, status, mut problem) = transfer(file, begun, &mut out, hear)?;
        if end >= file.size {
            return out.sync_all().map_err(cant_save);
        }
        if status == Some(0) {
            // The server thinks that this was all. So it was something else, such as the page of a hotel's network.
            problem = format!("the server sent only {} of {} bytes", end - begun, file.size - begun);
            out.set_len(begun).map_err(cant_save)?;
            end = begun;
        }
        if status == Some(NO_RANGES) && !is_anew {
            out.set_len(0).map_err(cant_save)?;
            is_anew = true;
            continue;
        }
        without_more = if end > begun { 0 } else { without_more + 1 };
        if without_more > PAUSES.len() {
            let text = format!(
                "the AI model could not be loaded ({problem}). Check the internet connection. What has arrived stays, \
                 and the next try goes on from there"
            );
            return Err(Kind::NotLoaded.because(text));
        }
        if without_more > 0 {
            sleep(PAUSES[without_more - 1]);
        }
    }
}

/// How curl ends if the server can only send a file from its beginning.
const NO_RANGES: i32 = 33;

/// Appends what comes from the address of a file, from byte `begun` on. Returns the size in the end, and how and why curl
/// ended. If more comes than the file has, it stops after one byte too many.
/// The program curl is on every Mac, and it knows the certificates and the proxy of the system.
fn transfer(
    file: &ModelFile,
    begun: u64,
    out: &mut File,
    hear: &mut dyn FnMut(u64),
) -> Result<(u64, Option<i32>, String), Trouble> {
    let broken = |e: io::Error| Kind::NotLoaded.because(format!("the AI model could not be loaded: {e}"));
    let mut curl = Command::new("/usr/bin/curl")
        // Nothing from the person's own settings.
        .args(["--disable", "--fail", "--silent", "--show-error", "--location", "--proto-redir", "=https"])
        // A connection without any life ends after a minute.
        .args(["--connect-timeout", "30", "--speed-limit", "1000", "--speed-time", "60"])
        .args(["--continue-at", &begun.to_string(), file.url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(broken)?;
    let (mut size, mut piece) = (begun, vec![0; 1 << 20]);
    let mut incoming = curl.stdout.take().expect("it was asked for").take(file.size - begun + 1);
    let result = loop {
        match incoming.read(&mut piece) {
            Ok(0) => break Ok(()),
            Ok(count) => {
                if let Err(e) = out.write_all(&piece[..count]) {
                    break Err(cant_save(e));
                }
                size += count as u64;
                hear(size);
            }
            Err(e) => break Err(broken(e)),
        }
    };
    // Whoever writes to a closed pipe ends.
    drop(incoming);
    let end = curl.wait_with_output().map_err(broken)?;
    result?;
    Ok((size, end.status.code(), String::from_utf8_lossy(&end.stderr).trim().to_owned()))
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader},
        net::{TcpListener, TcpStream},
        sync::{Arc, Mutex},
    };

    use super::*;

    const CONTENT: &[u8] = b"0123456789";
    const SHA256: &str = "84d89877f0d4041efb6bf91a16f0248f2fd573e6af05c19f96bedb9f882f7882";

    /// How a server treats one request.
    #[derive(Clone, Copy)]
    enum Serves {
        /// The rest, or only so many bytes of it before the connection breaks.
        Rest(usize),
        /// The same, but wrong.
        Wrong,
        /// The whole file, whatever was asked for.
        Whole,
        /// A page that has nothing to do with it.
        Page,
        /// Bytes without an end.
        Endless,
        Nothing,
    }

    /// A server for one file, and the bytes from which each request wanted to go on. The last way counts for the rest.
    fn server(ways: &'static [Serves]) -> (ModelFile, Arc<Mutex<Vec<usize>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let asked = Arc::<Mutex<Vec<usize>>>::default();
        let list = asked.clone();
        thread::spawn(move || {
            for (i, stream) in listener.incoming().enumerate() {
                let from = answer(stream.unwrap(), ways[i.min(ways.len() - 1)]);
                list.lock().unwrap().push(from);
            }
        });
        let file = ModelFile { name: "file", url: url.leak(), size: CONTENT.len() as u64, sha256: SHA256 };
        (file, asked)
    }

    fn answer(mut stream: TcpStream, way: Serves) -> usize {
        let lines = BufReader::new(stream.try_clone().unwrap()).lines();
        let head: Vec<_> = lines.map(|line| line.unwrap()).take_while(|line| !line.is_empty()).collect();
        let range = head.iter().find_map(|line| line.strip_prefix("Range: bytes=")?.strip_suffix('-'));
        let from: usize = range.map_or(0, |from| from.parse().unwrap());
        let (status, content) = match way {
            Serves::Rest(_) if from > 0 => ("206 Partial Content", &CONTENT[from..]),
            Serves::Wrong => ("200 OK", b"012345678X".as_slice()),
            Serves::Nothing => ("404 Not Found", b"gone".as_slice()),
            Serves::Page => ("200 OK", b"<html>".as_slice()),
            _ => ("200 OK", CONTENT),
        };
        let count = if let Serves::Rest(count) = way { count.min(content.len()) } else { content.len() };
        let range = format!("Content-Range: bytes {from}-{}/{}", CONTENT.len() - 1, CONTENT.len());
        let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n{range}\r\n\r\n", content.len());
        if let Serves::Endless = way {
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
            while stream.write_all(&[7; 1 << 16]).is_ok() {}
            return from;
        }
        stream.write_all(&[head.as_bytes(), &content[..count]].concat()).unwrap();
        from
    }

    #[test]
    fn a_download_goes_on_where_it_broke_off() {
        let folder = tempfile::tempdir().unwrap();
        let (file, asked) = server(&[Serves::Rest(4), Serves::Rest(3), Serves::Rest(99)]);
        // Something is there from the last time.
        fs::write(part(folder.path(), &file), &CONTENT[..2]).unwrap();
        let mut heard = Vec::new();
        assert_eq!(loaded(folder.path(), &[file]), 2);
        load(folder.path(), &[file], &mut |done, of| heard.push((done, of))).unwrap();
        assert_eq!(*asked.lock().unwrap(), [2, 6, 9]);
        assert_eq!(heard, [(2, 10), (10, 10)]);
        assert_eq!(fs::read(folder.path().join("file")).unwrap(), CONTENT);
        assert!(file.is_in(folder.path()) && !part(folder.path(), &file).exists());
        // Whatever is there isn't loaded again.
        load(folder.path(), &[file], &mut |_, _| {}).unwrap();
        assert_eq!(asked.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_damaged_file_is_loaded_once_more() {
        let folder = tempfile::tempdir().unwrap();
        let (file, _) = server(&[Serves::Wrong, Serves::Rest(99)]);
        load(folder.path(), &[file], &mut |_, _| {}).unwrap();
        assert_eq!(fs::read(folder.path().join("file")).unwrap(), CONTENT);

        let folder = tempfile::tempdir().unwrap();
        let (file, asked) = server(&[Serves::Wrong]);
        let trouble = load(folder.path(), &[file], &mut |_, _| {}).unwrap_err();
        assert_eq!((trouble.kind, asked.lock().unwrap().len()), (Kind::NotLoaded, 2));
        assert!(trouble.text.starts_with("the file file arrived damaged twice"), "{}", trouble.text);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0, "nothing wrong stays");
    }

    #[test]
    fn a_download_without_an_end_says_why() {
        let folder = tempfile::tempdir().unwrap();
        let (file, asked) = server(&[Serves::Nothing]);
        fs::write(part(folder.path(), &file), &CONTENT[..5]).unwrap();
        let trouble = load(folder.path(), &[file], &mut |_, _| {}).unwrap_err();
        assert_eq!((trouble.kind, asked.lock().unwrap().len()), (Kind::NotLoaded, 3));
        assert!(trouble.text.contains("404"), "{}", trouble.text);
        assert_eq!(loaded(folder.path(), &[file]), 5, "what has arrived stays");

        // Something else than the file, in full. Nothing of it stays.
        let folder = tempfile::tempdir().unwrap();
        let (file, _) = server(&[Serves::Page]);
        let trouble = load(folder.path(), &[file], &mut |_, _| {}).unwrap_err();
        assert!(trouble.text.contains("(the server sent only 6 of 10 bytes)"), "{}", trouble.text);
        assert_eq!(loaded(folder.path(), &[file]), 0);

        // A server that can't go on in the middle.
        let (file, _) = server(&[Serves::Whole]);
        load(folder.path(), &[file], &mut |_, _| {}).unwrap();
        assert_eq!(fs::read(folder.path().join("file")).unwrap(), CONTENT);
    }

    #[test]
    fn too_much_is_not_taken_in() {
        let folder = tempfile::tempdir().unwrap();
        let (file, _) = server(&[Serves::Endless]);
        let mut most = 0;
        let trouble = load(folder.path(), &[file], &mut |done, _| most = most.max(done)).unwrap_err();
        assert!(trouble.text.contains("damaged twice"), "{}", trouble.text);
        assert!(most <= file.size + 1, "{most}");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_damaged_file_of_the_ai_model_goes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("file");
        let file = ModelFile { name: "file", url: "", size: CONTENT.len() as u64, sha256: SHA256 };
        let explained = |is_chosen| {
            let error = Error::File(path.display().to_string(), "nothing in it".into());
            explained(error, folder.path(), &[file], is_chosen)
        };
        fs::write(&path, CONTENT).unwrap();
        assert_eq!(explained(false).kind, Kind::Other, "nothing is wrong with the file");
        fs::write(&path, b"012345678X").unwrap();
        let trouble = explained(true);
        assert!(trouble.text.ends_with("file is damaged. Replace it") && path.exists(), "{}", trouble.text);
        assert_eq!(explained(false).kind, Kind::NotLoaded);
        assert!(!path.exists());
    }

    #[test]
    fn one_helper_waits_for_another() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("lock");
        let first = shared(&path).unwrap();
        first.lock().unwrap();
        // As if somebody else had made it.
        let mut rights = fs::metadata(&path).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&path, rights).unwrap();
        let second = shared(&path).unwrap();
        assert!(second.try_lock().is_err());
        drop(first);
        // Programs that other tests are just starting can hold it for a moment.
        crate::tests::until(|| second.try_lock().is_ok());
    }

    #[test]
    fn nothing_but_a_file_is_locked() {
        let folder = tempfile::tempdir().unwrap();
        let pipe = folder.path().join("pipe");
        assert!(Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        for path in [&pipe, folder.path()] {
            assert!(shared(path).is_err(), "{}", path.display());
        }
    }
}
