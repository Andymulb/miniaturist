use std::{
    env,
    fs::{self, DirBuilder, File, OpenOptions},
    io,
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use ureq::{Agent, http::StatusCode};

use crate::{
    Access, Answer, Caller,
    ai::PACE,
    door,
    engine::{A_DAY, SETTINGS},
    running::{HELLO, LOCK, Running, version},
    words,
};

/// How long a client waits for an engine to start or to end.
const LONGEST_START: Duration = Duration::from_secs(15);

/// How long the engine may take for an answer that needs no work.
const AT_ONCE: Duration = Duration::from_secs(10);

const LOG: &str = ".engine.log";

/// The log starts anew when it is larger than this, in bytes.
const LARGEST_LOG: u64 = 1_000_000;

/// In bytes. Pictures aren't part of an answer, only their paths.
const LARGEST_ANSWER: u64 = 100_000_000;

/// Hands requests to the engine in the background, and starts one if none runs.
pub struct Client {
    home: PathBuf,
    /// The program that becomes the engine with the command `engine`.
    program: PathBuf,
}

/// Why the engine could not be reached.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// It doesn't run and could not be started.
    #[error("the engine could not be started: {0}")]
    NotStarted(String),
    /// The connection broke.
    #[error("the connection to the engine broke: {0}")]
    Broken(String),
    /// The engine can't do that. It says why in a sentence.
    #[error("{0}")]
    Refused(String),
}

/// How a request ended without a result.
enum Failure {
    /// The engine never saw it, because it has ended or another one runs now.
    NotReached,
    Broken(String),
    Refused(String),
}

impl Client {
    /// For the engine that looks after `home`.
    pub fn new(home: &Path) -> io::Result<Self> {
        Ok(Self { home: std::path::absolute(home)?, program: env::current_exe()? })
    }

    /// Carries out an operation by its name.
    pub fn run(
        &self,
        operation: &str,
        input: Value,
        by: &Caller,
        patience: Duration,
    ) -> Result<Answer, ClientError> {
        let body =
            json!({"operation": operation, "input": input, "by": by, "patience": patience.as_secs_f64()});
        // The engine answers in time by itself. The limit only helps if it hangs.
        self.request("/api/run", Some(&body), patience.min(A_DAY) + Duration::from_secs(300))
    }

    /// Switches agents to full control or back: with it, they may export, delete and load the AI model without a person's
    /// click. Only call it for a person.
    pub fn set_full_control(&self, on: bool) -> Result<(), ClientError> {
        self.request("/api/settings", Some(&json!({"full_control": on})), AT_ONCE).map(|_: Value| ())
    }

    /// Lets other computers in the network in with a new password, or signs all of them out. Returns what they need. Only
    /// call it for a person.
    pub fn set_network(&self, on: bool) -> Result<Option<Access>, ClientError> {
        self.request("/api/network", Some(&json!({"on": on})), AT_ONCE)
    }

    /// The address of the app for the person's browser. It works once, and only for a few minutes.
    pub fn new_page(&self) -> Result<String, ClientError> {
        #[derive(Deserialize)]
        struct Page {
            address: String,
        }
        self.request("/api/ticket", Some(&json!({})), AT_ONCE).map(|page: Page| page.address)
    }

    /// What a person has to agree to before the AI model makes a 3D model or its colours, in sentences. `None` if everything
    /// that it needs is there.
    pub fn ai_model_to_load(&self, with_colours: bool) -> Result<Option<String>, ClientError> {
        #[derive(Deserialize)]
        struct Now {
            ai_model: AiModel,
        }
        #[derive(Deserialize)]
        struct AiModel {
            is_possible: bool,
            to_load_bytes: u64,
            colours_to_load_bytes: u64,
        }
        let AiModel { is_possible, to_load_bytes, colours_to_load_bytes } =
            self.request("/api/now?seen=0", None, AT_ONCE).map(|now: Now| now.ai_model)?;
        let all = to_load_bytes + if with_colours { colours_to_load_bytes } else { 0 };
        // If this computer can't use it, the engine says so.
        Ok((is_possible && all > 0).then(|| words::ai_model(all, to_load_bytes > 0)))
    }

    /// Ends the engine and waits for that. Every change is saved, but its work stops. Returns false if none runs.
    pub fn stop(&self) -> Result<bool, ClientError> {
        let Some(engine) = self.running() else { return Ok(false) };
        if let Err(Failure::Broken(reason)) = send(&engine, "/api/stop", Some(&json!({})), AT_ONCE) {
            return Err(ClientError::Broken(reason));
        }
        let begin = Instant::now();
        while engine.is_known(&self.home) {
            if begin.elapsed() > LONGEST_START {
                return Err(ClientError::Broken("it didn't end in time".into()));
            }
            sleep(Duration::from_millis(50));
        }
        Ok(true)
    }

    /// Ends the engine and deletes what it has kept beside the projects, such as its log and the settings.
    pub fn clear(&self) -> Result<(), ClientError> {
        self.stop()?;
        for file in [LOCK, LOG, door::FILE, SETTINGS, PACE] {
            let _ = fs::remove_file(self.home.join(file));
        }
        Ok(())
    }

    fn request<T: DeserializeOwned>(
        &self,
        path: &str,
        body: Option<&Value>,
        limit: Duration,
    ) -> Result<T, ClientError> {
        let ask = || self.find_or_start().map(|engine| send(&engine, path, body, limit));
        let result = match ask()? {
            // It ended between the two steps. This starts another one.
            Err(Failure::NotReached) => ask()?,
            result => result,
        };
        let text = result.map_err(|failure| match failure {
            Failure::NotReached => ClientError::Broken("it ended right after the start".into()),
            Failure::Broken(reason) => ClientError::Broken(reason),
            Failure::Refused(reason) => ClientError::Refused(reason),
        })?;
        serde_json::from_str(&text)
            .map_err(|e| ClientError::Broken(format!("the answer makes no sense: {e}")))
    }

    /// Looks for an engine of this version until there is one, and starts it if necessary.
    fn find_or_start(&self) -> Result<Running, ClientError> {
        let begin = Instant::now();
        let mut launched: Option<Instant> = None;
        loop {
            let problem = match self.running() {
                Some(engine) if version().is_none_or(|own| own == engine.version) => return Ok(engine),
                Some(other) => {
                    let _ = send(&other, "/api/stop", Some(&json!({})), AT_ONCE);
                    "one of another version doesn't end. Try again later".into()
                }
                None => {
                    // If another client starts one at the same time, the later engine ends by itself.
                    if launched.is_none_or(|time| time.elapsed() > Duration::from_secs(2)) {
                        self.launch().map_err(ClientError::NotStarted)?;
                        launched = Some(Instant::now());
                    }
                    format!("it doesn't answer. {} may say why", self.log_file().display())
                }
            };
            if begin.elapsed() > LONGEST_START {
                return Err(ClientError::NotStarted(problem));
            }
            sleep(Duration::from_millis(50));
        }
    }

    /// The engine that looks after the folder.
    fn running(&self) -> Option<Running> {
        let engine = Running::read(&self.home)?;
        // An engine holds the lock as long as it lives. If it was killed, another program may listen at its address by
        // now, perhaps even one of another user. That gets neither the key nor a request.
        let lock = File::open(self.home.join(LOCK));
        if lock.as_ref().is_ok_and(|lock| lock.try_lock_shared().is_ok()) {
            engine.remove(&self.home);
            return None;
        }
        answers(&engine).then_some(engine)
    }

    /// Starts an engine that outlives this program and everything that started it. The error says why it can't.
    fn launch(&self) -> Result<(), String> {
        let (home, program) = (self.home.display(), self.program.display());
        if !self.program.exists() {
            return Err(format!("{program} is gone. Start this program again if it was updated"));
        }
        let unusable = |e: io::Error| format!("the folder {home} can't be used: {e}");
        let log = self.open_log().map_err(unusable)?;
        // The shell starts the engine and ends at once. Then the engine is nobody's child, so that an agent that ends
        // all its programs doesn't end the engine. A process group of its own keeps signals of the terminal away.
        let shell = Command::new("/bin/sh")
            .args(["-c", "\"$0\" engine &"])
            .arg(&self.program)
            .env("MINIATURIST_HOME", &self.home)
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(unusable)?)
            .stderr(log)
            .process_group(0)
            .status();
        shell.map(drop).map_err(|e| format!("no other program could be started: {e}"))
    }

    /// Opens the file for the messages of the engine, in the folder for the projects.
    fn open_log(&self) -> io::Result<File> {
        // Other users of the computer can't look into it: it holds photos of people and their homes.
        DirBuilder::new().recursive(true).mode(0o700).create(&self.home)?;
        let log = self.log_file();
        if fs::metadata(&log).is_ok_and(|info| info.len() > LARGEST_LOG) {
            fs::write(&log, "")?;
        }
        OpenOptions::new().create(true).append(true).open(log)
    }

    fn log_file(&self) -> PathBuf {
        self.home.join(LOG)
    }
}

/// True if this engine takes requests.
fn answers(engine: &Running) -> bool {
    send(engine, "/api/hello", None, AT_ONCE).is_ok_and(|text| text == HELLO)
}

/// Sends a request and returns the text of the answer.
fn send(engine: &Running, path: &str, body: Option<&Value>, limit: Duration) -> Result<String, Failure> {
    // No proxy, or the key would leave this computer.
    let config = Agent::config_builder().proxy(None).http_status_as_error(false).timeout_global(Some(limit));
    let agent = config.build().new_agent();
    let address = format!("{}{path}", engine.address);
    let key = format!("Bearer {}", engine.key);
    let result = match body {
        Some(body) => {
            let request =
                agent.post(address).header("Authorization", key).header("Content-Type", "application/json");
            request.send(body.to_string())
        }
        None => agent.get(address).header("Authorization", key).call(),
    };
    let mut response = result.map_err(|e| match e {
        ureq::Error::Io(e) if e.kind() == io::ErrorKind::ConnectionRefused => Failure::NotReached,
        other => broken(&other),
    })?;
    let text =
        response.body_mut().with_config().limit(LARGEST_ANSWER).read_to_string().map_err(|e| broken(&e))?;
    match response.status() {
        StatusCode::OK => Ok(text),
        // Another engine has taken over the port.
        StatusCode::UNAUTHORIZED => Err(Failure::NotReached),
        _ => Err(Failure::Refused(text)),
    }
}

fn broken(error: &ureq::Error) -> Failure {
    Failure::Broken(match error {
        ureq::Error::Timeout(_) => "it didn't answer in time".into(),
        other => format!("it ended in the middle of a request ({other})"),
    })
}

#[cfg(test)]
mod tests {
    use std::{net::TcpListener, os::unix::fs::PermissionsExt};

    use super::*;

    #[test]
    fn says_nothing_to_a_program_at_the_address_of_a_killed_engine() {
        let home = tempfile::tempdir().unwrap();
        let stranger = TcpListener::bind("127.0.0.1:0").unwrap();
        stranger.set_nonblocking(true).unwrap();
        let address = format!("http://{}", stranger.local_addr().unwrap());
        let killed = Running { address, key: "secret".into(), process: 0, version: String::new() };
        killed.write(home.path()).unwrap();
        File::create(home.path().join(LOCK)).unwrap();
        assert!(!Client::new(home.path()).unwrap().stop().unwrap());
        assert!(stranger.accept().is_err(), "somebody has connected");
    }

    #[test]
    fn only_the_user_can_look_into_a_new_folder() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("Miniaturist");
        Client::new(&home).unwrap().open_log().unwrap();
        assert_eq!(home.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    }
}
