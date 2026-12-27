//! The way in for pages. Port and key stay the same, so that an open page goes on with the next engine. A new page gets
//! the key for a ticket.

use std::{
    fs, io,
    net::Ipv4Addr,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

use crate::{disk::write_whole, engine::usual_home, network::Kept, secret, work::lock};

pub(crate) const FILE: &str = ".engine-door.json";

/// The port of the engine for the usual folder. No known program uses it.
const USUAL_PORT: u16 = 8747;

/// Any free port, in the language of the system.
const ANY: u16 = 0;

/// What the next engine has to know. The file with it is only readable for the user.
#[derive(Serialize, Deserialize)]
pub(crate) struct Door {
    port: u16,
    key: String,
    /// When somebody last saw a page. A hidden one may still be open, but it doesn't tell.
    last_page: Option<SystemTime>,
    /// For other computers in the network. `None` while a person doesn't want them.
    network: Option<Kept>,
}

impl Door {
    fn kept(home: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(home.join(FILE)).ok()?).ok()
    }

    fn keep(&self, home: &Path) -> io::Result<()> {
        write_whole(&home.join(FILE), &serde_json::to_vec(self)?)
    }

    pub fn last_page(home: &Path) -> Option<SystemTime> {
        Self::kept(home)?.last_page
    }

    /// Call it when the engine ends.
    pub fn keep_last_page(home: &Path, last_page: Option<SystemTime>) -> io::Result<()> {
        Self::kept(home).map_or(Ok(()), |door| Self { last_page, ..door }.keep(home))
    }

    pub fn network(home: &Path) -> Option<Kept> {
        Self::kept(home)?.network
    }

    /// Call it when the network is switched on or off.
    pub fn keep_network(home: &Path, network: Option<Kept>) -> io::Result<()> {
        Self::kept(home).map_or(Ok(()), |door| Self { network, ..door }.keep(home))
    }

    /// Listens at the port that pages know. Returns the key for it, too.
    ///
    /// If another program is there, it may have heard the key from a page. So that key never counts again: this engine
    /// gets another port with another key, and the next engine tries the old port with a third one.
    pub async fn open(home: &Path) -> io::Result<(TcpListener, String)> {
        let kept = Self::kept(home);
        let mut must_keep = kept.is_none();
        let mut door = match kept {
            Some(door) => door,
            None => Self {
                port: first_port(home, USUAL_PORT),
                key: secret::random(32)?,
                last_page: None,
                network: None,
            },
        };
        let (listener, key) = match listen(door.port).await {
            Ok(listener) => (listener, door.key.clone()),
            Err(_) => {
                must_keep = true;
                door.key = secret::random(32)?;
                (listen(ANY).await?, secret::random(32)?)
            }
        };
        if must_keep {
            if door.port == ANY {
                door.port = listener.local_addr()?.port();
            }
            door.keep(home)?;
        }
        Ok((listener, key))
    }
}

/// Tickets that nobody has used yet, and when they were given out.
///
/// A browser remembers the address of each page, and may send it to other devices of its user. So the address holds a
/// ticket that is worthless afterwards, and not the key.
#[derive(Default)]
pub(crate) struct Tickets(Mutex<Vec<(String, Instant)>>);

impl Tickets {
    pub fn give(&self) -> io::Result<String> {
        let ticket = secret::random(16)?;
        lock(&self.0).push((ticket.clone(), Instant::now()));
        Ok(ticket)
    }

    /// True for a ticket that isn't older than this. It can't be used a second time.
    pub fn take(&self, ticket: &str, longest: Duration) -> bool {
        let mut tickets = lock(&self.0);
        tickets.retain(|(_, given)| given.elapsed() < longest);
        let place = tickets.iter().position(|(other, _)| secret::same(other, ticket));
        place.map(|place| tickets.remove(place)).is_some()
    }
}

async fn listen(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await
}

/// Only the usual folder gets the usual port, so that no trial with another one takes it away.
pub(crate) fn first_port(home: &Path, usual_port: u16) -> u16 {
    if usual_home().is_some_and(|usual| usual == home) { usual_port } else { ANY }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_usual_folder_has_the_usual_port() {
        let usual = usual_home().unwrap();
        assert_eq!(first_port(&usual, USUAL_PORT), 8747);
        for other in [usual.with_file_name("Miniaturist-2"), usual.join("luna"), "/Miniaturist".into()] {
            assert_eq!(first_port(&other, USUAL_PORT), ANY);
        }
    }
}
