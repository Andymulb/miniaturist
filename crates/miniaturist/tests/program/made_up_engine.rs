//! An engine that is made up. It answers each operation with what it was asked for. Some names of projects and works
//! make it do something else, see `answer`.

use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread::{self, sleep},
    time::{Duration, UNIX_EPOCH},
};

use miniaturist_engine::{Answer, Picture};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::PROGRAM;

/// It listens as long as the tests run.
pub struct MadeUpEngine {
    /// The folder with the projects, without symbolic links.
    pub home: PathBuf,
    calls: Calls,
    _folder: TempDir,
}

/// All calls so far.
type Calls = Arc<Mutex<Vec<Value>>>;

impl MadeUpEngine {
    /// An engine with a folder of its own, and projects with these ids.
    pub fn with(projects: &[&str]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().canonicalize().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let version = fs::metadata(PROGRAM).unwrap().modified().unwrap().duration_since(UNIX_EPOCH).unwrap();
        let running = json!({
            "address": format!("http://{}", listener.local_addr().unwrap()),
            "key": "made-up",
            "process": 0,
            "version": version.as_secs().to_string(),
        });
        fs::write(home.join(".engine.json"), running.to_string()).unwrap();

        let engine = Self { home, calls: Calls::default(), _folder: folder };
        let projects: Value =
            projects.iter().map(|id| json!({"project": id, "name": id.to_uppercase()})).collect();
        let (home, calls) = (engine.home.clone(), engine.calls.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (home, projects, calls) = (home.clone(), projects.clone(), calls.clone());
                // It doesn't matter if the program has gone away in the meantime.
                thread::spawn(move || serve(&stream.unwrap(), &home, &projects, &calls).ok());
            }
        });
        engine
    }

    /// All calls so far, each with the operation, its input, who asks, and how long they wait.
    pub fn calls(&self) -> Vec<Value> {
        self.calls.lock().unwrap().clone()
    }

    /// Names of all operations that it was asked for so far.
    pub fn operations(&self) -> Vec<String> {
        self.calls().iter().map(|call| call["operation"].as_str().unwrap().into()).collect()
    }
}

/// Answers one request.
fn serve(mut stream: &TcpStream, home: &Path, projects: &Value, calls: &Calls) -> io::Result<()> {
    let (path, call) = read_request(stream)?;
    let text = if path == "/api/hello" {
        "Miniaturist".into()
    } else if path.starts_with("/api/now") {
        // The AI model is there unless a test says that it isn't.
        let to_load = |name: &str, bytes: u64| if home.join(name).exists() { bytes } else { 0 };
        json!({"ai_model": {
            "is_possible": true,
            "to_load_bytes": to_load("to-load", 10_084_439_874),
            "colours_to_load_bytes": to_load("colours-to-load", 3_533_131_540),
        }})
        .to_string()
    } else {
        let so_far = {
            let mut calls = calls.lock().unwrap();
            calls.push(call.clone());
            calls.clone()
        };
        // Without an answer, it dies in the middle of the request.
        let Some(answer) = answer(&call, home, projects, &so_far) else { return Ok(()) };
        json!(answer).to_string()
    };
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len())
}

/// Path and body of an HTTP request.
fn read_request(stream: &TcpStream) -> io::Result<(String, Value)> {
    let mut reader = BufReader::new(stream);
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if reader.read_line(&mut head)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    let head = head.to_lowercase();
    let path = head.split(' ').nth(1).unwrap_or_default();
    let length = head.lines().find_map(|line| line.strip_prefix("content-length:"));
    let mut body = vec![0; length.map_or(0, |length| length.trim().parse().unwrap())];
    reader.read_exact(&mut body)?;
    Ok((path.into(), serde_json::from_slice(&body).unwrap_or_default()))
}

/// The answer to an operation, or `None` if the engine dies.
fn answer(call: &Value, home: &Path, projects: &Value, so_far: &[Value]) -> Option<Answer> {
    let (operation, input) = (call["operation"].as_str()?, &call["input"]);
    let count = |name| so_far.iter().filter(|call| call["operation"] == name).count();
    let mut answer = Answer { text: format!("Did {operation}."), data: call.clone(), ..Answer::default() };
    match operation {
        "list_projects" => answer.data["projects"] = projects.clone(),
        "create_project" => answer.data["project"] = input["name"].as_str()?.to_lowercase().into(),
        _ => {}
    }
    match input["project"].as_str().or(input["work"].as_str()).unwrap_or_default() {
        "slow" => sleep(Duration::from_secs(1)),
        "hangs" => sleep(Duration::from_secs(60)),
        "fails" => answer.failed = true,
        "breaks" => return None,
        "breaks-once" if count(operation) == 1 => return None,
        // Its 3D model wasn't made from a photo.
        "from-elsewhere" => answer.data["colours"] = json!({"all_from": null, "to_make": false}),
        "with-pictures" => answer.pictures = pictures(&home.join("pictures")),
        // Work that is done at the third look.
        "long" if count("wait") < 3 => {
            answer.data["step"] = format!("step {}", count("wait") + 1).into();
            answer.work = Some("long".into());
        }
        // Work that takes ten seconds if nobody cancels it.
        "endless" if operation != "cancel" && count("wait") < 200 => {
            sleep(Duration::from_millis(50));
            answer.failed = count("cancel") > 0;
            answer.work = (!answer.failed).then(|| "endless".into());
        }
        _ => {}
    }
    Some(answer)
}

/// All files in a folder.
fn pictures(folder: &Path) -> Vec<Picture> {
    let mut files: Vec<_> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    let name = |file: &Path| file.file_stem().unwrap().display().to_string();
    files.into_iter().map(|file| Picture { name: name(&file), file }).collect()
}
