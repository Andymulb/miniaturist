//! An agent that talks to the MCP server over stdin and stdout.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, channel},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

/// The present revision of the protocol, and the one before, which begins with a handshake.
pub const REVISIONS: [&str; 2] = ["2026-07-28", "2025-11-25"];

pub struct Agent {
    pub server: Child,
    /// What the server says about itself.
    pub hello: Value,
    /// Messages that nobody has waited for yet.
    pub unread: Vec<Value>,
    revision: &'static str,
    lines: Receiver<String>,
    last_id: u64,
}

impl Agent {
    /// Starts a server with this command and asks the first question.
    pub fn start(mut command: Command, revision: &'static str) -> Self {
        let mut server = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdout = BufReader::new(server.stdout.take().unwrap());
        let (sender, lines) = channel();
        thread::spawn(move || stdout.lines().map_while(Result::ok).try_for_each(|line| sender.send(line)));

        let mut agent = Self { server, hello: json!({}), unread: vec![], revision, lines, last_id: 0 };
        agent.hello = if revision == REVISIONS[0] {
            agent.ask("server/discover", json!({}))["result"].take()
        } else {
            let params = json!({"protocolVersion": revision, "capabilities": {}, "clientInfo": client()});
            let hello = agent.ask("initialize", params)["result"].take();
            agent.write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string());
            hello
        };
        agent
    }

    /// Sends a line.
    pub fn write(&mut self, line: &str) {
        writeln!(self.server.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    /// Sends a request and returns its id.
    pub fn send(&mut self, method: &str, mut params: Value) -> u64 {
        if self.revision == REVISIONS[0] {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": self.revision,
                "io.modelcontextprotocol/clientInfo": client(),
                "io.modelcontextprotocol/clientCapabilities": {},
            });
        }
        self.last_id += 1;
        self.write(
            &json!({"jsonrpc": "2.0", "id": self.last_id, "method": method, "params": params}).to_string(),
        );
        self.last_id
    }

    /// Waits for the answer to a request.
    pub fn answer(&mut self, id: u64) -> Value {
        loop {
            if let Some(position) = self.unread.iter().position(|message| message["id"] == id) {
                return self.unread.remove(position);
            }
            let line = self.lines.recv_timeout(Duration::from_secs(20)).expect("no answer");
            let message: Value = serde_json::from_str(&line).expect("stdout is for the protocol only");
            assert_eq!(message["jsonrpc"], "2.0", "{message}");
            self.unread.push(message);
        }
    }

    /// Sends a request and waits for its answer.
    pub fn ask(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        self.answer(id)
    }

    /// Asks for a tool and returns the id of the request.
    pub fn send_call(&mut self, tool: &str, values: Value) -> u64 {
        self.send("tools/call", json!({"name": tool, "arguments": values}))
    }

    /// Calls a tool and returns its result.
    pub fn call(&mut self, tool: &str, values: Value) -> Value {
        let id = self.send_call(tool, values);
        self.answer(id)["result"].take()
    }
}

/// What a tool says.
pub fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

/// The id of the work that waits for a person's click, and where the app shows it.
pub fn question(result: &Value) -> (String, String) {
    let words = text(result).split([' ', '"', ',']).filter(|word| !word.is_empty()).collect::<Vec<_>>();
    let address = words.iter().find(|word| word.starts_with("http://")).unwrap_or_else(|| panic!("{result}"));
    let work = words.windows(3).find(|words| words[..2] == ["the", "work"]).unwrap()[2];
    (work.into(), (*address).into())
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn client() -> Value {
    json!({"name": "test-agent", "title": "Test Agent", "version": "1.0"})
}
