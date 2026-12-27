//! The process that makes 3D models from photos, as far as it goes without the AI model.

use std::{
    fs::File,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
};

use serde_json::{Value, json};

use crate::PROGRAM;

/// Starts one that is asked for a draft. No file of the AI model is there.
fn helper(folder: &Path) -> (Child, impl Iterator<Item = Value>) {
    let mut helper = Command::new(PROGRAM);
    helper.arg("helper").stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut helper = helper.spawn().unwrap();
    let draft = json!({"picture": folder.join("none.png"), "seed": 1, "into": folder.join("draft")});
    let request =
        json!({"model": folder.join("model"), "lock": folder.join("lock"), "task": {"draft": draft}});
    writeln!(helper.stdin.as_mut().unwrap(), "{request}").unwrap();
    let lines = BufReader::new(helper.stdout.take().unwrap()).lines();
    (helper, lines.map(|line| serde_json::from_str(&line.unwrap()).unwrap()))
}

#[test]
fn only_one_works_at_a_time() {
    let folder = tempfile::tempdir().unwrap();
    let first = File::create(folder.path().join("lock")).unwrap();
    first.lock().unwrap();
    let (mut helper, mut says) = helper(folder.path());
    assert_eq!(says.next().unwrap(), "waits");
    drop(first);
    assert_eq!(says.next().unwrap(), "begins");
    let end = says.next().unwrap();
    assert!(end["failed"]["text"].as_str().unwrap().starts_with("the cut-out can't be read"), "{end}");
    // Waiting would close it, and the helper ends early without its engine.
    let _engine = helper.stdin.take();
    assert!(helper.wait().unwrap().success());
}

#[test]
fn it_ends_with_its_engine() {
    let folder = tempfile::tempdir().unwrap();
    let other = File::create(folder.path().join("lock")).unwrap();
    other.lock().unwrap();
    let (mut helper, mut says) = helper(folder.path());
    assert_eq!(says.next().unwrap(), "waits");
    // The system does this if the engine dies.
    drop(helper.stdin.take());
    assert!(!helper.wait().unwrap().success());
    assert!(says.next().is_none());
}
