//! Work that goes on while nobody waits for it, and questions that wait for a person's click.

use std::{
    io,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use miniaturist_figure::Step;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::Serialize;
use serde_json::json;

use crate::{
    Answer, Caller,
    history::HistoryEntry,
    now::News,
    operations::Operation,
    refused::{Refusal, Refused},
    secret, words,
};

/// Why stopped work ends. Nobody gets to read it: whoever stopped the work has already said why.
const STOPPED: &str = "It was stopped.";

/// The work of one operation.
pub(crate) struct Work {
    pub id: String,
    /// Name of the operation.
    operation: &'static str,
    pub by: Caller,
    inner: Mutex<Inner>,
    moved: Condvar,
    news: News,
}

struct Inner {
    stage: Stage,
    /// The project it is about, as soon as that is known.
    project: Option<String>,
    /// What has already been done and saved, in a sentence.
    done: String,
    /// Somebody has been told about the question.
    told: bool,
    /// See [`WorkNow::is_beside`].
    is_beside: bool,
}

impl Inner {
    /// The answer of work that failed. It names the project: a new one is there even if no figure comes out of it.
    fn failed(&self, refused: Refused) -> Answer {
        let mut answer = Answer::failed(refused.retold(|why| join(&self.done, &why)));
        if let Some(project) = &self.project {
            answer.data["project"] = project.clone().into();
        }
        answer
    }
}

enum Stage {
    Running(Doing, Option<Progress>),
    /// Waits for a person's click, which the app takes at this address.
    Asking(Asks, String),
    /// The person clicked: true if they agree.
    Clicked(bool),
    /// Changes, writes or deletes something, so it's too late to stop it.
    Committed,
    Over(Answer, Instant),
}

/// What work is busy with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Doing {
    Starting,
    /// Other work comes first: on the same project or, when 3D models are made from photos, on any.
    Waiting,
    ReadingPhotos,
    ReadingModel,
    Standing,
    Closing,
    Repairing,
    Surface,
    Base,
    Checking,
    Comparing,
    Drawing,
    /// Gives the figure all its colours.
    Colouring,
    /// Loads what is missing of the AI model for photos.
    LoadingAiModel,
    /// Makes drafts of a 3D model from a photo.
    Drafting,
    /// Makes the finished 3D model from a draft.
    Finishing,
    /// Makes colours for a 3D model from its photo.
    MakingColours,
    /// Changes, writes or deletes something.
    Saving,
}

/// How far work is that takes minutes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Progress {
    /// Bytes of the AI model that are there, or steps of the work on this draft, 3D model or its colours.
    pub done: u64,
    /// How many there will be.
    pub of: u64,
    /// Number of the draft that is being made or finished.
    pub draft: Option<u32>,
    /// Number of the last draft that this work makes.
    pub last_draft: Option<u32>,
    /// Until all of it is done, as far as this computer has measured how long it takes.
    pub seconds_left: Option<u32>,
}

impl Progress {
    pub fn of(done: u64, of: u64) -> Self {
        Self { done, of, draft: None, last_draft: None, seconds_left: None }
    }
}

impl From<Step> for Doing {
    fn from(step: Step) -> Self {
        match step {
            Step::Place => Self::Standing,
            Step::Close => Self::Closing,
            Step::Repair => Self::Repairing,
            Step::Surface => Self::Surface,
            Step::Base => Self::Base,
            Step::Check => Self::Checking,
        }
    }
}

/// What `data` holds in an answer that comes before the work is finished. "wait" gets the rest.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Unfinished {
    /// Id of the project, as soon as that is known.
    pub project: Option<String>,
    pub work: String,
    /// What it is busy with, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// Address of the question that a person has to answer with a click.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_at: Option<String>,
}

/// Unfinished work, for the pages that show it.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct WorkNow {
    pub work: String,
    #[schemars(schema_with = "any_operation")]
    pub operation: &'static str,
    pub project: Option<String>,
    pub by: Caller,
    /// `None` while it waits for a click.
    pub doing: Option<Doing>,
    /// Only while the AI model works or is being loaded.
    pub progress: Option<Progress>,
    /// What it waits for.
    pub asks: Option<Asks>,
    /// It makes colours from the photo, which takes minutes. Everything else can be done with the project meanwhile.
    pub is_beside: bool,
}

fn any_operation(_: &mut SchemaGenerator) -> Schema {
    let names: Vec<_> = Operation::list().into_iter().map(|entry| entry.name).collect();
    json_schema!({"enum": names})
}

/// Something that only a person may allow: to load the AI model, to export or, without either of them, to delete a project.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub(crate) struct Asks {
    /// The name of the project.
    pub name: String,
    /// How much of the AI model has to be loaded.
    pub load_bytes: Option<u64>,
    /// DINOv3 is among it. With their yes, a person accepts Meta's licence.
    pub with_licence: bool,
    /// For the files of an export.
    pub folder: Option<PathBuf>,
    pub open_in_slicer: bool,
    /// Whether the figure for an export passed its print check.
    pub passed: Option<bool>,
    /// What agents have changed since the last export that the person made or allowed, as far as it still counts. The
    /// oldest change comes first.
    pub changes: Vec<HistoryEntry>,
    /// The figure as it was before the first of them. None if it isn't there any more, or if there never was one.
    pub before: Option<Before>,
}

/// An earlier figure to compare with.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub(crate) struct Before {
    /// Stands for this figure and no other.
    pub figure: String,
    /// Height of its base's upper side; 0 without a base.
    pub base_top_mm: f32,
}

impl Work {
    fn new(id: String, operation: &'static str, by: Caller, news: News) -> Self {
        let stage = Stage::Running(Doing::Starting, None);
        let inner = Inner { stage, project: None, done: String::new(), told: false, is_beside: false };
        Self { id, operation, by, inner: Mutex::new(inner), moved: Condvar::new(), news }
    }

    /// Tells what comes next.
    pub fn step(&self, step: Doing) {
        self.run_on(step, None);
    }

    /// Tells how far a step is.
    pub fn progress(&self, step: Doing, progress: Progress) {
        self.run_on(step, Some(progress));
    }

    fn run_on(&self, step: Doing, progress: Option<Progress>) {
        let mut inner = self.lock();
        let is_news = match inner.stage {
            Stage::Running(now, so_far) => (now, so_far) != (step, progress),
            // The person has agreed, and it takes a while.
            Stage::Clicked(true) => true,
            _ => false,
        };
        if is_news {
            inner.stage = Stage::Running(step, progress);
            self.news.tell();
        }
    }

    /// Notes whether everything else can be done with the project from now on. See [`WorkNow::is_beside`].
    pub fn beside(&self, is_beside: bool) {
        self.lock().is_beside = is_beside;
        self.news.tell();
    }

    /// Notes which project the work is about.
    pub fn belongs_to(&self, project: &str) {
        self.lock().project = Some(project.into());
        self.news.tell();
    }

    pub fn project(&self) -> Option<String> {
        self.lock().project.clone()
    }

    /// Notes what has been done and saved, whatever happens to the rest of the work. The rest can be stopped again.
    pub fn done(&self, sentence: &str) {
        let mut inner = self.lock();
        inner.done = sentence.into();
        if matches!(inner.stage, Stage::Committed) {
            inner.stage = Stage::Running(Doing::Starting, None);
            self.news.tell();
        }
    }

    /// True as soon as nobody needs the result any more, because the work was stopped.
    pub fn is_over(&self) -> bool {
        matches!(self.lock().stage, Stage::Over(..))
    }

    /// True while it waits for a person's click.
    pub fn is_asking(&self) -> bool {
        matches!(self.lock().stage, Stage::Asking(..))
    }

    /// Fails if the work was stopped.
    pub fn go_on(&self) -> Result<(), Refused> {
        if self.is_over() { Err(STOPPED.into()) } else { Ok(()) }
    }

    /// Ends the work, unless it was stopped before. An error is a sentence for the caller.
    pub fn finish(&self, result: Result<Answer, Refused>) {
        let mut inner = self.lock();
        if !matches!(inner.stage, Stage::Over(..)) {
            let answer = result.unwrap_or_else(|refused| inner.failed(refused));
            inner.stage = Stage::Over(answer, Instant::now());
            self.tell();
        }
    }

    /// Stops the work. Returns false if it's too late for that.
    pub fn stop(&self, reason: impl Into<Refused>) -> bool {
        let mut inner = self.lock();
        let in_time = !matches!(inner.stage, Stage::Over(..) | Stage::Committed);
        if in_time {
            inner.stage = Stage::Over(inner.failed(reason.into()), Instant::now());
            self.tell();
        }
        in_time
    }

    /// Call it before something that lasts. From here on, the work can't be stopped until that is [`Self::done`]. Fails if
    /// it was stopped before.
    pub fn commit(&self) -> Result<(), Refused> {
        self.enter(Stage::Committed)
    }

    /// Puts a question to a person.
    pub fn ask(&self, asks: Asks, address: String) -> Result<(), Refused> {
        self.enter(Stage::Asking(asks, address))
    }

    fn enter(&self, stage: Stage) -> Result<(), Refused> {
        let mut inner = self.lock();
        if matches!(inner.stage, Stage::Over(..)) {
            return Err(STOPPED.into());
        }
        inner.stage = stage;
        self.tell();
        Ok(())
    }

    /// Waits until the person answers the question. An error is the end of the work: "No", or no answer in time.
    pub fn wait_for_click(&self, patience: Duration) -> Result<(), Refused> {
        let deadline = Instant::now() + patience;
        let mut inner = self.lock();
        loop {
            match inner.stage {
                Stage::Clicked(true) => return Ok(()),
                Stage::Clicked(false) => return Err("The answer was \"No\", so nothing was done.".into()),
                Stage::Over(..) => return Err(STOPPED.into()),
                _ if Instant::now() >= deadline => {
                    return Err(
                        "Nobody answered in time, so nothing was done. Ask again if it's still wanted."
                            .into(),
                    );
                }
                _ => inner = self.sleep(inner, deadline),
            }
        }
    }

    /// Passes on the click. Returns false if there is no question any more, or if somebody has already answered it.
    fn click(&self, yes: bool) -> bool {
        let mut inner = self.lock();
        let is_asking = matches!(inner.stage, Stage::Asking(..));
        if is_asking {
            inner.stage = Stage::Clicked(yes);
            self.tell();
        }
        is_asking
    }

    /// Waits until the work is over or has a question that nobody was told about yet, but not longer than until the
    /// deadline.
    pub fn wait(&self, deadline: Instant) -> Answer {
        let mut inner = self.lock();
        loop {
            match &inner.stage {
                Stage::Over(answer, _) => return answer.clone(),
                Stage::Asking(..) if !inner.told => {
                    inner.told = true;
                    return self.unfinished(&inner);
                }
                _ if Instant::now() >= deadline => return self.unfinished(&inner),
                _ => inner = self.sleep(inner, deadline),
            }
        }
    }

    fn unfinished(&self, inner: &Inner) -> Answer {
        let (project, work) = (inner.project.clone(), self.id.clone());
        let mut data = Unfinished { project, work, step: None, confirm_at: None };
        let text = match &inner.stage {
            Stage::Asking(Asks { name, load_bytes, with_licence, folder, .. }, address) => {
                data.confirm_at = Some(address.clone());
                let (question, then) = match (load_bytes, folder) {
                    (Some(bytes), _) => (
                        format!("Load the AI model? {}", words::ai_model(*bytes, *with_licence)),
                        "it is loaded and the work goes on".into(),
                    ),
                    (None, Some(folder)) => {
                        (format!("Export \"{name}\"?"), format!("the files go to {}", folder.display()))
                    }
                    (None, None) => (format!("Delete \"{name}\" for good?"), "the project is gone".into()),
                };
                format!(
                    "{question} Only a person may decide this, with a click in the app at {address} in their \
                     browser. If they agree, {then} at once, even if you don't wait. Give them this address, then \
                     call wait with the work \"{}\".",
                    self.id
                )
            }
            Stage::Running(step, progress) => {
                let step = words::doing(*step, progress.as_ref());
                let text = format!("Still working: {step}. Call wait with the work \"{}\".", self.id);
                data.step = Some(step);
                text
            }
            _ => format!("Still working. Call wait with the work \"{}\".", self.id),
        };
        let (text, data) = (join(&inner.done, &text), json!(data));
        Answer { text, data, work: Some(self.id.clone()), ..Answer::default() }
    }

    /// What a page has to know about it. `None` if it is over.
    fn now(&self) -> Option<WorkNow> {
        let inner = self.lock();
        let (doing, progress, asks) = match &inner.stage {
            Stage::Over(..) => return None,
            Stage::Asking(asks, _) => (None, None, Some(asks.clone())),
            Stage::Running(step, progress) => (Some(*step), *progress, None),
            Stage::Clicked(_) | Stage::Committed => (Some(Doing::Saving), None, None),
        };
        let (project, by, is_beside) = (inner.project.clone(), self.by.clone(), inner.is_beside);
        let (work, operation) = (self.id.clone(), self.operation);
        Some(WorkNow { work, operation, project, by, doing, progress, asks, is_beside })
    }

    /// Wakes up everybody who waits for the next stage.
    fn tell(&self) {
        self.moved.notify_all();
        self.news.tell();
    }

    fn sleep<'a>(&self, inner: MutexGuard<'a, Inner>, deadline: Instant) -> MutexGuard<'a, Inner> {
        let time = deadline.saturating_duration_since(Instant::now());
        self.moved.wait_timeout(inner, time).unwrap_or_else(PoisonError::into_inner).0
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }
}

/// All work that isn't forgotten yet, the oldest first.
pub(crate) struct Works {
    all: Mutex<Vec<Arc<Work>>>,
    /// How long an answer stays available.
    keep: Duration,
    news: News,
}

impl Works {
    pub fn new(keep: Duration, news: News) -> Self {
        Self { all: Mutex::default(), keep, news }
    }

    /// Notes new work and forgets what ended long ago.
    pub fn add(&self, operation: &'static str, by: &Caller) -> io::Result<Arc<Work>> {
        let id = format!("work-{}", secret::random(4)?);
        let work = Arc::new(Work::new(id, operation, by.clone(), self.news.clone()));
        let mut all = lock(&self.all);
        all.retain(|old| !matches!(&old.lock().stage, Stage::Over(_, end) if end.elapsed() > self.keep));
        all.push(work.clone());
        self.news.tell();
        Ok(work)
    }

    /// Everything that isn't over yet, the oldest first.
    pub fn now(&self) -> Vec<WorkNow> {
        lock(&self.all).iter().filter_map(|work| work.now()).collect()
    }

    pub fn find(&self, id: &str) -> Option<Arc<Work>> {
        lock(&self.all).iter().find(|work| work.id == id).cloned()
    }

    /// True while something is running or waits for a click.
    pub fn any_unfinished(&self) -> bool {
        lock(&self.all).iter().any(|work| !work.is_over())
    }

    /// The work that has been running longest for a project, and its step. Any other has to wait for it.
    pub fn running(&self, project: &str) -> Option<(String, Doing, Option<Progress>)> {
        lock(&self.all).iter().find_map(|work| match &*work.lock() {
            Inner { stage: Stage::Running(step, progress), project: Some(p), .. } if p == project => {
                Some((work.id.clone(), *step, *progress))
            }
            _ => None,
        })
    }

    /// Passes a click on to the work that asked. Returns false if nobody asks any more.
    pub fn click(&self, work: &str, yes: bool) -> bool {
        self.find(work).is_some_and(|work| work.click(yes))
    }

    /// Stops all work on a project.
    pub fn stop_all_for(&self, project: &str, reason: &str) {
        for work in lock(&self.all).iter().filter(|work| work.project().as_deref() == Some(project)) {
            work.stop(reason);
        }
    }

    /// Stops all work of one operation on a project.
    pub fn stop_operation(&self, operation: &str, project: &str, reason: &str) {
        for work in lock(&self.all).iter().filter(|work| work.operation == operation) {
            if work.project().as_deref() == Some(project) {
                work.stop(Refusal::Stopped.because(reason));
            }
        }
    }

    /// Stops the work beside everything else on a project, see [`WorkNow::is_beside`].
    pub fn stop_beside(&self, project: &str, reason: &str) {
        for work in lock(&self.all).iter().filter(|work| work.lock().is_beside) {
            if work.project().as_deref() == Some(project) {
                work.stop(Refusal::Stopped.because(reason));
            }
        }
    }

    /// Ends every question about a project without a click.
    pub fn void_questions(&self, project: &str, reason: &str) {
        for work in lock(&self.all).iter().filter(|work| work.project().as_deref() == Some(project)) {
            if work.is_asking() {
                work.stop(reason);
            }
        }
    }

    /// Stops all work because the engine ends. Returns false while some of it is too far for that.
    pub fn stop_all(&self) -> bool {
        for work in lock(&self.all).iter() {
            work.stop(if work.is_asking() {
                "The engine ended before somebody answered, so nothing was done. Ask again if it's still wanted."
            } else {
                // Not "ask again": the second time, a repair would be done twice.
                "The engine ended before this was finished. What was done until then is saved."
            });
        }
        !self.any_unfinished()
    }
}

/// Locks even if another thread panicked while it held the lock: whatever is locked here is whole at every moment.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Two texts below each other; just one if the other is empty.
pub(crate) fn join(above: &str, below: &str) -> String {
    if above.is_empty() || below.is_empty() { format!("{above}{below}") } else { format!("{above}\n{below}") }
}
