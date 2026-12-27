use std::{
    collections::HashMap,
    env,
    fs::{self, File, TryLockError},
    io,
    net::Ipv4Addr,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};

use miniaturist_colours::{Colour, Fine, Marked, Markings, Print, Tone};
use miniaturist_figure::Figure;
use miniaturist_geometry::Mesh;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Notify;
use tracing::info;

use crate::{
    Answer, Caller,
    ai::Ai,
    cache::Shelf,
    desk::{Desk, INCOMPLETE},
    disk::write_whole,
    door::Tickets,
    network::{self, Network},
    now::{News, Pages},
    operations::Operation,
    refused::{Refusal, Refused},
    running::{LOCK, version},
    screen::Screen,
    work::{Work, Works, lock},
    workshop::{RealWorkshop, Workshop},
};

/// `wait` answers after this time at the latest. Many agents give up on a call after a minute.
const LONGEST_WAIT: Duration = Duration::from_secs(45);

/// Nobody waits longer than this.
pub(crate) const A_DAY: Duration = Duration::from_secs(24 * 3600);

/// The file with the [`Settings`], in the folder with the projects.
pub(crate) const SETTINGS: &str = ".engine-settings.json";

/// The rest of an operation, carried out in a thread of its own.
type Job = Box<dyn FnOnce(&Engine, &Caller, &Work) -> Result<Answer, Refused> + Send>;

/// The folder with the projects, unless the person has chosen another one.
pub fn usual_home() -> Option<PathBuf> {
    env::home_dir().map(|folder| folder.join("Miniaturist"))
}

/// Keeps the projects and does the work.
pub struct Engine {
    home: PathBuf,
    /// Which build of the program this is.
    pub(crate) version: String,
    pub(crate) workshop: Box<dyn Workshop>,
    pub(crate) ai: Ai,
    pub(crate) screen: Screen,
    pub(crate) times: Times,
    pub(crate) works: Works,
    pub(crate) news: News,
    pub(crate) pages: Pages,
    pub(crate) desks: Mutex<HashMap<String, Arc<Desk>>>,
    pub(crate) models: Shelf<Mesh>,
    pub(crate) figures: Shelf<Figure>,
    pub(crate) prints: Shelf<Print>,
    /// Finished figures in small triangles, for all their colours.
    pub(crate) fines: Shelf<Fine>,
    /// The colours of raw models on them, one for each point.
    pub(crate) carried: Shelf<Vec<[u8; 3]>>,
    /// What brings the colours from a photo to its tone. None if the photo's side wasn't found.
    pub(crate) tones: Shelf<Option<Tone>>,
    /// The markings of raw models, and those of finished figures.
    pub(crate) markings: Shelf<Markings>,
    pub(crate) marked: Shelf<Marked>,
    /// Address of the web server, for example `http://127.0.0.1:8747`.
    pub(crate) address: OnceLock<String>,
    pub(crate) tickets: Tickets,
    /// Where it listens for other computers while the network is on.
    pub(crate) network_address: Ipv4Addr,
    pub(crate) network: Mutex<Option<Network>>,
    /// Locked while the settings are read, changed and written.
    setting: Mutex<()>,
    last_use: Mutex<Instant>,
    /// Nothing was made or read yet, so the engine needs hardly any memory.
    is_fresh: AtomicBool,
    retiring: AtomicBool,
    /// Wakes up whoever waits for the end.
    pub(crate) retired: Notify,
    /// Keeps other engines away from the folder as long as it is open.
    _lock: File,
}

/// How long things last.
#[derive(Clone, Copy)]
pub(crate) struct Times {
    /// Answers of finished work.
    pub answers: Duration,
    /// Questions that nobody answers.
    pub questions: Duration,
    /// Tickets for a new page.
    pub tickets: Duration,
    /// The engine without work and requests.
    pub idle: Duration,
    /// A page that nobody has seen since then may still be open.
    pub page: Duration,
}

impl Default for Times {
    fn default() -> Self {
        let hour = Duration::from_secs(3600);
        Self { answers: hour, questions: hour, tickets: hour / 12, idle: hour / 6, page: 3 * A_DAY }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Settings {
    /// Agents may export, delete and load the AI model without a person's click.
    #[serde(default)]
    full_control: bool,
    /// The filaments that the person has. None if they have never said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filaments: Option<Vec<Colour>>,
    /// The person wanted colours when they last finished a draft.
    #[serde(default)]
    with_colours: bool,
}

impl Engine {
    /// Opens the folder with the projects. Fails if another engine looks after it.
    ///
    /// It doesn't create the folder: if a person has deleted it since a client started the engine, it stays away.
    pub fn open(home: PathBuf) -> io::Result<Arc<Self>> {
        let workshop = Box::new(RealWorkshop::default());
        Self::open_with(home, workshop, Ai::new()?, Screen::default(), Times::default(), network::address()?)
    }

    pub(crate) fn open_with(
        home: PathBuf,
        workshop: Box<dyn Workshop>,
        ai: Ai,
        screen: Screen,
        times: Times,
        network_address: Ipv4Addr,
    ) -> io::Result<Arc<Self>> {
        let home = std::path::absolute(home)?;
        let shown = home.display();
        let lock = File::create(home.join(LOCK))
            .map_err(|e| io::Error::new(e.kind(), format!("the folder {shown} can't be used: {e}")))?;
        lock.try_lock().map_err(|e| match e {
            TryLockError::Error(e) => e,
            TryLockError::WouldBlock => {
                io::Error::other(format!("another engine already looks after {shown}"))
            }
        })?;
        for entry in fs::read_dir(&home)?.flatten() {
            if entry.file_name().to_string_lossy().starts_with(INCOMPLETE) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        let news = News::new();
        Ok(Arc::new(Self {
            works: Works::new(times.answers, news.clone()),
            news,
            pages: Pages::default(),
            home,
            version: version().unwrap_or_default(),
            workshop,
            ai,
            screen,
            times,
            desks: Mutex::default(),
            models: Shelf::default(),
            figures: Shelf::default(),
            prints: Shelf::default(),
            fines: Shelf::default(),
            carried: Shelf::default(),
            tones: Shelf::default(),
            markings: Shelf::default(),
            marked: Shelf::default(),
            address: OnceLock::new(),
            tickets: Tickets::default(),
            network_address,
            network: Mutex::default(),
            setting: Mutex::default(),
            last_use: Mutex::new(Instant::now()),
            is_fresh: AtomicBool::new(true),
            retiring: AtomicBool::new(false),
            retired: Notify::new(),
            _lock: lock,
        }))
    }

    /// Carries out an operation. If its work takes longer than `patience`, the answer names the work, which goes on.
    pub fn run(self: &Arc<Self>, operation: Operation, by: &Caller, patience: Duration) -> Answer {
        self.used();
        let name = operation.name();
        let work =
            |job: Job| Ok(self.begin(name, by.clone(), job)?.wait(Instant::now() + patience.min(A_DAY)));
        let answer = match operation {
            Operation::ListProjects(_) => self.list_projects(),
            Operation::GetProject(input) => self.get_project(&input.project),
            Operation::Wait(input) => self.wait(&input.work, patience.min(LONGEST_WAIT)),
            Operation::Cancel(input) => self.cancel(&input.work),
            Operation::CreateProject(i) => work(Box::new(move |e, by, work| e.create_project(&i, by, work))),
            Operation::AddFiles(i) => work(Box::new(move |e, by, work| e.add_files(&i, by, work))),
            Operation::CutOut(i) => work(Box::new(move |e, by, work| e.cut_out(&i, by, work))),
            Operation::ChangeSettings(i) => {
                work(Box::new(move |e, by, work| e.change_settings(&i, by, work)))
            }
            Operation::MakeDrafts(i) => work(Box::new(move |e, by, work| e.make_drafts(&i, by, work))),
            Operation::FinishDraft(i) => work(Box::new(move |e, by, work| e.finish_draft(&i, by, work))),
            Operation::Look(i) => work(Box::new(move |e, _, work| e.look(&i, work))),
            Operation::CompareWithPhotos(i) => {
                work(Box::new(move |e, _, work| e.compare_with_photos(&i.project, work)))
            }
            Operation::CheckPrint(i) => work(Box::new(move |e, _, work| e.check_print(&i.project, work))),
            Operation::RepairFigure(i) => work(Box::new(move |e, by, work| e.repair(&i, by, work))),
            Operation::SetBase(i) => work(Box::new(move |e, by, work| e.set_base(&i, by, work))),
            Operation::SetColours(i) => work(Box::new(move |e, by, work| e.set_colours(&i, by, work))),
            Operation::Undo(i) => work(Box::new(move |e, by, work| e.undo(&i, by, work))),
            Operation::Export(i) => work(Box::new(move |e, by, work| e.export(&i, by, work))),
            Operation::DeleteProject(i) => {
                work(Box::new(move |e, by, work| e.delete_project(&i.project, by, work)))
            }
        };
        self.used();
        answer.unwrap_or_else(Answer::failed)
    }

    /// Switches agents to full control or back. With full control they may export, delete and load the
    /// AI model without a person's click. Only call it for a person.
    pub fn set_full_control(&self, on: bool) -> io::Result<()> {
        info!(on, "full control for agents");
        self.set(|settings| settings.full_control = on)?;
        self.news.tell();
        Ok(())
    }

    /// Remembers which filaments the person has, for all projects. None or an empty list means that they haven't said it. Only
    /// call it for a person.
    pub(crate) fn set_filaments(&self, filaments: Option<Vec<Colour>>) -> io::Result<()> {
        let mut own = Vec::new();
        for colour in filaments.into_iter().flatten() {
            if !own.contains(&colour) {
                own.push(colour);
            }
        }
        self.set(|settings| settings.filaments = (!own.is_empty()).then_some(own))?;
        // Every project tells them.
        self.news.tell_change();
        Ok(())
    }

    /// The filaments that the person has, if they have said it.
    pub(crate) fn filaments(&self) -> Option<Vec<Colour>> {
        self.settings().filaments
    }

    /// Remembers whether the person wants colours from the photo with a finished draft. This is only a preset, so nothing
    /// happens if it can't be written.
    pub(crate) fn set_with_colours(&self, on: bool) {
        if self.with_colours() != on {
            let _ = self.set(|settings| settings.with_colours = on);
            self.news.tell();
        }
    }

    pub(crate) fn with_colours(&self) -> bool {
        self.settings().with_colours
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let _nobody_else = lock(&self.setting);
        let mut settings = self.settings();
        change(&mut settings);
        write_whole(&self.home.join(SETTINGS), &serde_json::to_vec(&settings)?)
    }

    /// As at the beginning if nobody has set anything or if the file can't be read.
    fn settings(&self) -> Settings {
        let text = fs::read(self.home.join(SETTINGS)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    /// False if it was never switched on or if the settings can't be read.
    pub(crate) fn full_control(&self) -> bool {
        self.settings().full_control
    }

    /// The address of the app for a new page. It works once, and only for a few minutes.
    pub(crate) fn new_page(&self) -> io::Result<String> {
        self.used();
        let address = self.address.get().ok_or_else(|| io::Error::other("the server doesn't run"))?;
        Ok(format!("{address}/#ticket={}", self.tickets.give()?))
    }

    fn begin(self: &Arc<Self>, name: &'static str, by: Caller, job: Job) -> Result<Arc<Work>, Refused> {
        self.worked();
        let work = self.works.add(name, &by).map_err(|e| format!("The work could not be started: {e}."))?;
        // The work is on the list by now. So an engine that isn't retiring yet knows of it.
        if self.is_retiring() {
            work.finish(Err("The engine is just ending. Try again in a moment.".into()));
            return Ok(work);
        }
        let (engine, its) = (self.clone(), work.clone());
        let task = move || {
            let start = Instant::now();
            let result = catch_unwind(AssertUnwindSafe(|| job(&engine, &by, &its)));
            let mut result = result.unwrap_or_else(|panic| Err(crashed(&*panic).into()));
            if let (Ok(answer), Caller::Agent { name }, Some(id)) = (&mut result, &by, its.project())
                && engine.desk(&id).is_news_for(name)
            {
                answer.text +=
                    "\nMeanwhile, a person has changed this project. get_project lists the last changes.";
            }
            let (project, by, work) = (its.project(), by.name(), &its.id);
            info!(name, project, by, work, failed = result.is_err(), time = ?start.elapsed(), "done");
            engine.used();
            its.finish(result);
        };
        let thread = thread::Builder::new().name(work.id.clone());
        if let Err(e) = thread.spawn(task) {
            work.finish(Err(format!("The work could not be started: {e}.").into()));
        }
        Ok(work)
    }

    fn wait(&self, work: &str, patience: Duration) -> Result<Answer, Refused> {
        Ok(self.find(work)?.wait(Instant::now() + patience))
    }

    fn cancel(&self, work: &str) -> Result<Answer, Refused> {
        let work = self.find(work)?;
        let stopped = work.stop(Refusal::Stopped.because("This work was stopped before it was finished."));
        let text = if stopped {
            // The same as for everybody who waits for it.
            work.wait(Instant::now()).text
        } else {
            "It has already ended, or it is just being saved. wait tells how it goes on.".into()
        };
        Ok(Answer { text, data: json!({"stopped": stopped}), ..Answer::default() })
    }

    fn find(&self, work: &str) -> Result<Arc<Work>, Refused> {
        self.works.find(work).ok_or_else(|| {
            format!(
                "There is no work \"{work}\". Answers are kept for an hour, and only until the engine ends. Changes \
                 are saved: get_project tells how a project is now."
            )
            .into()
        })
    }

    pub(crate) fn home(&self) -> &Path {
        &self.home
    }

    /// Notes that somebody uses the engine.
    pub(crate) fn used(&self) {
        *lock(&self.last_use) = Instant::now();
    }

    /// Notes that somebody uses the engine for something that takes memory.
    pub(crate) fn worked(&self) {
        self.is_fresh.store(false, SeqCst);
        self.used();
    }

    /// Whether a page may still be open, here or on another computer. It can't start an engine, so one has to be there for
    /// it.
    pub(crate) fn has_page(&self) -> bool {
        self.pages.any_within(self.times.page) || self.password().is_some()
    }

    /// How much longer the engine should live. Zero if it should end now.
    pub(crate) fn time_left(&self) -> Duration {
        if self.is_retiring() {
            // What can't be stopped any more is over in a moment.
            return if self.works.stop_all() { Duration::ZERO } else { Duration::from_millis(100) };
        }
        // A fresh engine in its place would be no better than this one.
        let waits_for_page = self.is_fresh.load(SeqCst) && self.has_page();
        if self.works.any_unfinished() || waits_for_page {
            return self.times.idle;
        }
        self.times.idle.saturating_sub(lock(&self.last_use).elapsed())
    }

    /// Makes the engine end soon. It takes no new work and stops what it has: every change is saved, and a figure can be
    /// made again.
    pub(crate) fn retire(&self) {
        if !self.retiring.swap(true, SeqCst) {
            self.retired.notify_one();
        }
    }

    pub(crate) fn is_retiring(&self) -> bool {
        self.retiring.load(SeqCst)
    }
}

/// Explains a fault in the program.
fn crashed(panic: &(dyn std::any::Any + Send)) -> String {
    let reason = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("unknown reason");
    format!("The app made a mistake and had to stop this work ({reason}).")
}
