//! The address and the key that open pages know.

use std::{net::TcpListener, os::unix::fs::PermissionsExt};

use super::{
    served::{Reply, Served, serve},
    *,
};

/// Ends an engine and returns its folder for the next one.
pub(super) fn stop(served: Served) -> Lab {
    served.post("/api/stop", &json!({}));
    until(|| served.server.is_finished());
    served.lab.restart()
}

#[test]
fn a_page_finds_the_next_engine_at_the_same_address() {
    let first = serve(Lab::new());
    let (address, key) = (first.running.address.clone(), first.running.key.clone());
    let file = fs::metadata(first.lab.engine.home().join(".engine-door.json")).unwrap();
    assert_eq!(file.permissions().mode() & 0o777, 0o600);
    let second = serve(stop(first));
    assert_eq!((&second.running.address, &second.running.key), (&address, &key));

    // While another program is there, the key isn't safe any more: an open page may have told it.
    let lab = stop(second);
    let other = TcpListener::bind(address.strip_prefix("http://").unwrap()).unwrap();
    let third = serve(lab);
    assert!(third.running.address != address && third.running.key != key);
    let key_of_third = third.running.key.clone();
    let lab = stop(third);
    drop(other);
    let fourth = serve(lab);
    assert_eq!(fourth.running.address, address);
    assert!(![&key, &key_of_third].contains(&&fourth.running.key));

    // A damaged file is no reason to stay away.
    let lab = stop(fourth);
    fs::write(lab.engine.home().join(".engine-door.json"), "{\"port\"").unwrap();
    assert_ne!(serve(lab).running.key, key);
}

/// Asks for a new page and returns the ticket for it.
fn ticket(served: &Served) -> String {
    let page = served.post("/api/ticket", &json!({}))["address"].take();
    let start = format!("{}/#ticket=", served.running.address);
    page.as_str().unwrap().strip_prefix(&start).unwrap_or_else(|| panic!("{page}")).into()
}

/// Asks for the key like a page that doesn't have it yet.
fn enter(served: &Served, ticket: &str) -> Reply {
    enter_from(served, &format!("http://{}", served.host()), ticket)
}

fn enter_from(served: &Served, origin: &str, ticket: &str) -> Reply {
    let headers = [("Host", served.host()), ("Origin", origin), ("Content-Type", "application/json")];
    served.send("POST /api/enter", &headers, json!({"ticket": ticket}).to_string().as_bytes())
}

#[test]
fn a_ticket_lets_one_page_in() {
    let served = serve(Lab::new());
    let [one, other] = [ticket(&served), ticket(&served)];
    assert_eq!(enter(&served, &other).json(), json!({"key": served.running.key}));
    for used_or_guessed in [&*other, &one[1..], "", &"0".repeat(32)] {
        let reply = enter(&served, used_or_guessed);
        assert!(reply.status == 401 && !reply.text().contains(&served.running.key), "{used_or_guessed}");
    }
    assert_eq!(enter_from(&served, "http://127.0.0.1:3999", &one).status, 403, "it isn't for other pages");
    assert_eq!(enter(&served, &one).status, 200);
}

#[test]
fn a_ticket_gets_old() {
    let served = serve(Lab::with_times(Times { tickets: Duration::from_millis(50), ..Times::default() }));
    let ticket = ticket(&served);
    sleep(Duration::from_millis(60));
    assert_eq!(enter(&served, &ticket).status, 401);
}
