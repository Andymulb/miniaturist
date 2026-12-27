//! The server: whom it answers, and when it ends.

use std::{io::Write, net::TcpStream, os::unix::fs::PermissionsExt};

use super::{
    served::{Served, run_server, serve},
    *,
};
use crate::running::Running;

#[test]
fn answers_only_this_users_programs() {
    let served = serve(Lab::new());
    let (own, key) = (served.host(), format!("Bearer {}", served.running.key));
    let (localhost, no_port) = (own.replace("127.0.0.1", "localhost"), "127.0.0.1");
    let own_page = format!("http://{own}");
    let wrong_key = format!("Bearer {}", "0".repeat(64));
    for (status, headers) in [
        (200, vec![("Host", own), ("Authorization", &*key)]),
        (200, vec![("Host", &localhost), ("Authorization", &key)]),
        (200, vec![("Host", own), ("Authorization", &key), ("Origin", &own_page)]),
        (401, vec![("Host", own)]),
        (401, vec![("Host", own), ("Authorization", &wrong_key)]),
        (401, vec![("Host", own), ("Authorization", &served.running.key)]),
        (403, vec![("Host", "luna.example"), ("Authorization", &key)]),
        (403, vec![("Host", no_port), ("Authorization", &key)]),
        (403, vec![("Host", "127.0.0.1:1"), ("Authorization", &key)]),
        (403, vec![("Host", own), ("Authorization", &key), ("Origin", "https://luna.example")]),
        (403, vec![("Host", own), ("Authorization", &key), ("Origin", "null")]),
        (403, vec![("Host", "luna.example")]),
    ] {
        let reply = served.send("GET /api/hello", &headers, b"");
        assert_eq!(reply.status, status, "{headers:?}: {}", reply.text());
        assert!(!reply.text().contains(&served.running.key), "{}", reply.text());
        assert!(!reply.head.contains("access-control"), "no other page may read it: {}", reply.head);
        // Else another page could tell from a refusal that Miniaturist runs.
        for header in ["cross-origin-resource-policy: same-origin", "x-content-type-options: nosniff"] {
            assert!(reply.head.contains(header), "{status}: {}", reply.head);
        }
    }
    // The same goes for every other address.
    for request in [
        "GET /api/now?seen=0",
        "GET /api/projects/luna/picture",
        "GET /api/projects/luna/models/model-1",
        "GET /api/projects/luna/photos/photo-1/cut-out",
        "GET /api/projects/luna/figures/0/finished",
        "POST /api/answer",
        "POST /api/reveal",
        "POST /api/run",
        "POST /api/settings",
        "POST /api/stop",
        "POST /api/ticket",
        "POST /api/upload?name=luna.png",
        "POST /api/what-if",
    ] {
        assert_eq!(served.send(request, &[("Host", own)], b"{}").status, 401, "{request}");
        let headers = [("Host", own), ("Authorization", &*key), ("Origin", "http://127.0.0.1:3999")];
        assert_eq!(served.send(request, &headers, b"{}").status, 403, "{request}");
    }
    let body = format!("{{\"operation\": \"{}\"}}", "x".repeat(1_000_000));
    assert_eq!(served.ask("POST /api/run", body.as_bytes()).status, 413);

    let file = fs::metadata(served.lab.engine.home().join(".engine.json")).unwrap();
    assert_eq!(file.permissions().mode() & 0o777, 0o600);
}

/// Whoever gets the page still needs a ticket. It may be the one that says that the interface is missing.
#[test]
fn everybody_on_this_computer_gets_the_page_itself() {
    let served = serve(Lab::new());
    let get = |path: &str| served.send(&format!("GET {path}"), &[("Host", served.host())], b"");
    for path in [
        "/",
        "/index.html",
        "/luna",
        "/../Cargo.toml",
        "/..%2f..%2fCargo.toml",
        "//api/hello",
        "/%61pi/hello",
    ] {
        let reply = get(path);
        assert!(reply.text().starts_with("<!doctype html>"), "{path}: {}", reply.text());
        for header in [
            "content-type: text/html",
            "cache-control: no-store",
            "frame-ancestors 'none'",
            "cross-origin-resource-policy: same-origin",
            "x-content-type-options: nosniff",
        ] {
            assert!(reply.head.contains(header), "{path}: {}", reply.head);
        }
    }
    assert_eq!([get("/api/luna").status, served.ask("GET /api/luna", b"").status], [401, 404]);
    assert_eq!(served.send("GET /", &[("Host", "luna.example")], b"").status, 403);
    let licences = get("/licences.txt");
    assert!(licences.head.contains("content-type: text/plain; charset=utf-8"), "{}", licences.head);
    assert_eq!(licences.text(), crate::licences());
}

#[test]
fn the_licences_of_all_parts_come_along() {
    let licences = crate::licences();
    for part in [
        "Apache License",
        "MIT License",
        "The Rubik Project Authors",
        "The Bitter Project Authors",
        "based in part on the work of the Independent JPEG Group",
        "Dmitry Vyukov",
        "Copyright (c) Microsoft Corporation",
        "https://github.com/shivampkumar/trellis-mac",
        "Copyright 2026 Suvaditya Mukherjee",
        "Jeffrey 'Alex' Clark",
        "Soumith Chintala",
        "Built with DINOv3",
        crate::DINOV3_LICENCE,
        "Last Updated: August 19, 2025",
        "ITAR",
        "2023 Apple Inc.",
        "The ggml authors",
        "Bowen Peng",
        "Daisuke Okanohara",
        "Marqo",
    ] {
        assert!(licences.contains(part), "{part}");
    }
}

#[test]
fn passes_on_answers_and_mistakes() {
    let served = serve(Lab::new());
    let input = json!({"name": "Luna", "files": [served.lab.model()]});
    let answer = served.run("create_project", input);
    assert_eq!((&answer["failed"], &answer["data"]["project"]), (&json!(false), &json!("luna")));
    for (name, input, reason) in [
        ("get_project", json!({"project": "bello"}), "There is no project \"bello\"."),
        ("get_project", json!({"projekt": "luna"}), "unknown field `projekt`"),
        ("change_settings", json!({"project": "luna", "height_mm": "tall"}), "height_mm: invalid type"),
        (
            "look",
            json!({"project": "luna", "close_up": {"at": [1, 2], "radius_mm": 5}}),
            "close_up.at: invalid",
        ),
        ("print", json!({}), "there is no operation called print"),
    ] {
        let answer = served.run(name, input);
        assert_eq!(answer["failed"], true);
        assert!(answer["text"].as_str().unwrap().contains(reason), "{answer}");
    }
}

#[test]
fn a_person_answers_in_the_app() {
    let served = serve(Lab::new());
    let id = served.lab.project();
    let ask = || served.run("export", json!({"project": id}))["work"].take();
    let click = |work: &Value, yes| {
        served.ask("POST /api/answer", json!({"work": work, "yes": yes}).to_string().as_bytes()).status
    };
    let work = ask();
    let now = served.now(0);
    assert_eq!((&now["works"][0]["work"], &now["works"][0]["asks"]["name"]), (&work, &json!("Luna")));
    // Many people double-click. Only the first click counts.
    assert_eq!([click(&work, true), click(&work, true), click(&work, false)], [200, 404, 404]);
    assert_eq!(served.run("wait", json!({"work": work}))["failed"], false);
    assert_eq!(served.lab.engine.load(&id).unwrap().exports.len(), 1);

    let work = ask();
    assert_eq!([click(&work, false), click(&json!("work-1"), true)], [200, 404]);
    assert_eq!(served.run("wait", json!({"work": work}))["failed"], true);
    let work = ask();
    served.lab.succeed("change_settings", json!({"project": id, "height_mm": 80}));
    assert_eq!(click(&work, true), 404, "the question was about another figure");
    assert_eq!(served.lab.engine.load(&id).unwrap().exports.len(), 1);
}

/// An engine that has little patience with people who do nothing.
pub(super) fn impatient(page: Duration) -> Lab {
    Lab::with_times(Times { idle: Duration::from_millis(100), page, ..Times::default() })
}

/// Runs a server whose engine works until [`rest`], and doesn't end before that.
pub(super) fn busy(lab: Lab) -> Served {
    lab.workshop.is_slow.store(true, SeqCst);
    let input = json!({"name": "Luna", "files": [lab.model()]});
    lab.run_for(&Caller::Person, "create_project", input, Duration::ZERO);
    serve(lab)
}

/// Lets the engine finish its work and waits for its end. Returns whether another one should take its place.
pub(super) fn rest(served: Served) -> (Lab, bool) {
    served.lab.workshop.is_slow.store(false, SeqCst);
    let needs_another = served.server.join().unwrap();
    (served.lab.restart(), needs_another)
}

#[test]
fn ends_when_nobody_needs_it() {
    let lab = impatient(PATIENCE);
    assert!(!run_server(lab.engine.clone()), "nobody needs another one");
    let home = lab.engine.home();
    assert!(Running::read(home).is_none());
    assert!(
        open(home.into(), &lab.workshop, drafts::quick_ai(lab.folder.path()), Times::default()).is_err(),
        "one engine per folder"
    );
    let (_, needs_another) = rest(busy(lab.restart()));
    assert!(!needs_another);
}

/// A page can't start an engine. So there is always one while a page may be open, but none that holds much memory.
#[test]
fn a_fresh_engine_takes_over_while_a_page_is_open() {
    let first = busy(impatient(PATIENCE));
    first.now(0);
    let door = (first.running.address.clone(), first.running.key.clone());
    let (lab, needs_another) = rest(first);
    assert!(needs_another);

    // It knows of the page. As long as it has nothing to do, a fresh one in its place would change nothing.
    let second = serve(lab);
    assert_eq!((&second.running.address, &second.running.key), (&door.0, &door.1));
    sleep(Duration::from_millis(500));
    assert!(!second.server.is_finished());
    second.run("create_project", json!({"name": "Rex"}));
    let (lab, needs_another) = rest(second);
    assert!(needs_another);

    let third = busy(lab);
    third.post("/api/stop", &json!({}));
    assert!(!third.server.join().unwrap(), "a person wants it to end");
}

#[test]
fn a_page_that_nobody_has_seen_for_long_is_forgotten() {
    let served = busy(impatient(Duration::from_millis(300)));
    served.now(0);
    let (lab, _) = rest(served);
    assert!(!run_server(lab.engine.clone()));
}

/// Somebody in the network may have used up all files that it can open. That says nothing about another engine.
#[test]
fn goes_on_if_it_cannot_read_its_own_file() {
    let served = busy(impatient(PATIENCE));
    let file = served.lab.engine.home().join(".engine.json");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    sleep(Duration::from_millis(300));
    assert!(!served.lab.engine.is_retiring());
    fs::remove_file(&file).unwrap();
    until(|| served.server.is_finished());
}

/// Changes are saved and figures can be made again, so nothing gets lost.
#[test]
fn ends_even_if_its_work_never_would() {
    let served = serve(Lab::new());
    served.run("create_project", json!({"name": "Luna", "files": [served.lab.model()]}));
    let input = json!({"project": "luna", "name": "endless"});
    let work = served.run_for(&Caller::agent("Codex"), "set_base", input, Duration::ZERO)["work"].take();
    until(|| lock(&served.lab.workshop.begun).len() == 2);
    served.post("/api/stop", &json!({}));
    until(|| served.server.is_finished());

    let answer = served.lab.refuse("wait", json!({"work": work}));
    assert!(answer.starts_with("Done: wrote \"endless\" on the base.\nThe engine ended before"), "{answer}");
    assert!(!answer.contains("again"), "nobody should do it twice: {answer}");
    assert_eq!(served.lab.recipe("luna").base.name, "endless");
    let answer = served.lab.refuse("check_print", json!({"project": "luna"}));
    assert!(answer.contains("The engine is just ending."), "{answer}");
}

#[test]
fn ends_even_if_somebody_never_finishes_a_request() {
    let served = serve(Lab::new());
    let head = format!("POST /api/run HTTP/1.1\r\nHost: {}\r\n", served.host());
    let body = format!("{head}Authorization: Bearer {}\r\nContent-Length: 100\r\n\r\n{{", served.running.key);
    let _half: Vec<_> = ["POST /ap", &head, &body]
        .map(|request| {
            let mut stream = TcpStream::connect(served.host()).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            stream
        })
        .into();
    served.post("/api/stop", &json!({}));
    until(|| served.server.is_finished());
}
