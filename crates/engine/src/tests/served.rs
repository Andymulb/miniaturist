//! An engine behind its server, and requests to it.

use std::{
    io::{Read, Write},
    net::TcpStream,
    thread::{self, JoinHandle},
};

use super::*;
use crate::running::Running;

pub(super) struct Served {
    pub lab: Lab,
    pub running: Running,
    pub server: JoinHandle<bool>,
}

/// What the server sends back.
pub(super) struct Reply {
    pub status: u16,
    /// The first line and the headers.
    pub head: String,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("{} {}", self.status, self.text()))
    }
}

/// Runs a server until its engine has nothing to do any more. Returns whether another one should take its place.
pub(super) fn run_server(engine: Arc<Engine>) -> bool {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(crate::serve(engine)).unwrap()
}

/// Runs a server in the background.
pub(super) fn serve(lab: Lab) -> Served {
    let engine = lab.engine.clone();
    let server = thread::spawn(|| run_server(engine));
    until(|| Running::read(lab.engine.home()).is_some());
    let running = Running::read(lab.engine.home()).unwrap();
    Served { lab, running, server }
}

/// Sends a request with these headers only.
pub(super) fn send(server: &str, request: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    let mut head = format!("{request} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    for (name, value) in headers {
        head += &format!("{name}: {value}\r\n");
    }
    let mut stream = TcpStream::connect(server).unwrap();
    stream.write_all(&[head.as_bytes(), b"\r\n", body].concat()).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let end = answer.windows(4).position(|four| four == b"\r\n\r\n").expect("no answer") + 4;
    let body = answer.split_off(end);
    let head = String::from_utf8(answer).unwrap();
    Reply { status: head[9..12].parse().unwrap(), head, body }
}

impl Served {
    /// The server's own name, as a browser gives it in the header "Host".
    pub fn host(&self) -> &str {
        self.running.address.strip_prefix("http://").unwrap()
    }

    /// Sends a request with these headers only.
    pub fn send(&self, request: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
        send(self.host(), request, headers, body)
    }

    /// Sends a request like somebody who knows the key.
    pub fn ask(&self, request: &str, body: &[u8]) -> Reply {
        let key = format!("Bearer {}", self.running.key);
        let headers = [("Host", self.host()), ("Authorization", &key), ("Content-Type", "application/json")];
        self.send(request, &headers, body)
    }

    /// Sends a request that has to work.
    pub fn post(&self, path: &str, body: &Value) -> Value {
        let reply = self.ask(&format!("POST {path}"), body.to_string().as_bytes());
        assert_eq!(reply.status, 200, "{path}: {}", reply.text());
        reply.json()
    }

    /// What is going on, as soon as it differs from what was seen.
    pub fn now(&self, seen: u64) -> Value {
        self.ask(&format!("GET /api/now?seen={seen}"), b"").json()
    }

    pub fn run_for(&self, by: &Caller, name: &str, input: Value, patience: Duration) -> Value {
        let call = json!({"operation": name, "input": input, "by": by, "patience": patience.as_secs()});
        self.post("/api/run", &call)
    }

    pub fn run(&self, name: &str, input: Value) -> Value {
        self.run_for(&Caller::agent("Claude Code"), name, input, PATIENCE)
    }
}
