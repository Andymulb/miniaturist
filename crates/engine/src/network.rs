//! The way in for other computers in the same network. A person switches it on. Then the engine listens for them, too, and
//! a password takes the place of the key.

use std::{
    env,
    io::{self, ErrorKind::AddrInUse},
    net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket},
    path::Path,
    sync::Arc,
};

use axum::http::{HeaderMap, header};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tracing::{info, warn};

use crate::{
    Engine,
    door::{Door, first_port},
    files::is_upload,
    operations::Operation,
    secret,
    server::{Gate, answer_all},
    work::lock,
};

/// The port for the usual folder.
const USUAL_PORT: u16 = 8748;

/// What the next engine has to know to go on.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub port: u16,
    pub password: String,
}

/// What a person types on another computer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Access {
    /// For the browser, for example `http://192.168.1.20:8748`. It changes with the network. None while this computer isn't
    /// in one.
    pub address: Option<String>,
    /// It counts until a person switches the network off.
    pub password: String,
}

/// The network while it is on. It ends when this is dropped.
pub(crate) struct Network {
    port: u16,
    password: String,
    _close: oneshot::Sender<()>,
}

impl Engine {
    /// What other computers need right now. `None` while the network is off.
    pub(crate) fn network(&self) -> Option<Access> {
        lock(&self.network).as_ref().map(|network| self.access(network))
    }

    /// What counts as the key on other computers. `None` while the network is off.
    pub(crate) fn password(&self) -> Option<String> {
        lock(&self.network).as_ref().map(|network| network.password.clone())
    }

    fn access(&self, Network { port, password, .. }: &Network) -> Access {
        let address = match self.network_address {
            Ipv4Addr::UNSPECIFIED => own_address(),
            only => Some(only),
        };
        Access {
            address: address.map(|address| format!("http://{address}:{port}")),
            password: password.clone(),
        }
    }

    /// Lets other computers in with a new password, or signs all of them out. Only call it for a person.
    pub(crate) fn set_network(self: &Arc<Self>, on: bool) -> io::Result<Option<Access>> {
        info!(on, "the network");
        let mut network = lock(&self.network);
        // Whoever hears of it waits for the lock before they look.
        self.news.tell();
        if on && network.is_none() {
            let port = first_port(self.home(), USUAL_PORT);
            *network = Some(self.listen(Kept { port, password: secret::password()? })?);
        } else if !on {
            // This comes first: it counts even if the disk is full.
            *network = None;
            Door::keep_network(self.home(), None)?;
        }
        Ok(network.as_ref().map(|network| self.access(network)))
    }

    /// Goes on where the engine before this one stopped.
    pub(crate) fn resume_network(self: &Arc<Self>) {
        let Some(kept) = Door::network(self.home()) else { return };
        match self.listen(kept) {
            Ok(network) => *lock(&self.network) = Some(network),
            Err(e) => {
                warn!(%e, "the network is off now");
                let _ = Door::keep_network(self.home(), None);
            }
        }
    }

    fn listen(self: &Arc<Self>, mut kept: Kept) -> io::Result<Network> {
        let listener = bind(self.network_address, kept.port)?;
        listener.set_nonblocking(true)?;
        kept.port = listener.local_addr()?.port();
        let Kept { port, password } = kept.clone();
        let gate = Gate { port, key: None };
        let (close, _) = answer_all(tokio::net::TcpListener::from_std(listener)?, self.clone(), gate);
        Door::keep_network(self.home(), Some(kept))?;
        Ok(Network { port, password, _close: close })
    }
}

/// Where the engine listens for other computers: at all addresses of this one. A trial names another in the variable
/// `MINIATURIST_NETWORK_ADDRESS`, because macOS asks the person as soon as a program listens to the network.
pub(crate) fn address() -> io::Result<Ipv4Addr> {
    match env::var_os("MINIATURIST_NETWORK_ADDRESS") {
        None => Ok(Ipv4Addr::UNSPECIFIED),
        Some(address) => address.to_string_lossy().parse().map_err(io::Error::other),
    }
}

fn bind(address: Ipv4Addr, port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((address, port)).map_err(|e| match e.kind() {
        AddrInUse => io::Error::other(format!("another program uses the port {port}. End it first.")),
        _ => e,
    })
}

/// The address of this computer in its network. `None` while it isn't in one.
fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // This sends nothing: it only makes the system choose the way there. The address is one for examples, which nobody has.
    // It counts as public, because a VPN often takes the private ones into its tunnel. If a VPN takes everything, this is
    // the address in the tunnel, and others may not reach it.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if !is_no_network(address) => Some(address),
        _ => None,
    }
}

/// Whether nobody else finds this computer there. It gives itself a "link-local" address if a network has none for it.
fn is_no_network(address: Ipv4Addr) -> bool {
    address.is_unspecified() || address.is_loopback() || address.is_link_local()
}

/// Whether a request names this computer in a way that no web page can choose for itself: by its number or its name in the
/// network.
pub(crate) fn is_meant(headers: &HeaderMap, port: u16) -> bool {
    let text = |name| headers.get(name).map(|value| value.to_str().unwrap_or_default());
    let host = text(header::HOST).unwrap_or_default();
    let name = host.strip_suffix(&format!(":{port}")).unwrap_or_default();
    (name.parse::<Ipv4Addr>().is_ok() || name.ends_with(".local"))
        && text(header::ORIGIN).is_none_or(|origin| origin.strip_prefix("http://") == Some(host))
}

/// Keeps other computers to the figures. They can name files that they have sent, but no others on this computer, and they
/// open nothing on its screen.
pub(crate) fn check(operation: &Operation, home: &Path) -> Result<(), &'static str> {
    let files = match operation {
        Operation::CreateProject(input) => input.files.as_slice(),
        Operation::AddFiles(input) => &input.files,
        Operation::CutOut(input) => input.file.as_slice(),
        Operation::Export(input) if input.folder.is_some() || input.open_in_slicer => {
            return Err("Another computer can't choose a folder on this one, or open the slicer here.");
        }
        Operation::Export(_)
        | Operation::ListProjects(_)
        | Operation::GetProject(_)
        | Operation::MakeDrafts(_)
        | Operation::FinishDraft(_)
        | Operation::ChangeSettings(_)
        | Operation::Look(_)
        | Operation::CompareWithPhotos(_)
        | Operation::CheckPrint(_)
        | Operation::RepairFigure(_)
        | Operation::SetBase(_)
        | Operation::SetColours(_)
        | Operation::Undo(_)
        | Operation::DeleteProject(_)
        | Operation::Wait(_)
        | Operation::Cancel(_) => &[],
    };
    if files.iter().all(|file| is_upload(file, home)) {
        return Ok(());
    }
    Err("Another computer can't name files on this one. It has to upload them.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_no_address_that_nobody_finds() {
        for address in ["0.0.0.0", "127.0.0.1", "169.254.7.20"] {
            assert!(is_no_network(address.parse().unwrap()), "{address}");
        }
        for address in ["192.168.1.20", "10.0.0.7", "172.16.4.2", "100.80.0.3"] {
            assert!(!is_no_network(address.parse().unwrap()), "{address}");
        }
        // Whatever network runs the tests, if any.
        assert!(own_address().is_none_or(|address| !is_no_network(address)));
    }

    #[test]
    fn says_which_port_is_taken() {
        let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = other.local_addr().unwrap().port();
        let problem = bind(Ipv4Addr::LOCALHOST, port).unwrap_err().to_string();
        assert_eq!(problem, format!("another program uses the port {port}. End it first."));
    }
}
