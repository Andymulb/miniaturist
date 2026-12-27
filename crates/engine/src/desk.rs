//! Projects on disk, with nobody in the way of anybody else.

use std::{
    collections::HashMap,
    fs,
    io::ErrorKind::{AlreadyExists, DirectoryNotEmpty, NotADirectory},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::SeqCst},
    },
    thread::sleep,
    time::Duration,
};

use crate::{
    Caller, Engine,
    cache::Slot,
    disk::keep_names,
    history, id,
    project::{self, Project, State, unsaved},
    refused::{Refusal, Refused},
    work::{Doing, Work, lock},
};

/// Folders with this beginning aren't projects yet, or not any more. A crash can leave them behind.
pub(crate) const INCOMPLETE: &str = ".incomplete-";

const CHANGED: &str = "The project has changed since then, so nothing was done. Look at it and ask again.";

/// Where the work on one project is done.
#[derive(Default)]
pub(crate) struct Desk {
    /// Locked while `project.json` is read, changed and written.
    changing: Mutex<()>,
    /// Id of the one work that makes the figure and its pictures. Empty if nobody does.
    busy_with: Mutex<String>,
    /// Id of the one work that makes drafts. A figure can be made at the same time.
    drafting: Mutex<String>,
    /// Number of changes since the engine started that need another figure or another comparison with the photos.
    changes: AtomicU64,
    /// Number of all changes that the person has made, other colours among them.
    by_person: AtomicU64,
    /// For each agent, how many of those it knows of.
    known: Mutex<HashMap<String, u64>>,
}

impl Desk {
    pub fn changes(&self) -> u64 {
        self.changes.load(SeqCst)
    }

    /// Whether the person has changed something since the last answer for this agent.
    pub fn is_news_for(&self, agent: &str) -> bool {
        let count = self.by_person.load(SeqCst);
        lock(&self.known).insert(agent.into(), count).is_some_and(|known| known != count)
    }
}

/// The right to make the figure of a project and its pictures, or its drafts. It ends when this is dropped.
pub(crate) struct Turn<'a> {
    place: &'a Mutex<String>,
    work: &'a Work,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut busy_with = lock(self.place);
        // If the work was stopped, it can be somebody else's turn already.
        if *busy_with == self.work.id {
            busy_with.clear();
        }
    }
}

impl Engine {
    /// The folder of a project.
    pub(crate) fn folder(&self, id: &str) -> PathBuf {
        self.home().join(id)
    }

    /// Where the results for the present state of a project are kept.
    pub(crate) fn slot(&self, id: &str, project: &Project) -> Slot {
        Slot::of(project, &self.folder(id), &self.version)
    }

    /// Where the figure is that shows what agents have changed since the person exported it last. None if they haven't.
    pub(crate) fn slot_before_agents(&self, id: &str, project: &Project) -> Option<Slot> {
        let mut then = project.clone();
        then.position = history::before_agents(project)?;
        Some(self.slot(id, &then))
    }

    pub(crate) fn desk(&self, id: &str) -> Arc<Desk> {
        lock(&self.desks).entry(id.into()).or_default().clone()
    }

    pub(crate) fn load(&self, id: &str) -> Result<Project, Refused> {
        let folder = self.folder(id);
        if !id::is_valid(id) || !folder.join(project::FILE).exists() {
            let text = format!("There is no project \"{id}\". list_projects shows all of them.");
            return Err(Refusal::NoProject.because(text));
        }
        Project::load(&folder)
    }

    /// Waits until no other work makes the figure of this project. Stopped work doesn't count, even if it takes a while
    /// to notice that.
    pub(crate) fn turn<'a>(&self, desk: &'a Desk, work: &'a Work) -> Result<Turn<'a>, Refused> {
        self.turn_at(&desk.busy_with, work)
    }

    /// Waits until no other work makes drafts for this project.
    pub(crate) fn turn_to_draft<'a>(&self, desk: &'a Desk, work: &'a Work) -> Result<Turn<'a>, Refused> {
        self.turn_at(&desk.drafting, work)
    }

    fn turn_at<'a>(&self, place: &'a Mutex<String>, work: &'a Work) -> Result<Turn<'a>, Refused> {
        work.step(Doing::Waiting);
        loop {
            {
                let mut busy_with = lock(place);
                if self.works.find(&busy_with).is_none_or(|other| other.is_over()) {
                    busy_with.clone_from(&work.id);
                    return Ok(Turn { place, work });
                }
            }
            work.go_on()?;
            sleep(Duration::from_millis(10));
        }
    }

    /// Reads a project, edits it and saves it, with nobody else in between. Work that was stopped changes nothing.
    pub(crate) fn update<T>(
        &self,
        id: &str,
        work: &Work,
        edit: impl FnOnce(&mut Project) -> Result<T, Refused>,
    ) -> Result<T, Refused> {
        let desk = self.desk(id);
        let _nobody_else = lock(&desk.changing);
        let before = self.load(id)?;
        let mut project = before.clone();
        work.commit()?;
        let result = edit(&mut project)?;
        project.save(&self.folder(id))?;
        self.news.tell_change();
        let [now, then] = [&project, &before].map(|project| self.slot(id, project));
        if !now.has_same_figure(&then) {
            desk.changes.fetch_add(1, SeqCst);
        }
        if now != then && work.by == Caller::Person {
            desk.by_person.fetch_add(1, SeqCst);
        }
        if self.unchanged(id, &project, &before).is_err() {
            self.works.void_questions(id, CHANGED);
        }
        Ok(result)
    }

    /// Makes a change that can be undone, see [`Project::edit`].
    pub(crate) fn change(
        &self,
        id: &str,
        by: &Caller,
        work: &Work,
        edit: impl FnOnce(&mut Project, &mut State) -> Result<String, Refused>,
    ) -> Result<String, Refused> {
        self.update(id, work, |project| project.edit(by, edit))
    }

    /// Fails if the figure, its colours, the photos or the name aren't as they were when somebody saw the project.
    pub(crate) fn unchanged(&self, id: &str, project: &Project, seen: &Project) -> Result<(), Refused> {
        let is_same = project.name == seen.name && self.slot(id, project) == self.slot(id, seen);
        if is_same { Ok(()) } else { Err(changed()) }
    }

    /// Does something with nobody else in between, unless the project has changed since somebody saw it like this.
    pub(crate) fn while_unchanged(
        &self,
        id: &str,
        seen: &Project,
        action: impl FnOnce() -> Result<(), Refused>,
    ) -> Result<(), Refused> {
        let desk = self.desk(id);
        let _nobody_else = lock(&desk.changing);
        self.unchanged(id, &self.load(id)?, seen)?;
        action()
    }

    /// Moves the folder of a new project into place, under the first id for this name that isn't taken. Returns the id.
    pub(crate) fn move_in(&self, folder: &Path, name: &str) -> Result<String, Refused> {
        let first = id::from_name(name);
        let mut id = first.clone();
        for number in 2.. {
            match fs::rename(folder, self.folder(&id)) {
                Ok(()) => break,
                Err(e) if matches!(e.kind(), DirectoryNotEmpty | AlreadyExists | NotADirectory) => {
                    id = format!("{first}-{number}");
                }
                Err(e) => return Err(unsaved(&e)),
            }
        }
        keep_names(self.home());
        self.news.tell_change();
        Ok(id)
    }

    /// Where a project is before it is complete, and while it's being deleted.
    pub(crate) fn hidden_folder(&self, work: &Work) -> PathBuf {
        self.home().join(format!("{INCOMPLETE}{}", work.id))
    }

    /// Deletes a project for good, unless it has changed since somebody saw it like this.
    pub(crate) fn remove(&self, id: &str, seen: &Project, work: &Work) -> Result<(), Refused> {
        let gone = self.hidden_folder(work);
        self.while_unchanged(id, seen, || {
            work.commit()?;
            // Out of the list first, so that nobody sees half of a project.
            fs::rename(self.folder(id), &gone)
                .map_err(|e| format!("The project could not be deleted: {e}.").into())
        })?;
        self.news.tell_change();
        self.works.stop_all_for(id, "The project was deleted.");
        fs::remove_dir_all(&gone).map_err(|e| {
            format!("Some files could not be deleted: {e}. They are in {}.", gone.display()).into()
        })
    }
}

/// Why something isn't done that was meant for another state of the project.
pub(crate) fn changed() -> Refused {
    Refusal::Changed.because(CHANGED)
}

/// Fails if somebody means another figure than this one, or other colours.
pub(crate) fn is_meant(figure: Option<&str>, colours: Option<&str>, slot: &Slot) -> Result<(), Refused> {
    let is_same = figure.is_none_or(|id| id == slot.id()) && colours.is_none_or(|id| id == slot.colours_id());
    if is_same { Ok(()) } else { Err(changed()) }
}
