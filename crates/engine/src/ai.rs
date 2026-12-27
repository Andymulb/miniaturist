//! The AI model that turns photos into 3D models: where it is, what this computer can do with it, and the helper that
//! works with it.

use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    path::{PathBuf, absolute},
    process::{Child, Command, Stdio},
    sync::{
        OnceLock,
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};

use miniaturist_generate::{
    NEEDED_MEMORY,
    files::{COLOR_MODEL, MODEL, ModelFile},
    usable_memory,
};
use nix::sys::statvfs::statvfs;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{
    Engine,
    disk::write_whole,
    helper::{Kind, Request, Said, Task, Trouble, loaded},
    refused::{Refusal, Refused},
    work::{Doing, Progress, Work},
};

/// A person accepts this licence by loading the AI model.
pub const DINOV3_LICENCE: &str = "https://ai.meta.com/resources/models-and-libraries/dinov3-license/";

/// So much more than the AI model has to be free on the disk, in bytes.
const SPARE: u64 = 2_000_000_000;

/// The file that every helper locks. Its place depends on nothing, neither on the person nor on their settings, so that there
/// is only one helper on the whole computer.
const LOCK: &str = "/tmp/miniaturist-helper.lock";

/// How often it looks whether the work was stopped.
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);

/// The file with the [`Pace`], in the folder with the projects.
pub(crate) const PACE: &str = ".engine-pace.json";

/// What the engine needs to work with the AI model.
pub(crate) struct Ai {
    pub folder: PathBuf,
    /// What makes 3D models.
    pub files: Vec<ModelFile>,
    /// What makes their colours besides.
    pub colour_files: Vec<ModelFile>,
    /// The program that becomes the helper with the command `helper`.
    pub program: PathBuf,
    /// See [`Request::lock`].
    pub lock: PathBuf,
    /// How much memory the graphics chip may use, in bytes, as soon as somebody has asked.
    pub memory: OnceLock<u64>,
}

/// What a page has to know about the AI model before a person decides.
#[derive(Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct AiModel {
    /// This computer can make 3D models from photos. That needs a Mac with enough memory.
    pub is_possible: bool,
    /// So many bytes have to be loaded first. 0 as soon as the AI model is there.
    pub to_load_bytes: u64,
    /// The same for the further part that makes colours from photos.
    pub colours_to_load_bytes: u64,
    /// Address of Meta's licence for the part DINOv3. A person accepts it by loading the AI model.
    pub licence: &'static str,
    /// How long this computer usually takes for one draft. None as long as it hasn't made any.
    pub draft_seconds: Option<u32>,
    /// The same for the finished model.
    pub finish_seconds: Option<u32>,
    /// The same for the colours from the photo.
    pub colour_seconds: Option<u32>,
    /// Whether the person wanted colours when they last finished a draft.
    pub with_colours: bool,
}

/// How long the last drafts, finished models and colours took on this computer, in seconds.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Pace {
    drafts: Vec<f32>,
    finished: Vec<f32>,
    colours: Vec<f32>,
}

impl Pace {
    fn of(&mut self, doing: Doing) -> &mut Vec<f32> {
        match doing {
            Doing::Drafting => &mut self.drafts,
            Doing::MakingColours => &mut self.colours,
            _ => &mut self.finished,
        }
    }
}

/// The one in the middle.
fn median(seconds: &[f32]) -> Option<f32> {
    let mut sorted = seconds.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

/// The folder that a person has chosen for the AI model with the variable `MINIATURIST_MODEL`. Its files may be links.
pub(crate) fn chosen_folder() -> Option<PathBuf> {
    env::var_os("MINIATURIST_MODEL").filter(|name| !name.is_empty()).map(PathBuf::from)
}

fn usual_folder() -> Option<PathBuf> {
    env::home_dir().map(|home| home.join("Library/Application Support/Miniaturist/model"))
}

impl Ai {
    pub fn new() -> io::Result<Self> {
        let folder =
            chosen_folder().or_else(usual_folder).ok_or_else(|| io::Error::other("no home folder"))?;
        Ok(Self {
            folder: absolute(folder)?,
            files: MODEL.into(),
            colour_files: COLOR_MODEL.into(),
            program: env::current_exe()?,
            lock: LOCK.into(),
            memory: OnceLock::new(),
        })
    }

    fn is_possible(&self) -> bool {
        *self.memory.get_or_init(usable_memory) >= NEEDED_MEMORY
    }

    /// The files of each part that isn't whole yet. Only `with_colours` needs the second one.
    fn missing(&self, with_colours: bool) -> Vec<ModelFile> {
        let colours = self.colour_files.as_slice();
        let mut parts = vec![self.files.as_slice(), if with_colours { colours } else { &[] }];
        parts.retain(|part| !part.iter().all(|file| file.is_in(&self.folder)));
        parts.concat()
    }

    /// Bytes of these files that aren't there yet.
    fn to_load(&self, files: &[ModelFile]) -> u64 {
        files.iter().map(|file| file.size).sum::<u64>() - loaded(&self.folder, files)
    }

    /// Whether everything is there that makes 3D models.
    pub fn is_there(&self) -> bool {
        self.missing(false).is_empty()
    }

    /// Fails if this computer can't make 3D models from photos.
    pub fn check_computer(&self) -> Result<(), Refused> {
        if self.is_possible() {
            return Ok(());
        }
        let why = match self.memory.get() {
            Some(0) | None => {
                "This computer can't make 3D models from photos: that needs a Mac with an Apple chip.".into()
            }
            Some(memory) => format!(
                "This Mac has too little memory to make 3D models from photos. Its graphics chip may use {}, but {} are \
                 needed, as on a Mac with 16 GB.",
                gigabytes(*memory),
                gigabytes(NEEDED_MEMORY)
            ),
        };
        Err(Refusal::NotThisComputer
            .because(format!("{why} add_files takes a 3D model that was made elsewhere.")))
    }

    /// Bytes that have to be loaded first, if the disk has room for them. `None` if everything needed is there.
    pub fn check_disk(&self, with_colours: bool) -> Result<Option<u64>, Refused> {
        let files = self.missing(with_colours);
        if files.is_empty() {
            return Ok(None);
        }
        let missing = self.to_load(&files);
        let needed = missing + SPARE;
        // The folder itself may not be there yet.
        let disk = self.folder.ancestors().find_map(|folder| statvfs(folder).ok());
        // A block count has 32 bits on a Mac and 64 elsewhere.
        #[cfg_attr(not(target_os = "macos"), expect(clippy::useless_conversion))]
        let free = disk.map_or(u64::MAX, |disk| u64::from(disk.blocks_available()) * disk.fragment_size());
        if free < needed {
            let text = format!(
                "There isn't enough room for the AI model: {} are needed, and {} are free. Make room on the disk, \
                 then try again.",
                gigabytes(needed),
                gigabytes(free)
            );
            return Err(Refusal::NoSpace { needed_bytes: needed, free_bytes: free }.because(text));
        }
        Ok(Some(missing))
    }

    /// Starts the helper, without letting the Mac sleep meanwhile.
    fn start(&self, task: Task) -> io::Result<Child> {
        let mut command = if cfg!(target_os = "macos") {
            // It becomes the helper itself, so ending it ends that.
            let mut caffeinate = Command::new("/usr/bin/caffeinate");
            caffeinate.arg("-i").arg(&self.program);
            caffeinate
        } else {
            Command::new(&self.program)
        };
        let mut child = command.arg("helper").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let request = Request { model: self.folder.clone(), lock: self.lock.clone(), task };
        let line = serde_json::to_string(&request)? + "\n";
        // The input stays open: the helper ends when it closes.
        child.stdin.as_mut().expect("it was asked for").write_all(line.as_bytes())?;
        Ok(child)
    }
}

/// With one decimal place, and never 0 for something.
pub(crate) fn gigabytes(bytes: u64) -> String {
    let least = if bytes > 0 { 0.1 } else { 0.0 };
    format!("{:.1} GB", (bytes as f64 / 1e9).max(least))
}

/// A process that ends when nobody needs it any more.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Engine {
    /// What pages have to know about the AI model.
    pub(crate) fn ai_model(&self) -> AiModel {
        let pace = self.pace();
        let usual = |seconds: &[f32]| median(seconds).map(|seconds| seconds.round() as u32);
        AiModel {
            is_possible: self.ai.is_possible(),
            to_load_bytes: self.ai.to_load(&self.ai.files),
            colours_to_load_bytes: self.ai.to_load(&self.ai.colour_files),
            licence: DINOV3_LICENCE,
            draft_seconds: usual(&pace.drafts),
            finish_seconds: usual(&pace.finished),
            colour_seconds: usual(&pace.colours),
            with_colours: self.with_colours(),
        }
    }

    fn pace(&self) -> Pace {
        let text = fs::read(self.home().join(PACE)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    /// Notes how long something took.
    fn keep_pace(&self, of: Doing, seconds: f32) {
        const KEPT: usize = 9;
        let mut pace = self.pace();
        let list = pace.of(of);
        list.push(seconds);
        list.drain(..list.len().saturating_sub(KEPT));
        let _ = serde_json::to_vec(&pace).map(|text| write_whole(&self.home().join(PACE), &text));
    }

    /// Loads what is missing of the AI model: in one go, with one number for how far it is.
    pub(crate) fn load_ai_model(&self, with_colours: bool, work: &Work) -> Result<(), Refused> {
        let files = self.ai.missing(with_colours);
        if files.is_empty() {
            return Ok(());
        }
        let bytes = self.ai.to_load(&files);
        let task = Task::Load { files: files.iter().map(|file| file.name.into()).collect() };
        let mut first = None;
        let result = self.help(task, Doing::LoadingAiModel, work, &|| Ok(()), &mut |done, of| {
            let (begin, before) = *first.get_or_insert((Instant::now(), done));
            let (time, arrived) = (begin.elapsed().as_secs_f64(), done.saturating_sub(before) as f64);
            // The first seconds say little about the rest.
            let is_known = time > 10.0 && arrived > 0.0;
            let left = is_known.then(|| (of.saturating_sub(done) as f64 * time / arrived) as u32);
            Progress { seconds_left: left, ..Progress::of(done, of) }
        });
        self.news.tell_change();
        result.map_err(|refused| match self.ai.check_disk(with_colours) {
            Ok(Some(left)) if left < bytes => {
                refused.retold(|why| format!("{why} {} are still missing.", gigabytes(left)))
            }
            _ => refused,
        })
    }

    /// Makes a draft, the finished model from one, or its colours. `drafts` holds the number of the draft and that of the last
    /// one that this work will make. It ends as soon as `is_wanted` fails.
    pub(crate) fn make_from_photo(
        &self,
        task: Task,
        doing: Doing,
        drafts: [Option<u32>; 2],
        work: &Work,
        is_wanted: &dyn Fn() -> Result<(), Refused>,
    ) -> Result<(), Refused> {
        let [draft, last_draft] = drafts;
        let usual = median(self.pace().of(doing));
        let later = draft.zip(last_draft).map_or(0, |(draft, last)| last - draft) as f32;
        let mut begin = Instant::now();
        self.help(task, doing, work, is_wanted, &mut |done, of| {
            if done == 0 {
                begin = Instant::now();
            }
            let left = usual.map(|usual| (usual - begin.elapsed().as_secs_f32()).max(0.0) + later * usual);
            let seconds_left = left.map(|left| left.round() as u32).filter(|left| *left > 0);
            Progress { draft, last_draft, seconds_left, ..Progress::of(done, of) }
        })?;
        self.keep_pace(doing, begin.elapsed().as_secs_f32());
        Ok(())
    }

    /// Lets a helper do something, and ends it if the work is stopped or `is_wanted` fails. `follow` turns what it has done
    /// into progress.
    fn help(
        &self,
        task: Task,
        doing: Doing,
        work: &Work,
        is_wanted: &dyn Fn() -> Result<(), Refused>,
        follow: &mut dyn FnMut(u64, u64) -> Progress,
    ) -> Result<(), Refused> {
        work.go_on()?;
        let failed = |why: &dyn std::fmt::Display| {
            Refused::from(format!("The helper process failed: {why}. Try again."))
        };
        let mut helper = Running(self.ai.start(task).map_err(|e| failed(&e))?);
        let out = helper.0.stdout.take().expect("it was asked for");
        let (heard, news) = channel();
        thread::spawn(move || {
            let lines = BufReader::new(out).lines().map_while(Result::ok);
            lines.filter_map(|line| serde_json::from_str(&line).ok()).try_for_each(|said| heard.send(said))
        });
        loop {
            match news.recv_timeout(BETWEEN_LOOKS) {
                Ok(Said::Waits) => work.step(Doing::Waiting),
                Ok(Said::Begins) => work.step(doing),
                Ok(Said::Did { done, of }) => work.progress(doing, follow(done, of)),
                Ok(Said::Finished) => return Ok(()),
                Ok(Said::Failed(trouble)) => return Err(trouble.into()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    let end = helper.0.wait().map_err(|e| failed(&e))?;
                    info!(%end, "the helper ended without a result");
                    return Err(failed(&end));
                }
            }
            work.go_on()?;
            is_wanted()?;
        }
    }
}

impl From<Trouble> for Refused {
    fn from(Trouble { kind, text }: Trouble) -> Self {
        let reason = match kind {
            Kind::PhotoRefused => Refusal::PhotoRefused,
            Kind::NoSubject => Refusal::NoSubject,
            Kind::NoShape => Refusal::NoShape,
            Kind::NotLoaded => Refusal::NotLoaded,
            Kind::CantSave => Refusal::CantSave,
            Kind::Other => Refusal::Other,
        };
        reason.because(format!("{}.", capitalised(&text)))
    }
}

fn capitalised(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// Removes the AI model from its usual folder. One that a person has chosen stays, because other programs may use it. Returns
/// that.
pub fn remove_ai_model() -> Option<PathBuf> {
    let chosen = chosen_folder();
    if let (None, Some(folder)) = (&chosen, usual_folder()) {
        let _ = fs::remove_dir_all(&folder);
        // This only works if nothing else is in it.
        let _ = folder.parent().map(fs::remove_dir);
    }
    chosen
}
