//! The command line as a person uses it, with a made-up engine.

use std::{
    env, fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use miniaturist_engine::operations::Operation;
use serde_json::{Value, json};

use crate::{PROGRAM, command, made_up_engine::MadeUpEngine, run, text, until};

/// Runs a command that has to work and returns the data of its answer, which name operation and input.
fn data(home: &Path, line: &str) -> Value {
    let output = run(home, &format!("{line} --json"));
    assert!(output.status.success(), "{line}: {output:?}");
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    answer["data"].clone()
}

/// Makes a program that only prints how it was called, and returns its folder.
fn make_program(home: &Path, name: &str) -> PathBuf {
    let folder = home.join("programs");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(name), "#!/bin/sh\necho called: $0 \"$@\"\n").unwrap();
    fs::set_permissions(folder.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    folder
}

#[test]
fn every_operation_has_a_command() {
    let engine = MadeUpEngine::with(&["luna"]);
    let mut left: Vec<_> = Operation::list().iter().map(|entry| entry.name).collect();
    for (line, operation, input) in [
        ("list", "list_projects", json!({})),
        (
            "new Luna --height 80.5 --method print-service",
            "create_project",
            json!({"name": "Luna", "height_mm": 80.5, "method": "print-service"}),
        ),
        ("show", "get_project", json!({"project": "luna"})),
        ("add /a.stl /b.jpg", "add_files", json!({"project": "luna", "files": ["/a.stl", "/b.jpg"]})),
        (
            "cut-out photo-1 --subjects 1,3",
            "cut_out",
            json!({"project": "luna", "photo": "photo-1", "subjects": [1, 3]}),
        ),
        ("drafts", "make_drafts", json!({"project": "luna", "more": false})),
        (
            "drafts luna --photo photo-2 --more",
            "make_drafts",
            json!({"project": "luna", "photo": "photo-2", "more": true}),
        ),
        ("finish 2", "finish_draft", json!({"project": "luna", "draft": "2", "colours": false})),
        ("finish 2 --colours", "finish_draft", json!({"project": "luna", "draft": "2", "colours": true})),
        (
            "set --turn -90 --up -z --level false",
            "change_settings",
            json!({"project": "luna", "turn": -90.0, "up": "-z", "level": false}),
        ),
        (
            "look --from 0,-45.5 --at -12,4,30 --radius 5 --raw-model",
            "look",
            json!({
                "project": "luna",
                "from": [0.0, -45.5],
                "close_up": {"at": [-12.0, 4.0, 30.0], "radius_mm": 5.0},
                "raw_model": true
            }),
        ),
        ("compare", "compare_with_photos", json!({"project": "luna"})),
        ("check", "check_print", json!({"project": "luna"})),
        (
            "repair close-hole --at [1,2,3] --radius .5",
            "repair",
            json!({"project": "luna", "action": "close-hole", "at": [1.0, 2.0, 3.0], "radius_mm": 0.5}),
        ),
        (
            "base --shape oval --name Luna --font script --height 3 --margin 4 --sink 1",
            "set_base",
            json!({
                "project": "luna",
                "shape": "oval",
                "name": "Luna",
                "font": "script",
                "height_mm": 3.0,
                "margin_mm": 4.0,
                "sink_mm": 1.0
            }),
        ),
        (
            "base luna --automatic base,name --automatic stand --length 120 --move -3,1.5 --letter 12 --name-turn -90 \
             --name-at 0,-20",
            "set_base",
            json!({
                "project": "luna",
                "automatic": ["base", "name", "stand"],
                "length_mm": 120.0,
                "move_mm": [-3.0, 1.5],
                "letter_mm": 12.0,
                "name_turn": -90.0,
                "name_at_mm": [0.0, -20.0]
            }),
        ),
        (
            "set --tip-lengthwise -4.5 --tip-sideways 2",
            "change_settings",
            json!({"project": "luna", "tip_lengthwise": -4.5, "tip_sideways": 2.0}),
        ),
        (
            "colours luna --filaments light-grey --base #F0eee8 --name automatic",
            "set_colours",
            json!({
                "project": "luna",
                "other_try": false,
                "filaments": ["light-grey"],
                "base": "#F0eee8",
                "name": "automatic"
            }),
        ),
        (
            "colours --filaments=",
            "set_colours",
            json!({"project": "luna", "filaments": [], "other_try": false}),
        ),
        (
            "colours --figure photo --other-try",
            "set_colours",
            json!({"project": "luna", "figure": "photo", "other_try": true}),
        ),
        (
            "colours luna --at 8.4,-1.2,27.2 --size 1.5 --colour black",
            "set_colours",
            json!({
                "project": "luna",
                "at": [8.4, -1.2, 27.2],
                "size_mm": 1.5,
                "colour": "black",
                "other_try": false
            }),
        ),
        ("undo", "undo", json!({"project": "luna"})),
        ("undo 2", "undo", json!({"project": "luna", "steps": 2})),
        ("redo 2", "undo", json!({"project": "luna", "steps": 2, "redo": true})),
        ("undo --back-to 3-7e2e", "undo", json!({"project": "luna", "back_to": "3-7e2e"})),
        ("export --open-in-slicer", "export", json!({"project": "luna", "open_in_slicer": true})),
        ("delete luna --yes", "delete_project", json!({"project": "luna"})),
        ("wait work-1", "wait", json!({"work": "work-1"})),
        ("cancel work-1", "cancel", json!({"work": "work-1"})),
    ] {
        let data = data(&engine.home, line);
        assert_eq!(data["operation"], operation, "{line}");
        assert_eq!(data["input"], input, "{line}");
        assert_eq!(data["by"], json!({"kind": "person"}));
        assert!(Operation::parse(operation, input).is_ok(), "{line}");
        left.retain(|name| *name != operation);
    }
    assert!(left.is_empty(), "no command for {left:?}");
}

#[test]
fn files_may_have_relative_paths() {
    let engine = MadeUpEngine::with(&["luna"]);
    let here = env::current_dir().unwrap();
    let data = |line| data(&engine.home, line)["input"].take();
    assert_eq!(
        data("new Luna a.stl ./b.jpg --height 80 c.png")["files"],
        json!([here.join("a.stl"), here.join("b.jpg"), here.join("c.png")])
    );
    assert_eq!(data("cut-out photo-1 --file cut.png")["file"], json!(here.join("cut.png")));
    assert_eq!(data("export --folder print")["folder"], json!(here.join("print")));
}

#[test]
fn a_new_project_needs_no_name() {
    let engine = MadeUpEngine::with(&[]);
    let new = |values: &[&str]| {
        let output = command(&engine.home, "new --json").args(values).output().unwrap();
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["data"]["input"].take()
    };
    let here = env::current_dir().unwrap();
    let [model, photo] = ["Old Luna.GLB", "b.jpg"].map(|name| here.join(name));
    assert_eq!(new(&["Old Luna.GLB", "b.jpg"]), json!({"name": "Old Luna", "files": [model, photo]}));
    assert_eq!(new(&["St. Bernard", "b.jpg"]), json!({"name": "St. Bernard", "files": [photo]}));
}

#[test]
fn shows_text_and_pictures() {
    let engine = MadeUpEngine::with(&["with-pictures"]);
    let picture = engine.home.join("pictures/from the front.png");
    fs::create_dir(engine.home.join("pictures")).unwrap();
    fs::write(&picture, "").unwrap();
    let output = run(&engine.home, "look");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), format!("Did look.\nfrom the front: {}\n", picture.display()));

    let output = run(&engine.home, "look --json");
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["text"], "Did look.");
    assert_eq!(answer["pictures"], json!([{"name": "from the front", "file": picture}]));
    assert_eq!(answer["failed"], false);
}

#[test]
fn exit_codes_tell_how_it_went() {
    let engine = MadeUpEngine::with(&["luna", "fails", "breaks"]);
    let failed = run(&engine.home, "check -p fails");
    assert_eq!(
        (failed.status.code(), text(&failed.stdout), text(&failed.stderr)),
        (Some(1), "", "Did \"miniaturist check\".\n")
    );
    let failed = run(&engine.home, "check -p fails --json");
    assert_eq!(failed.status.code(), Some(1));
    assert!(text(&failed.stdout).contains("\"failed\": true"));
    let broken = run(&engine.home, "check -p breaks");
    assert_eq!(broken.status.code(), Some(1));
    assert!(text(&broken.stderr).starts_with("error: the connection to the engine broke: "), "{broken:?}");

    for (line, problem) in [
        ("", "Usage:"),
        ("print", "unrecognized subcommand 'print'"),
        ("set -p luna --height tall", "'--height <MM>': a number such as 2.5 is needed"),
        ("set -p luna --height 2,5", "a number such as 2.5 is needed"),
        ("set -p luna --height nan", "a number such as 2.5 is needed"),
        ("undo -p luna 1.5", "a whole number is needed"),
        ("look -p luna --at 1,2 --radius 3", "3 numbers are needed, such as 12,-4,30"),
        ("look -p luna --at 1,2,3", "--radius <MM>"),
        ("base -p luna --move 1", "2 numbers are needed, such as 12,-4"),
        ("base -p luna --automatic all", "[possible values: stand, base, name]"),
        ("repair -p luna explode", "[possible values: fix, remove, thicken, smooth, close-hole, cut-flat]"),
        ("repair -p luna", "<ACTION>"),
        ("add -p luna", "<FILE>"),
    ] {
        let output = run(&engine.home, line);
        assert_eq!(output.status.code(), Some(2), "{line}: {output:?}");
        assert!(text(&output.stderr).contains(problem), "{line}: {output:?}");
    }
}

#[test]
fn the_project_may_be_left_out() {
    let none = run(&MadeUpEngine::with(&[]).home, "show");
    assert_eq!(none.status.code(), Some(2));
    assert!(text(&none.stderr).contains("miniaturist new"), "{none:?}");

    let engine = MadeUpEngine::with(&["luna", "rex"]);
    let home = &engine.home;
    let which = run(home, "show");
    assert_eq!(which.status.code(), Some(2));
    assert_eq!(text(&which.stderr), "error: name one of these projects with --project: luna, rex\n");
    data(home, "look rex");
    assert_eq!(data(home, "show")["input"]["project"], "rex");
    assert_eq!(text(&run(home, "show").stderr), "Project: rex\n");
    data(home, "new Luna");
    assert_eq!(data(home, "show")["input"]["project"], "luna");
    // A command that failed doesn't count.
    run(home, "show -p breaks");
    assert_eq!(data(home, "show")["input"]["project"], "luna");
}

#[test]
fn the_project_needs_no_option() {
    let engine = MadeUpEngine::with(&["luna", "rex"]);
    let input = |line: &str| data(&engine.home, line)["input"].take();
    for command in ["show", "set", "look", "compare", "check", "base", "colours", "export"] {
        for project in ["rex", "-p rex", "--project rex"] {
            assert_eq!(input(&format!("{command} {project}"))["project"], "rex", "{command} {project}");
        }
    }
    let twice = run(&engine.home, "show luna -p rex");
    assert_eq!(twice.status.code(), Some(2), "{twice:?}");
}

/// In the made-up engine, a project is called like its id in capital letters.
#[test]
fn a_project_is_found_by_its_name() {
    let engine = MadeUpEngine::with(&["luna", "luna-2"]);
    let project = |line: &str| data(&engine.home, line)["input"]["project"].take();
    assert_eq!([project("show Luna"), project("check LUNA-2")], ["luna", "luna-2"]);
    // The engine says that there is none.
    assert_eq!(project("show rex"), "rex");
}

/// Runs a command and types these words when it asks.
fn answer(home: &Path, line: &str, words: &str) -> Output {
    let mut command = command(home, line);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut command = command.spawn().unwrap();
    // A command that asks nothing may have ended already.
    let _ = command.stdin.take().unwrap().write_all(words.as_bytes());
    command.wait_with_output().unwrap()
}

#[test]
fn the_licence_comes_before_the_ai_model() {
    let engine = MadeUpEngine::with(&["luna"]);
    let home = &engine.home;
    // It is there.
    assert_eq!(text(&answer(home, "drafts", "").stdout), "Did \"miniaturist drafts\".\n");
    fs::write(home.join("to-load"), "").unwrap();
    for line in ["drafts luna", "finish 2 -p luna"] {
        let output = answer(home, line, "n\n");
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(said.contains("It is loaded only once: 10.1 GB. It includes DINOv3 by Meta."), "{said}");
        assert!(said.contains("Meta doesn't allow its use for weapons"), "{said}");
        assert!(said.contains("https://ai.meta.com/") && said.contains("Load it? [y/N]"), "{said}");
        assert!(said.ends_with("Nothing was loaded.\n"), "{said}");
        assert!(answer(home, line, "y\n").status.success());
        let output = answer(home, &format!("{line} --yes"), "");
        assert_eq!((output.status.code(), text(&output.stderr)), (Some(0), ""));
    }
    let count = |name| engine.operations().iter().filter(|operation| *operation == name).count();
    assert_eq!([count("make_drafts"), count("finish_draft")], [3, 2]);
}

#[test]
fn colours_from_the_photo_need_a_further_part() {
    let engine = MadeUpEngine::with(&["luna"]);
    let home = &engine.home;
    fs::write(home.join("colours-to-load"), "").unwrap();
    for line in ["finish 2 -p luna --colours", "colours luna --figure photo", "colours luna --other-try"] {
        let output = answer(home, line, "n\n");
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(said.contains("a further part of its AI model. It is loaded only once: 3.5 GB."), "{said}");
        assert!(!said.contains("Meta"), "it was accepted with the first part: {said}");
        assert!(answer(home, &format!("{line} --yes"), "").status.success());
    }
    for line in ["finish 2 -p luna", "colours luna --figure one", "colours luna --base white"] {
        assert!(answer(home, line, "").status.success(), "{line} needs nothing");
    }
    let elsewhere = MadeUpEngine::with(&["from-elsewhere"]);
    fs::write(elsewhere.home.join("colours-to-load"), "").unwrap();
    let output = answer(&elsewhere.home, "colours --figure photo", "");
    assert_eq!((output.status.code(), text(&output.stderr)), (Some(0), ""), "nobody loads anything in vain");
    // Both parts at once, with the licence.
    fs::write(home.join("to-load"), "").unwrap();
    let output = answer(home, "finish 2 -p luna --colours", "n\n");
    let said = text(&output.stderr);
    assert!(said.contains("only once: 13.6 GB. It includes DINOv3 by Meta."), "{said}");
}

#[test]
fn deleting_asks_first() {
    let engine = MadeUpEngine::with(&["luna", "rex"]);
    let delete = |line, words: &str| answer(&engine.home, line, words);
    for no in ["n\n", "\n", "", "yeah\n"] {
        let output = delete("delete -p luna", no);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(text(&output.stderr), "Delete LUNA for good? [y/N] Nothing was deleted.\n");
    }
    assert!(!engine.operations().contains(&"delete_project".into()));
    let output = delete("delete -p luna", "y\n");
    assert_eq!((output.status.code(), text(&output.stdout)), (Some(0), "Did \"miniaturist delete\".\n"));
    let output = delete("delete luna --yes", "");
    assert_eq!((output.status.code(), text(&output.stderr)), (Some(0), ""));
    // Another command may have used another project since, so it has to be named.
    let output = delete("delete --yes", "");
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("PROJECT"), "{output:?}");
}

#[test]
fn waits_until_the_work_is_done() {
    let engine = MadeUpEngine::with(&["long"]);
    let output = run(&engine.home, "check");
    assert_eq!((output.status.code(), text(&output.stdout)), (Some(0), "Did wait.\n"));
    assert_eq!(engine.operations(), ["list_projects", "check_print", "wait", "wait", "wait"]);
    // Nobody follows the steps where the output goes.
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn ctrl_c_cancels_the_work() {
    let engine = MadeUpEngine::with(&["endless"]);
    let count = |name| engine.operations().iter().filter(|operation| *operation == name).count();
    let command = command(&engine.home, "check").stderr(Stdio::piped()).spawn().unwrap();
    until("it waits for the work", || count("wait") > 0);
    assert!(Command::new("kill").args(["-INT", &command.id().to_string()]).status().unwrap().success());
    let output = command.wait_with_output().unwrap();
    assert_eq!((output.status.code(), text(&output.stderr)), (Some(1), "Did wait.\n"));
    assert_eq!(count("cancel"), 1);
}

/// `script` makes a terminal for the program that it runs. It works like this on a Mac only.
#[test]
#[cfg(target_os = "macos")]
fn a_terminal_shows_steps_and_opens_pictures() {
    let engine = MadeUpEngine::with(&["long", "with-pictures"]);
    let home = &engine.home;
    let picture = home.join("pictures/front.png");
    fs::create_dir(home.join("pictures")).unwrap();
    fs::write(&picture, "").unwrap();
    let programs = make_program(home, "open");
    let in_terminal = |line: &str| {
        let mut script = Command::new("/usr/bin/script");
        script.args(["-q", "/dev/null", PROGRAM]).args(line.split(' ')).stdin(Stdio::null());
        script.env("MINIATURIST_HOME", home).env("PATH", &programs);
        text(&script.output().unwrap().stdout).replace("\r\n", "\n")
    };
    let shown = in_terminal("check -p long");
    assert!(shown.contains("\r\x1b[Kstep 1\r\x1b[Kstep 2\r\x1b[Kstep 3\r\x1b[KDid wait.\n"), "{shown:?}");

    let opened = format!("called: {}/open {}\n", programs.display(), picture.display());
    assert!(in_terminal("look -p with-pictures").ends_with(&opened));
    assert!(!in_terminal("look -p with-pictures --no-open").contains("called"));
    assert!(!in_terminal("look -p with-pictures --json").contains("called"));
    assert!(in_terminal("compare -p with-pictures").ends_with(&opened));
    assert!(!in_terminal("check -p with-pictures").contains("called"));
    let without_terminal = command(home, "look -p with-pictures").env("PATH", &programs).output().unwrap();
    assert!(!text(&without_terminal.stdout).contains("called"));
}

#[test]
fn connects_agents() {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path();
    for (agent, scope) in [("claude", " --scope user"), ("codex", "")] {
        let programs = make_program(home, agent);
        let mut connect = command(home, &format!("connect {agent}"));
        connect.env("PATH", &programs).env("HOME", home);
        // Codex wouldn't pass the variables on, and the agent would work in another folder.
        let [folder, model] = [home.to_owned(), home.join("no-model")].map(|it| it.display().to_string());
        let folder = format!(" --env MINIATURIST_HOME={folder} --env MINIATURIST_MODEL={model}");
        for folder in [&*folder, ""] {
            let output = connect.output().unwrap();
            assert_eq!(output.status.code(), Some(0));
            let arguments = format!("mcp add miniaturist{scope}{folder} -- {PROGRAM} mcp");
            let called = format!("called: {}/{agent} {arguments}", programs.display());
            let next = "Start a new session and ask for a figure, for example: \"Make a figure from luna.jpg with \
                        Miniaturist.\"\nPictures that the agent looks at go to the company that runs it.";
            // Codex only finds the app by its skill.
            let skill = home.join(".agents/skills/miniaturist");
            let wrote = format!("Wrote a skill for it: {}\n", skill.display());
            let wrote = if agent == "codex" { &*wrote } else { "" };
            assert_eq!(text(&output.stdout), format!("{agent} {arguments}\n{called}\n{wrote}{next}\n"));
            let skill = fs::read_to_string(skill.join("SKILL.md"));
            assert_eq!(skill.is_ok_and(|text| text.contains("mcp__miniaturist__")), agent == "codex");
            connect.env_remove("MINIATURIST_HOME").env_remove("MINIATURIST_MODEL");
        }

        fs::remove_file(programs.join(agent)).unwrap();
        let output = connect.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(text(&output.stderr).contains(&format!("there is no command \"{agent}\"")));
    }
}
