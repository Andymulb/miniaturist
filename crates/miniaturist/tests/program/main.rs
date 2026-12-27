//! Tests of the program as people and agents use it.

mod agent;
mod command_line;
mod helper;
#[cfg(target_os = "macos")]
mod installation;
mod made_up_engine;
mod mcp;
mod page;
mod whole_program;

use std::{
    path::Path,
    process::{Command, Output},
    thread::sleep,
    time::{Duration, Instant},
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_miniaturist");

/// A command of the program for the projects in a folder. The values have spaces between them. No page appears on the
/// screen, and macOS asks nothing there, because no engine listens to the network.
fn command(home: &Path, line: &str) -> Command {
    let mut command = Command::new(PROGRAM);
    command.args(line.split_whitespace()).env("MINIATURIST_HOME", home).env("BROWSER", "true");
    // Nothing loads the AI model, and nobody asks for it.
    command.env("MINIATURIST_NETWORK_ADDRESS", "127.0.0.1").env("MINIATURIST_MODEL", home.join("no-model"));
    command
}

/// Runs a command to its end.
fn run(home: &Path, line: &str) -> Output {
    command(home, line).output().unwrap()
}

/// Waits until something is true. A busy computer may need a while for it.
fn until(what: &str, is_true: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_true() {
        assert!(start.elapsed() < Duration::from_secs(60), "not true after a minute: {what}");
        sleep(Duration::from_millis(20));
    }
}

fn text(output: &[u8]) -> &str {
    str::from_utf8(output).unwrap()
}
