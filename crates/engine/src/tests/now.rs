//! What a page hears about the work that is going on, as soon as it happens.

use std::{
    thread::{scope, sleep},
    time::SystemTime,
};

use super::{served::serve, *};
use crate::now::Pages;

fn number(now: &Value, name: &str) -> u64 {
    now[name].as_u64().unwrap()
}

#[test]
fn a_page_hears_at_once_what_is_going_on() {
    let served = serve(Lab::new());
    let now = served.now(0);
    assert_eq!(now["version"], served.running.version);
    assert_eq!((&now["full_control"], &now["works"]), (&json!(false), &json!([])));

    served.lab.workshop.is_slow.store(true, SeqCst);
    let input = json!({"name": "Luna", "files": [served.lab.model()]});
    let codex = Caller::agent("Codex");
    let work = served.run_for(&codex, "create_project", input, Duration::ZERO)["work"].take();
    // Each answer is the whole state, so it doesn't matter how many of them a page misses.
    let mut now = now;
    while now["works"][0]["doing"] != "closing" {
        let next = served.now(number(&now, "seen"));
        assert_ne!(next["seen"], now["seen"]);
        now = next;
    }
    assert_eq!(
        now["works"],
        json!([{
            "work": work,
            "operation": "create_project",
            "project": "luna",
            "by": {"kind": "agent", "name": "Codex"},
            "doing": "closing",
            "progress": null,
            "asks": null,
            "is_beside": false,
        }])
    );
    served.lab.workshop.is_slow.store(false, SeqCst);
    while now["works"] != json!([]) {
        now = served.now(number(&now, "seen"));
    }
}

/// Lets a page wait for something new while something happens.
fn news_of(served: &served::Served, event: impl FnOnce()) -> [Value; 2] {
    let before = served.now(0);
    let after = scope(|scope| {
        let page = scope.spawn(|| served.now(number(&before, "seen")));
        sleep(Duration::from_millis(100));
        assert!(!page.is_finished(), "nothing is new");
        let start = Instant::now();
        event();
        let after = page.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
        after
    });
    [before, after]
}

#[test]
fn a_page_waits_until_something_is_new() {
    let served = serve(Lab::new());
    let [before, after] = news_of(&served, || {
        served.post("/api/settings", &json!({"full_control": true}));
    });
    assert_ne!(after["seen"], before["seen"]);
    assert_eq!((&after["full_control"], &after["changes"]), (&json!(true), &before["changes"]));
    let id = served.lab.project();
    let changes = |[before, after]: [Value; 2]| number(&after, "changes") - number(&before, "changes");
    // With the change alone, the page couldn't know when the new figure is there.
    let start = served.now(0);
    served.lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
    assert_eq!(changes([start, served.now(0)]), 3, "one change, one figure and one comparison");
    let start = served.now(0);
    served.lab.succeed("check_print", json!({"project": id}));
    assert_eq!(changes([start, served.now(0)]), 0, "it was all known");
    let start = served.now(0);
    served.lab.succeed("delete_project", json!({"project": id}));
    assert_eq!(changes([start, served.now(0)]), 1);

    let [before, after] = news_of(&served, || {
        served.post("/api/stop", &json!({}));
    });
    assert_eq!(after, before, "the engine ends, and nobody has to wait for that");
}

#[test]
fn a_page_counts_as_visible_between_two_questions() {
    let pages = Pages::default();
    let is_visible = |seconds| {
        pages.remember(Some(SystemTime::now() - Duration::from_secs(seconds)));
        pages.is_any_visible()
    };
    assert_eq!([1, 5].map(is_visible), [true, false]);
}

/// An open page asks again and again. That is no work.
#[test]
fn an_open_page_does_not_keep_the_engine_awake() {
    let served = serve(Lab::new());
    served.lab.project();
    let before = served.lab.engine.time_left();
    sleep(Duration::from_millis(100));
    served.now(0);
    assert!(before - served.lab.engine.time_left() >= Duration::from_millis(100));
}

/// The answers and the documentation name these times.
#[test]
fn everything_lasts_as_long_as_it_says() {
    let Times { answers, questions, tickets, idle, page } = Times::default();
    let minutes = [answers, questions, tickets, idle, page].map(|time| time.as_secs() / 60);
    assert_eq!(minutes, [60, 60, 5, 10, 3 * 24 * 60]);
}

/// Else a page that slept for a while could take the state of a fresh engine for the one it knows.
#[test]
fn a_fresh_engine_repeats_no_number() {
    let served = serve(Lab::new());
    served.lab.project();
    let old = served.now(0);
    served.post("/api/stop", &json!({}));
    until(|| served.server.is_finished());
    let fresh = serve(served.lab.restart()).now(0);
    for name in ["seen", "changes"] {
        assert!(number(&fresh, name) > number(&old, name), "{name}");
    }
}
