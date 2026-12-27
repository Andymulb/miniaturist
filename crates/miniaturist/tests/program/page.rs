//! A browser that only writes down what it should show, and a page of the app that asks the engine.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};
use ureq::Agent;

use crate::until;

/// A program for the variable BROWSER.
pub struct Browser {
    pub program: PathBuf,
    shown: PathBuf,
}

impl Browser {
    pub fn new(folder: &Path) -> Self {
        let browser = Self { program: folder.join("browser.sh"), shown: folder.join("shown") };
        fs::write(&browser.program, format!("#!/bin/sh\necho \"$1\" >> '{}'\n", browser.shown.display()))
            .unwrap();
        fs::set_permissions(&browser.program, fs::Permissions::from_mode(0o755)).unwrap();
        browser
    }

    /// All addresses that it should show so far.
    pub fn shown(&self) -> Vec<String> {
        fs::read_to_string(&self.shown).unwrap_or_default().lines().map(Into::into).collect()
    }

    /// Waits for this many addresses and returns the last one.
    pub fn address(&self, number: usize) -> String {
        until("the browser shows a page", || self.shown().len() >= number);
        self.shown().remove(number - 1)
    }
}

/// A page that knows the key.
pub struct Page {
    server: String,
    key: String,
    agent: Agent,
}

impl Page {
    /// Goes to an address with a ticket, as the browser does. `None` if the ticket is worthless.
    pub fn open(address: &str) -> Option<Self> {
        let (server, place) = address.split_once("/#").unwrap_or_else(|| panic!("{address}"));
        let ticket = place.split('&').find_map(|part| part.strip_prefix("ticket=")).expect(address);
        let agent = Agent::config_builder().proxy(None).http_status_as_error(false).build().new_agent();
        let mut page = Self { server: server.into(), key: String::new(), agent };
        let (status, answer) = page.post("/api/enter", &json!({"ticket": ticket}));
        page.key = answer["key"].as_str()?.into();
        (status == 200).then_some(page)
    }

    /// Sends JSON and returns the status and the answer.
    pub fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        let request =
            self.agent.post(format!("{}{path}", self.server)).header("Authorization", self.bearer());
        let request = request.header("Content-Type", "application/json").header("Origin", &self.server);
        let mut response = request.send(body.to_string()).unwrap();
        let answer = serde_json::from_slice(&response.body_mut().read_to_vec().unwrap());
        (response.status().as_u16(), answer.unwrap_or_default())
    }

    /// What is going on, as soon as it differs from what was seen.
    fn now(&self, seen: u64) -> Value {
        let address = format!("{}/api/now?seen={seen}", self.server);
        let mut response = self.agent.get(address).header("Authorization", self.bearer()).call().unwrap();
        serde_json::from_slice(&response.body_mut().read_to_vec().unwrap()).unwrap()
    }

    /// Waits for news until an agent asks for something, and returns that work.
    pub fn question(&self) -> Value {
        let mut now = self.now(0);
        while !now["works"][0]["asks"].is_object() {
            now = self.now(now["seen"].as_u64().unwrap());
        }
        now["works"][0].take()
    }

    fn bearer(&self) -> String {
        format!("Bearer {}", self.key)
    }
}
