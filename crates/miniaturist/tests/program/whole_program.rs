//! The program with its real engine, as people and agents use it together.

use std::{
    fs::{self, File},
    path::Path,
    process::Command,
    sync::mpsc::channel,
    thread::{self, sleep},
    time::{Duration, SystemTime},
};

use image::{Rgba, RgbaImage};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    PROGRAM,
    agent::{self, Agent, REVISIONS, question},
    command,
    page::{Browser, Page},
    run, text, until,
};

/// A folder for projects. The engine that looks after it ends with the test.
struct Home(TempDir);

impl Home {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    /// Runs a command that has to work and returns what it prints.
    fn run(&self, line: &str) -> String {
        let output = run(self.path(), line);
        assert!(output.status.success(), "{line}: {output:?}");
        text(&output.stdout).into()
    }

    fn agent(&self) -> Agent {
        Agent::start(command(self.path(), "mcp"), REVISIONS[0])
    }

    /// Process id of the engine.
    fn engine(&self) -> u64 {
        let running = fs::read(self.path().join(".engine.json")).unwrap();
        serde_json::from_slice::<Value>(&running).unwrap()["process"].as_u64().unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        run(self.path(), "stop");
    }
}

/// Sends a signal to a process. Returns false if there is no such process.
fn signal(process: u64, signal: &str) -> bool {
    Command::new("kill").args([signal, &process.to_string()]).output().unwrap().status.success()
}

fn wait_for_end(engine: u64) {
    until("the engine has ended", || !signal(engine, "-0"));
}

/// Clicks in the app and returns the status.
fn click(page: &Page, work: &str, yes: bool) -> u16 {
    page.post("/api/answer", &json!({"work": work, "yes": yes})).0
}

/// `script` makes a terminal for the program that it runs. It works like this on a Mac only.
#[test]
#[cfg(target_os = "macos")]
fn the_name_alone_opens_the_app_in_a_terminal() {
    let home = Home::new();
    let browser = Browser::new(home.path());
    let mut script = Command::new("/usr/bin/script");
    script.args(["-q", "/dev/null", PROGRAM]).stdin(std::process::Stdio::null());
    script
        .env("MINIATURIST_HOME", home.path())
        .env("MINIATURIST_MODEL", "/nowhere")
        .env("BROWSER", &browser.program);
    let output = script.output().unwrap();
    assert!(text(&output.stdout).contains("Miniaturist is open in your browser."), "{output:?}");
    let page = Page::open(&browser.address(1)).unwrap();
    home.run("new Luna");
    let list = json!({"operation": "list_projects", "input": {}, "by": {"kind": "person"}, "patience": 0});
    assert_eq!(page.post("/api/run", &list).1["data"]["projects"][0]["project"], "luna");

    let output = command(home.path(), "open").env("BROWSER", &browser.program).output().unwrap();
    assert_eq!(text(&output.stdout), "Miniaturist is open in your browser.\n");
    let address = browser.address(2);
    assert!(Page::open(&address).is_some() && Page::open(&address).is_none(), "each ticket works once");

    // The person still gets in if there is no browser.
    let output = command(home.path(), "open").env("BROWSER", "false").output().unwrap();
    let problem = text(&output.stderr);
    assert!(output.status.code() == Some(1) && problem.contains("no browser could be started"), "{problem}");
    assert!(Page::open(problem.split(' ').next_back().unwrap().trim()).is_some());
}

#[test]
fn a_person_and_an_agent_share_an_engine() {
    for revision in REVISIONS {
        let home = Home::new();
        assert!(home.run("new Luna").contains("with the id luna"));
        let engine = home.engine();
        let mut agent = Agent::start(command(home.path(), "mcp"), revision);
        let result = agent.call("set_base", json!({"project": "luna", "name": "Luna"}));
        assert_eq!(result["isError"], false, "{result}");
        let project = home.run("show");
        assert!(project.contains("wrote \"Luna\" on the base (Test Agent)"), "{project}");
        assert_eq!(home.engine(), engine);
    }
}

#[test]
fn an_agent_hears_which_value_is_wrong() {
    let home = Home::new();
    let mut agent = home.agent();
    for (tool, values, problem) in [
        ("set_base", json!({"project": "luna", "shape": "star"}), "oval"),
        ("get_project", json!({"projekt": "luna"}), "projekt"),
        ("get_project", json!({}), "project"),
        ("change_settings", json!({"project": "luna", "height_mm": "tall"}), "tall"),
    ] {
        let result = agent.call(tool, values);
        assert_eq!(result["isError"], true);
        let text = agent::text(&result);
        assert!(text.starts_with(tool) && text.contains(problem), "{text}");
    }
}

#[test]
fn an_engine_outlives_the_agent_that_started_it() {
    let home = Home::new();
    let mut agent = home.agent();
    agent.call("create_project", json!({"name": "Luna"}));
    let (work, _) = question(&agent.call("delete_project", json!({"project": "luna"})));
    let engine = home.engine();
    drop(agent);
    // The question is still open.
    let stopped = home.run(&format!("cancel {work}"));
    assert!(stopped.contains("stopped"), "{stopped}");
    assert_eq!(home.engine(), engine);
}

#[test]
fn clients_that_start_at_once_share_an_engine() {
    let home = Home::new();
    thread::scope(|scope| {
        for number in 0..4 {
            let home = &home;
            scope.spawn(move || home.run(&format!("new Person{number}")));
            scope.spawn(move || {
                home.agent().call("create_project", json!({"name": format!("Agent{number}")}))
            });
        }
    });
    let projects = home.run("list");
    assert_eq!(projects.lines().count(), 8, "{projects}");
    let log = fs::read_to_string(home.path().join(".engine.log")).unwrap();
    assert_eq!(log.matches("the engine runs").count(), 1, "{log}");
}

/// A pipe ends when everybody has closed it. Here, the first command inherits one that the engine must not keep.
#[test]
fn the_engine_holds_no_pipe_of_others() {
    let home = Home::new();
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", "\"$0\" new Luna 3>&1 >/dev/null", PROGRAM])
        .env("MINIATURIST_HOME", home.path())
        .env("MINIATURIST_MODEL", "/nowhere");
    let (sender, end) = channel();
    thread::spawn(move || sender.send(shell.output().unwrap()));
    assert!(end.recv_timeout(Duration::from_secs(60)).expect("the pipe is still open").status.success());
    assert!(signal(home.engine(), "-0"), "the engine still runs");
}

#[test]
fn a_killed_engine_is_started_again() {
    let home = Home::new();
    home.run("new Luna");
    let engine = home.engine();
    assert!(signal(engine, "-9"));
    assert!(home.run("set --height 80").starts_with("Done: set the height to 80 mm."));
    assert_ne!(home.engine(), engine);

    // This time an agent waits for a person's click.
    let mut agent = home.agent();
    let (work, _) = question(&agent.call("delete_project", json!({"project": "luna"})));
    let request = agent.send_call("wait", json!({"work": work}));
    sleep(Duration::from_millis(300));
    assert!(signal(home.engine(), "-9"));
    let result = agent.answer(request)["result"].take();
    assert!(agent::text(&result).starts_with("There is no work"), "{result}");
    assert!(home.run("show").contains("80 mm high"));
}

#[test]
fn a_stopped_engine_ends_and_withdraws_its_questions() {
    let home = Home::new();
    assert_eq!(home.run("stop"), "The engine wasn't running.\n");
    home.run("new Luna");
    let mut agent = home.agent();
    let (work, _) = question(&agent.call("delete_project", json!({"project": "luna"})));
    let request = agent.send_call("wait", json!({"work": work}));
    sleep(Duration::from_millis(300));
    let engine = home.engine();
    assert_eq!(home.run("stop"), "The engine has ended.\n");
    wait_for_end(engine);
    let result = agent.answer(request)["result"].take();
    assert!(agent::text(&result).starts_with("The engine ended before somebody answered"), "{result}");
    assert_eq!(home.run("stop"), "The engine wasn't running.\n");
    assert!(agent::text(&agent.call("list_projects", json!({}))).contains("Luna"));
}

#[test]
fn an_update_replaces_the_engine() {
    let home = Home::new();
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("miniaturist");
    let install = |age: u64| {
        let _ = fs::remove_file(&program);
        fs::copy(PROGRAM, &program).unwrap();
        let written = SystemTime::now() - Duration::from_secs(age);
        File::options().append(true).open(&program).unwrap().set_modified(written).unwrap();
    };
    let command = |name| {
        let mut command = Command::new(&program);
        command.arg(name).env("MINIATURIST_HOME", home.path()).env("MINIATURIST_MODEL", "/nowhere");
        command
    };
    install(100);
    let mut agent = Agent::start(command("mcp"), REVISIONS[0]);
    agent.call("create_project", json!({"name": "Luna"}));
    let old = home.engine();

    install(0);
    let list = command("list").output().unwrap();
    assert!(text(&list.stdout).contains("Luna"), "{list:?}");
    let new = home.engine();
    assert_ne!(new, old);
    wait_for_end(old);
    // An agent that still runs the old program goes on with the new engine.
    assert!(agent::text(&agent.call("list_projects", json!({}))).contains("Luna"));
    assert_eq!(home.engine(), new);
    run(home.path(), "stop");
}

#[test]
fn an_agent_deletes_only_after_a_click() {
    let home = Home::new();
    let browser = Browser::new(home.path());
    command(home.path(), "new Luna").env("BROWSER", &browser.program).output().unwrap();
    let mut agent = home.agent();
    let mut delete = || question(&agent.call("delete_project", json!({"project": "luna"})));

    // Nobody looks at the app, so it opens at the question.
    let (work, address) = delete();
    let shown = browser.address(1);
    assert!(shown.starts_with(&format!("{address}&ticket=")), "{shown}, not {address}");
    let page = &Page::open(&shown).unwrap();
    let asked = page.question();
    assert_eq!((&asked["work"], &asked["by"]["name"]), (&json!(work), &json!("Test Agent")));
    assert_eq!([click(page, &work, false), click(page, &work, true)], [200, 404]);
    assert!(home.path().join("luna").exists());

    // Now a page is open and waits for news.
    let work = thread::scope(|scope| {
        let asked = scope.spawn(|| page.question());
        sleep(Duration::from_millis(300));
        let (work, _) = delete();
        assert_eq!(asked.join().unwrap()["work"], work);
        work
    });
    assert_eq!(click(page, &work, true), 200);
    let result = agent.call("wait", json!({"work": work}));
    assert_eq!(result["isError"], false, "{result}");
    assert!(!home.path().join("luna").exists());
    // Another page would open while nobody waits for it.
    sleep(Duration::from_millis(500));
    assert_eq!(browser.shown().len(), 1, "the person already saw the app");
}

#[test]
fn full_control_ends_the_questions() {
    let home = Home::new();
    for name in ["Luna", "Rex"] {
        home.run(&format!("new {name}"));
    }
    let mut agent = home.agent();
    assert!(home.run("full-control on").contains("without asking you"));
    let result = agent.call("delete_project", json!({"project": "luna"}));
    assert!(agent::text(&result).starts_with("Deleted the project \"Luna\""), "{result}");

    assert!(home.run("full-control off").contains("wait for your click"));
    let result = agent.call("delete_project", json!({"project": "rex"}));
    assert!(agent::text(&result).starts_with("Delete \"Rex\" for good?"), "{result}");
    assert!(home.run("list").contains("Rex"));
}

#[test]
fn the_terminal_tells_what_other_computers_need() {
    let home = Home::new();
    let on = home.run("network on");
    let after = |title| on.split(title).nth(1).unwrap().split_whitespace().next().unwrap();
    assert!(after("Address:").starts_with("http://127.0.0.1:"), "{on}");
    assert_eq!(after("Password:").len(), 10);
    assert!(on.contains("on the screen of this computer"), "{on}");
    assert_eq!(home.run("network on"), on, "it was on already");
    home.run("stop");
    assert_eq!(home.run("network on"), on, "address and password stay");
    assert_eq!(home.run("network off"), "Other computers can't use Miniaturist any more.\n");
    assert_ne!(home.run("network on"), on, "there is a new password");
}

#[test]
fn folders_may_be_deleted_by_hand() {
    let home = Home::new();
    let folder = tempfile::tempdir().unwrap();
    let browser = Browser::new(folder.path());
    command(home.path(), "new Luna").env("BROWSER", &browser.program).output().unwrap();
    let mut agent = home.agent();
    let (work, _) = question(&agent.call("delete_project", json!({"project": "luna"})));
    fs::remove_dir_all(home.path().join("luna")).unwrap();
    let page = Page::open(&browser.address(1)).unwrap();
    assert_eq!(click(&page, &work, true), 200);
    let result = agent.call("wait", json!({"work": work}));
    assert!(agent::text(&result).starts_with("There is no project \"luna\""), "{result}");
    let result = agent.call("change_settings", json!({"project": "luna", "height_mm": 80}));
    assert!(agent::text(&result).starts_with("There is no project \"luna\""), "{result}");
    assert!(home.run("list").contains("no projects yet"));
    assert!(home.run("new Luna").contains("with the id luna."));

    // Now the folder with all projects.
    let engine = home.engine();
    fs::remove_dir_all(home.path()).unwrap();
    let result = agent.call("create_project", json!({"name": "Rex"}));
    assert_eq!(result["isError"], false, "{result}");
    wait_for_end(engine);
    assert_eq!(home.run("list").lines().count(), 1);
}

#[test]
fn an_agent_sees_a_model_and_a_photo() {
    let home = Home::new();
    let files = tempfile::tempdir().unwrap();
    let (model, photo) = (files.path().join("luna.stl"), files.path().join("luna.png"));
    let corners = ["0 0 0", "20 0 0", "0 20 0", "0 0 20"];
    let facet = |[a, b, c]: [usize; 3]| {
        let vertex = |i: usize| format!("vertex {}\n", corners[i]);
        format!("facet normal 0 0 0\nouter loop\n{}{}{}endloop\nendfacet\n", vertex(a), vertex(b), vertex(c))
    };
    let facets: String = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]].map(facet).concat();
    fs::write(&model, format!("solid luna\n{facets}endsolid luna\n")).unwrap();
    let subject = |x, y| if (20..60).contains(&x) && (10..70).contains(&y) { 255 } else { 0 };
    RgbaImage::from_fn(80, 80, |x, y| Rgba([120, 90, 60, subject(x, y)])).save(&photo).unwrap();

    let mut agent = home.agent();
    let mut picture = |tool, values| {
        let result = agent.call(tool, values);
        let blocks = result["content"].as_array().unwrap();
        assert!(blocks.iter().any(|block| block["type"] == "image"), "{tool}: {result}");
    };
    picture("create_project", json!({"name": "Luna", "files": [photo]}));
    run(home.path(), &format!("add {}", model.display()));
    picture("look", json!({"project": "luna", "raw_model": true}));
}
