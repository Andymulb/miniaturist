//! What the program does on the person's screen.

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

/// It reads the colours of a 3MF file in a way of its own.
pub(crate) const ORCA_SLICER: &str = "OrcaSlicer";

/// Slicers by the names of their apps, in the order in which they are tried.
const SLICERS: [&str; 5] = ["BambuStudio", ORCA_SLICER, "PrusaSlicer", "UltiMaker Cura", "Creality Print"];

/// Tests put in functions that do nothing.
pub(crate) struct Screen {
    /// Shows a page in the browser.
    pub show_page: fn(&str),
    /// Opens a file in the first slicer that is installed and returns its name.
    pub open_in_slicer: fn(&Path) -> Option<&'static str>,
    /// The first slicer that is installed. It starts nothing.
    pub first_slicer: fn() -> Option<&'static str>,
    /// Shows a file in its folder. Returns false if that doesn't work.
    pub reveal: fn(&Path) -> bool,
}

impl Default for Screen {
    fn default() -> Self {
        let show_page = |address: &str| {
            let address = address.to_owned();
            thread::spawn(move || self::show_page(&address));
        };
        Self { show_page, open_in_slicer, first_slicer, reveal }
    }
}

/// Shows a page in the browser named in the variable BROWSER, as many programs do, or in the usual one. Returns false if
/// that doesn't work.
pub fn show_page(address: &str) -> bool {
    let usual = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut command = Command::new(env::var_os("BROWSER").unwrap_or_else(|| usual.into()));
    command.arg(address);
    succeeds(command)
}

fn open_in_slicer(file: &Path) -> Option<&'static str> {
    SLICERS.into_iter().find(|slicer| {
        let mut command = Command::new("open");
        command.args(["-a", slicer]).arg(file);
        cfg!(target_os = "macos") && succeeds(command)
    })
}

/// Looks into the two folders for programs.
fn first_slicer() -> Option<&'static str> {
    let folders =
        [PathBuf::from("/"), env::home_dir().unwrap_or_default()].map(|folder| folder.join("Applications"));
    let is_there = |slicer: &&str| folders.iter().any(|folder| folder.join(format!("{slicer}.app")).is_dir());
    SLICERS.into_iter().find(is_there)
}

fn reveal(file: &Path) -> bool {
    if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg("-R").arg(file);
        return succeeds(command);
    }
    let mut command = Command::new("xdg-open");
    command.args(file.parent());
    succeeds(command)
}

fn succeeds(mut command: Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
