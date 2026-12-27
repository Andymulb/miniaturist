//! What is going on right now. An open page asks for it over and over, and each answer comes as soon as something is new.
//! An answer is always the whole present state, so there is nothing to catch up on.

use std::{
    pin::pin,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use schemars::JsonSchema;
use serde::Serialize;
use tokio::{sync::watch, time::timeout};

use crate::{
    Access, Engine,
    ai::AiModel,
    work::{WorkNow, lock},
};

/// A page gets an answer after this time at the latest, new or not.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// How often it looks whether other computers need another address by now.
const BETWEEN_ADDRESSES: Duration = Duration::from_secs(2);

/// So long after its last question, a page still counts as visible. In the meantime it reads the answer.
const BETWEEN_QUESTIONS: Duration = Duration::from_secs(3);

/// What an open page has to know at every moment.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct Now {
    /// Number for the next question. The answer to that comes as soon as there is another one.
    pub seen: u64,
    /// Stands for this program. If it isn't the one that the page began with, the page has to load itself again.
    pub version: String,
    /// If it is another number than before, projects or their results have changed.
    pub changes: u64,
    /// Agents may export, delete and load the AI model without a person's click.
    pub full_control: bool,
    /// What other computers in the network need. None while a person doesn't want them, and always on those computers.
    pub network: Option<Access>,
    /// The page is on another computer in the network.
    pub is_remote: bool,
    /// The AI model that makes 3D models from photos.
    pub ai_model: AiModel,
    /// Everything that is running or waits for a click, the oldest first.
    pub works: Vec<WorkNow>,
}

/// Tells everybody who waits that something is new.
#[derive(Clone)]
pub(crate) struct News(watch::Sender<Counts>);

#[derive(Clone, Copy)]
struct Counts {
    seen: u64,
    changes: u64,
    /// The engine ends, so nobody should wait for more.
    is_over: bool,
}

impl News {
    /// The numbers begin with the present time in milliseconds. So an engine never repeats those of the one before it,
    /// and a page that slept meanwhile notices what it has missed.
    pub fn new() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
        Self(watch::Sender::new(Counts { seen: now, changes: now, is_over: false }))
    }

    /// Call it after something in [`Now`] has changed.
    pub fn tell(&self) {
        self.0.send_modify(|counts| counts.seen += 1);
    }

    /// Call it after a project or what is known about its figure has changed.
    pub fn tell_change(&self) {
        self.0.send_modify(|counts| (counts.seen, counts.changes) = (counts.seen + 1, counts.changes + 1));
    }

    /// Sends everybody away who waits.
    pub fn end(&self) {
        self.0.send_modify(|counts| counts.is_over = true);
    }
}

/// The pages that somebody sees. Each of them always waits for news. A hidden one doesn't.
#[derive(Default)]
pub(crate) struct Pages(Mutex<Visits>);

#[derive(Default)]
struct Visits {
    /// Pages that are waiting right now.
    waiting: usize,
    /// When the last one that waited got its answer or went away. It may have been at an earlier engine.
    last: Option<SystemTime>,
}

/// A page that waits, until this is dropped.
struct Visit<'a>(&'a Pages);

impl Pages {
    fn arrive(&self) -> Visit<'_> {
        lock(&self.0).waiting += 1;
        Visit(self)
    }

    /// Takes over what an earlier engine knew.
    pub fn remember(&self, last: Option<SystemTime>) {
        lock(&self.0).last = last;
    }

    /// When somebody last saw a page.
    pub fn last(&self) -> Option<SystemTime> {
        let Visits { waiting, last } = *lock(&self.0);
        if waiting > 0 { Some(SystemTime::now()) } else { last }
    }

    /// Whether somebody has seen a page within this time.
    pub fn any_within(&self, time: Duration) -> bool {
        self.last().is_some_and(|last| last.elapsed().unwrap_or_default() < time)
    }

    /// Whether somebody would see a question that comes up now.
    pub fn is_any_visible(&self) -> bool {
        self.any_within(BETWEEN_QUESTIONS)
    }
}

impl Drop for Visit<'_> {
    fn drop(&mut self) {
        let mut visits = lock(&self.0.0);
        *visits = Visits { waiting: visits.waiting - 1, last: Some(SystemTime::now()) };
    }
}

impl Engine {
    /// What is going on, as soon as it isn't what somebody has already seen.
    pub(crate) async fn now(&self, seen: u64, is_remote: bool) -> Now {
        // Whoever sits at this computer doesn't see the pages on others.
        let _visit = (!is_remote).then(|| self.pages.arrive());
        let mut news = self.news.0.subscribe();
        let mut is_new = pin!(news.wait_for(|counts| counts.seen != seen || counts.is_over));
        let network = || self.network().filter(|_| !is_remote);
        let (before, end) = (network(), Instant::now() + LONGEST_WAIT);
        // Nobody tells the engine when its computer gets another address.
        while timeout(BETWEEN_ADDRESSES, &mut is_new).await.is_err()
            && network() == before
            && Instant::now() < end
        {}
        // The numbers come first: what changes while the rest is put together is new the next time.
        let Counts { seen, changes, .. } = *self.news.0.borrow();
        Now {
            seen,
            version: self.version.clone(),
            changes,
            full_control: self.full_control(),
            network: network(),
            is_remote,
            ai_model: self.ai_model(),
            works: self.works.now(),
        }
    }
}
