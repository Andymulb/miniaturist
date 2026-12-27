//! Other computers in the network: who gets in, what they can do, and how it ends.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread::scope,
};

use super::{
    door::stop,
    served::{Reply, Served, send, serve},
    server::{busy, impatient, rest},
    *,
};
use crate::{Access, door::Door, server::MOST_GUESTS};

/// Another computer. It is this one, too, so the engine listens to nobody else.
struct Guest {
    /// How it calls the engine, for example `127.0.0.1:8748`.
    host: String,
    password: String,
}

impl Guest {
    /// Switches the network on.
    fn new(served: &Served) -> Self {
        let access: Access = serde_json::from_value(switch(served, true)).unwrap();
        let host = access.address.unwrap().strip_prefix("http://").unwrap().to_owned();
        Self { host, password: access.password }
    }

    fn ask_with(&self, key: &str, request: &str, body: &[u8]) -> Reply {
        let (key, origin) = (format!("Bearer {key}"), format!("http://{}", self.host));
        let headers = [
            ("Host", &*self.host),
            ("Origin", &origin),
            ("Authorization", &key),
            ("Content-Type", "application/json"),
        ];
        send(&self.host, request, &headers, body)
    }

    fn ask(&self, request: &str, body: &[u8]) -> Reply {
        self.ask_with(&self.password, request, body)
    }

    /// Runs an operation as the person at the other computer.
    fn run(&self, name: &str, input: Value) -> Value {
        self.run_for(&Caller::Person, name, input)
    }

    fn run_for(&self, by: &Caller, name: &str, input: Value) -> Value {
        let call = json!({"operation": name, "input": input, "by": by, "patience": 60});
        let reply = self.ask("POST /api/run", call.to_string().as_bytes());
        assert_eq!(reply.status, 200, "{name}: {}", reply.text());
        reply.json()
    }
}

fn switch(served: &Served, on: bool) -> Value {
    served.post("/api/network", &json!({"on": on}))
}

#[test]
fn only_the_password_opens_the_network() {
    let served = serve(Lab::new());
    let guest = Guest::new(&served);
    assert_eq!(guest.password.len(), 10);
    assert_eq!(guest.ask("GET /api/hello", b"").status, 200);
    let key = &served.running.key;
    for wrong in ["", "aaaaaaaaaa", &guest.password[1..], key] {
        for request in ["GET /api/hello", "GET /api/now?seen=0", "GET /api/projects/luna/export/3mf"] {
            let reply = guest.ask_with(wrong, request, b"");
            assert_eq!(reply.status, 401, "{wrong} {request}");
            assert!(
                reply.head.contains("www-authenticate"),
                "the page asks for the password: {}",
                reply.head
            );
        }
    }
    let password = format!("Bearer {}", guest.password);
    let reply = served.send("GET /api/hello", &[("Host", served.host()), ("Authorization", &password)], b"");
    assert_eq!(reply.status, 401, "the password is worth nothing on this computer itself");
    assert!(!reply.head.contains("www-authenticate"));
    let page = send(&guest.host, "GET /", &[("Host", &guest.host)], b"");
    assert!(page.text().starts_with("<!doctype html>"), "everybody gets the page itself");
}

/// A web page can have a name of its own that leads to this computer. So only names count that it can't have.
#[test]
fn no_web_page_gets_in_from_the_network() {
    let served = serve(Lab::new());
    let guest = Guest::new(&served);
    let port = guest.host.split_once(':').unwrap().1;
    let password = format!("Bearer {}", guest.password);
    let status = |host: &str, origin: &str| {
        let mut headers = vec![("Host", host), ("Authorization", &*password)];
        headers.extend((!origin.is_empty()).then_some(("Origin", origin)));
        send(&guest.host, "GET /api/hello", &headers, b"").status
    };
    for host in ["192.168.1.20", "other-name.local"] {
        let host = format!("{host}:{port}");
        assert_eq!([status(&host, ""), status(&host, &format!("http://{host}"))], [200, 200], "{host}");
        for origin in ["https://luna.example", "null", "http://192.168.1.21", &format!("https://{host}")] {
            assert_eq!(status(&host, origin), 403, "{host} {origin}");
        }
    }
    for name in ["luna.example", "localhost", "macs-name", "local", "luna.local.example", "[::1]", ""] {
        assert_eq!(status(&format!("{name}:{port}"), ""), 403, "{name}");
    }
    assert_eq!([status("192.168.1.20", ""), status("192.168.1.20:80", "")], [403, 403]);
}

#[test]
fn another_computer_can_do_everything_about_figures() {
    let served = serve(Lab::new());
    let guest = Guest::new(&served);
    let upload = |file: PathBuf| {
        let request = format!("POST /api/upload?name={}", file.file_name().unwrap().display());
        guest.ask(&request, &fs::read(file).unwrap()).json()["file"].take()
    };
    let files = [upload(served.lab.model()), upload(served.lab.cut_out())];
    let answer = guest.run("create_project", json!({"name": "Luna", "files": files}));
    assert_eq!(answer["failed"], false, "{answer}");
    assert_eq!(guest.ask("GET /api/projects/luna/picture", b"").status, 200);

    let get = |kind: &str| guest.ask(&format!("GET /api/projects/luna/export/{kind}"), b"");
    assert_eq!(get("3mf").status, 404, "nothing was exported yet");
    let exported = guest.run("export", json!({"project": "luna"}))["data"]["files"].take();
    for (kind, file) in ["3mf", "stl", "png"].iter().zip(exported.as_array().unwrap()) {
        let reply = get(kind);
        assert_eq!(reply.status, 200);
        assert!(reply.body == fs::read(file.as_str().unwrap()).unwrap(), "{kind}");
    }
    for kind in ["json", "..%2Fproject.json", "3mf%2F..%2F..%2Fproject.json", ""] {
        assert_eq!(get(kind).status, 404, "{kind}");
    }
    assert_eq!(guest.run("delete_project", json!({"project": "luna"}))["failed"], false);
}

#[test]
fn another_computer_names_no_files_and_opens_nothing_here() {
    let served = serve(Lab::new());
    let id = served.lab.project();
    let guest = Guest::new(&served);
    let home = served.lab.engine.home();
    let (own, photo) = (served.lab.model(), served.lab.cut_out());
    let uploaded =
        guest.ask("POST /api/upload?name=luna.stl", &fs::read(&own).unwrap()).json()["file"].take();
    let uploaded = PathBuf::from(uploaded.as_str().unwrap());
    let way_out = uploaded.with_file_name("..").join("luna/project.json");
    for (name, input) in [
        ("create_project", json!({"name": "Rex", "files": [own]})),
        ("create_project", json!({"name": "Rex", "files": [uploaded, own]})),
        ("add_files", json!({"project": id, "files": [own]})),
        ("add_files", json!({"project": id, "files": [way_out]})),
        ("add_files", json!({"project": id, "files": [home.join("luna/project.json")]})),
        ("cut_out", json!({"project": id, "photo": "photo-1", "file": photo})),
        ("export", json!({"project": id, "folder": served.lab.folder.path()})),
        ("export", json!({"project": id, "open_in_slicer": true})),
    ] {
        let answer = guest.run(name, input.clone());
        assert_eq!(answer["failed"], true, "{name} {input}");
        assert!(answer["text"].as_str().unwrap().starts_with("Another computer can't"), "{answer}");
    }
    assert!(served.lab.engine.load(&id).unwrap().exports.is_empty());
    // An agent's question would open a page here.
    let answer = guest.run_for(&Caller::agent("Codex"), "export", json!({"project": id}));
    assert_eq!(answer["failed"], false, "{answer}");
    assert_eq!(served.lab.engine.load(&id).unwrap().exports[0].by, Caller::Person);

    for route in ["settings", "network", "stop", "ticket", "reveal", "enter"] {
        let body = json!({"full_control": true, "on": true, "project": id, "ticket": ""}).to_string();
        assert_eq!(guest.ask(&format!("POST /api/{route}"), body.as_bytes()).status, 404, "{route}");
    }
}

#[test]
fn after_switching_off_nobody_is_in() {
    let served = serve(Lab::new());
    let guest = Guest::new(&served);
    assert_eq!(switch(&served, true)["password"], guest.password, "it is on already");
    let hello = format!(
        "GET /api/hello HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n\r\n",
        guest.host, guest.password
    );
    let mut open = TcpStream::connect(&guest.host).unwrap();
    open.write_all(hello.as_bytes()).unwrap();
    let mut answer = [0; 1000];
    assert!(open.read(&mut answer).unwrap() > 0 && answer.starts_with(b"HTTP/1.1 200"));

    let seen = guest.ask("GET /api/now?seen=0", b"").json()["seen"].take();
    let waiting = scope(|scope| {
        let waiting = scope.spawn(|| guest.ask(&format!("GET /api/now?seen={seen}"), b""));
        sleep(Duration::from_millis(100));
        assert_eq!(switch(&served, false), json!(null));
        waiting.join().unwrap()
    });
    assert_eq!(waiting.status, 503, "{}", waiting.text());
    let _ = open.write_all(hello.as_bytes());
    let count = open.read(&mut answer).unwrap_or(0);
    assert!(count == 0 || answer.starts_with(b"HTTP/1.1 503"), "an open connection still works");
    until(|| TcpStream::connect(&guest.host).is_err());

    let next = Guest::new(&served);
    assert_ne!(next.password, guest.password);
    assert_eq!(next.ask_with(&guest.password, "GET /api/hello", b"").status, 401);
}

/// Each connection takes one of the few files that macOS lets a program open.
#[test]
fn a_crowd_in_the_network_keeps_nobody_out_here() {
    let served = serve(Lab::new());
    let guest = Guest::new(&served);
    let hello = format!("GET /api/hello HTTP/1.1\r\nHost: {}\r\n\r\n", guest.host);
    let mut crowd: Vec<_> = (0..MOST_GUESTS)
        .map(|_| {
            let mut one = TcpStream::connect(&guest.host).unwrap();
            one.write_all(hello.as_bytes()).unwrap();
            assert!(one.read(&mut [0; 1000]).unwrap() > 0);
            one
        })
        .collect();
    let mut late = TcpStream::connect(&guest.host).unwrap();
    late.write_all(hello.as_bytes()).unwrap();
    late.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
    assert!(late.read(&mut [0; 1000]).is_err(), "it has to wait");
    assert_eq!(served.ask("GET /api/hello", b"").status, 200);

    crowd.pop();
    late.set_read_timeout(Some(PATIENCE)).unwrap();
    assert!(late.read(&mut [0; 1000]).unwrap() > 0, "somebody has made room");
    assert_eq!(switch(&served, false), json!(null));
    until(|| TcpStream::connect(&guest.host).is_err());
}

#[test]
fn a_page_knows_on_which_computer_it_is() {
    let served = serve(Lab::new());
    assert_eq!(served.now(0)["network"], json!(null));
    let guest = Guest::new(&served);
    let (own, other) = (served.now(0), guest.ask("GET /api/now?seen=0", b"").json());
    let access = json!({"address": format!("http://{}", guest.host), "password": guest.password});
    assert_eq!((&own["network"], &own["is_remote"]), (&access, &json!(false)));
    assert_eq!((&other["network"], &other["is_remote"]), (&json!(null), &json!(true)));
}

/// A page on another computer can't start an engine, and nobody at this one may notice that it is gone.
#[test]
fn there_is_always_an_engine_for_other_computers() {
    let served = busy(impatient(Duration::ZERO));
    let guest = Guest::new(&served);
    let (lab, needs_another) = rest(served);
    assert!(needs_another);

    let next = serve(lab);
    assert_eq!(guest.ask("GET /api/hello", b"").status, 200, "address and password stay");
    sleep(Duration::from_millis(500));
    assert!(!next.server.is_finished(), "it waits as long as the network is on");
    switch(&next, false);
    until(|| next.server.is_finished());
    assert!(Door::network(next.lab.engine.home()).is_none(), "off stays off");
}

#[test]
fn an_engine_starts_even_if_the_port_of_the_network_is_taken() {
    let served = serve(Lab::new());
    let guest = Guest::new(&served);
    let lab = stop(served);
    let _other = TcpListener::bind(&guest.host).unwrap();
    let served = serve(lab);
    assert_eq!(served.now(0)["network"], json!(null));
    let next = Guest::new(&served);
    assert_ne!(next.host, guest.host);
    assert_eq!(next.ask("GET /api/hello", b"").status, 200);
}
