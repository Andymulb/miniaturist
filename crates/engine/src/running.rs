//! How clients find the running engine.

use std::{
    env, fs,
    io::{self, ErrorKind::NotFound},
    path::Path,
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};

use crate::disk::write_whole;

const FILE: &str = ".engine.json";

/// A file that the engine locks as long as it lives.
pub(crate) const LOCK: &str = ".engine.lock";

/// What the engine answers to a greeting.
pub(crate) const HELLO: &str = "Miniaturist";

/// Address and key of the running engine. The file with it is only readable for the user.
#[derive(PartialEq, Serialize, Deserialize)]
pub(crate) struct Running {
    /// For example `http://127.0.0.1:8747`.
    pub address: String,
    /// Secret that every request has to know.
    pub key: String,
    pub process: u32,
    /// See [`version`].
    pub version: String,
}

impl Running {
    /// What the file in the folder with the projects says. An engine that was killed leaves it behind.
    pub fn read(home: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(home.join(FILE)).ok()?).ok()
    }

    pub fn write(&self, home: &Path) -> io::Result<()> {
        write_whole(&home.join(FILE), &serde_json::to_vec(self)?)
    }

    /// True if clients find this engine. Not if a person deleted the folder and another engine looks after a new one.
    pub fn is_known(&self, home: &Path) -> bool {
        match fs::read(home.join(FILE)) {
            Ok(text) => serde_json::from_slice(&text).ok().as_ref() == Some(self),
            // Too many open files, for example, say nothing about another engine.
            Err(e) => e.kind() != NotFound,
        }
    }

    /// Removes the file, unless it is about another engine.
    pub fn remove(&self, home: &Path) {
        if self.is_known(home) {
            let _ = fs::remove_file(home.join(FILE));
        }
    }
}

/// Tells one build of the program from another: the time when its file was written, in seconds since 1970. `None` if the
/// file is gone.
///
/// This is about the file and not about the running program. So after an update, clients that still run in the old
/// version go on with the new engine, instead of starting theirs again.
pub(crate) fn version() -> Option<String> {
    let written = env::current_exe().ok()?.metadata().ok()?.modified().ok()?;
    Some(written.duration_since(UNIX_EPOCH).ok()?.as_secs().to_string())
}
