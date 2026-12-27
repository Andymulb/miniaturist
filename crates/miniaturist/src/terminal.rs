//! Carries out operations for a person at a terminal.

use std::{
    error::Error,
    fs,
    io::{self, IsTerminal, Write, stderr, stdin, stdout},
    path::Path,
    process::{Command, ExitCode, exit},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread,
    time::Duration,
};

use clap::ArgMatches;
use miniaturist_engine::{Answer, Caller, Client, operations::Entry};
use serde_json::{Value, json};
use tokio::{
    runtime,
    signal::unix::{SignalKind, signal},
};

use crate::{LAST_PROJECT, names::translate};

/// How often to look for the next step of the work and for Ctrl-C.
const PATIENCE: Duration = Duration::from_millis(500);

/// Carries out an operation and shows the answer.
pub fn carry_out(
    engine: &Client,
    home: &Path,
    operation: &Entry,
    mut input: Value,
    options: &ArgMatches,
) -> Result<ExitCode, Box<dyn Error>> {
    let last_project = home.join(LAST_PROJECT);
    // Don't ask `options` for this: clap knows the arguments of a command in debug builds only.
    let needs_project = operation.input["properties"]["project"].is_object();
    if needs_project {
        input["project"] = which_project(engine, &last_project, input["project"].as_str())?.into();
    }
    let deletes = operation.name == "delete_project";
    if deletes && !options.get_flag("yes") && !may_delete(engine, &input["project"])? {
        eprintln!("Nothing was deleted.");
        return Ok(ExitCode::FAILURE);
    }
    let is_on = |name: &str| input[name] == true;
    // Whether the AI model has work to do, and also with colours.
    let (uses_ai_model, with_colours) = match operation.name {
        "make_drafts" => (true, false),
        "finish_draft" => (true, is_on("colours")),
        "set_colours" => (makes_colours(engine, &input)?, true),
        _ => (false, false),
    };
    if uses_ai_model
        && !options.get_flag("yes")
        && let Some(terms) = engine.ai_model_to_load(with_colours)?
        && !agrees(&format!("{terms}\nLoad it?"))?
    {
        eprintln!("Nothing was loaded.");
        return Ok(ExitCode::FAILURE);
    }
    let answer = wait_for(engine, operation.name, &input)?;
    show(&answer, options)?;
    if answer.failed {
        return Ok(ExitCode::FAILURE);
    }
    if let Some(project) = input["project"].as_str().or(answer.data["project"].as_str()) {
        // If this fails, the next command asks for the project. That is no reason to call this one failed.
        let _ = fs::write(last_project, project);
    }
    Ok(ExitCode::SUCCESS)
}

/// Writes a line to stdout. It is fine if nobody reads on, as in `miniaturist show | head -1`.
pub fn print(text: &str) -> io::Result<()> {
    match writeln!(stdout(), "{text}") {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn show(answer: &Answer, options: &ArgMatches) -> Result<(), Box<dyn Error>> {
    if options.get_flag("json") {
        return Ok(print(&serde_json::to_string_pretty(answer)?)?);
    }
    let text = translate(&answer.text);
    if answer.failed {
        eprintln!("{text}");
        return Ok(());
    }
    print(&text)?;
    for picture in &answer.pictures {
        print(&format!("{}: {}", picture.name, picture.file.display()))?;
    }
    // Only commands that are about their pictures have this option.
    let may_open = options.try_get_one("no-open").is_ok_and(|no_open| no_open == Some(&false));
    if may_open && !answer.pictures.is_empty() && stdout().is_terminal() && cfg!(target_os = "macos") {
        Command::new("open").args(answer.pictures.iter().map(|picture| &picture.file)).status()?;
    }
    Ok(())
}

/// The id of the project that is named by its id or its name. If none is named, the only one, or the one of the command
/// before.
fn which_project(
    engine: &Client,
    last_project: &Path,
    named: Option<&str>,
) -> Result<String, Box<dyn Error>> {
    let mut projects = projects(engine)?;
    if let Some(named) = named {
        let is_called = |name: &str| name.to_lowercase() == named.to_lowercase();
        if projects.iter().any(|(id, _)| id == named) || !projects.iter().any(|(_, name)| is_called(name)) {
            // If there is none, the engine says so.
            return Ok(named.into());
        }
        projects.retain(|(_, name)| is_called(name));
    }
    let ids: Vec<String> = projects.into_iter().map(|(id, _)| id).collect();
    let last = fs::read_to_string(last_project).unwrap_or_default();
    let problem = match ids.as_slice() {
        [id] => return Ok(id.clone()),
        _ if named.is_none() && ids.contains(&last) => {
            // Another command may have used another one since the person last looked.
            eprintln!("Project: {last}");
            return Ok(last);
        }
        [] => "there is no project yet, start one with: miniaturist new <NAME> [FILE]...".into(),
        _ => format!("name one of these projects with --project: {}", ids.join(", ")),
    };
    eprintln!("error: {problem}");
    // The same as after other wrong usage.
    exit(2)
}

/// Whether the AI model has to make colours for these choices. If it can't, or if they are there already, nobody has to load
/// anything for them, and the engine says the rest.
fn makes_colours(engine: &Client, input: &Value) -> Result<bool, Box<dyn Error>> {
    let is_other = input["other_try"] == true;
    if input["figure"] != "photo" && !is_other {
        return Ok(false);
    }
    let facts = wait_for(engine, "get_project", &json!({"project": input["project"]}))?.data;
    let colours = &facts["colours"];
    Ok(!colours.is_object() || colours["all_from"] == "photo" && (is_other || colours["to_make"] == true))
}

/// Asks whether a project may go for good.
fn may_delete(engine: &Client, project: &Value) -> Result<bool, Box<dyn Error>> {
    let Some((_, name)) = projects(engine)?.into_iter().find(|(id, _)| project == id) else {
        // There is nothing to delete, and the engine says so.
        return Ok(true);
    };
    agrees(&format!("Delete {name} for good?"))
}

/// Puts a question to the person. Anything but a yes is a no.
fn agrees(question: &str) -> Result<bool, Box<dyn Error>> {
    eprint!("{question} [y/N] ");
    let mut answer = String::new();
    stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}

/// Id and name of each project.
fn projects(engine: &Client) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let answer = engine.run("list_projects", json!({}), &Caller::Person, PATIENCE)?;
    let projects = answer.data["projects"].as_array().ok_or(answer.text)?;
    let id_and_name = |project: &Value| {
        let id = project["project"].as_str()?;
        Some((id.into(), project["name"].as_str().unwrap_or(id).into()))
    };
    Ok(projects.iter().filter_map(id_and_name).collect())
}

/// Carries out an operation and waits until its work is done. Ctrl-C cancels the work.
fn wait_for(engine: &Client, operation: &str, input: &Value) -> Result<Answer, Box<dyn Error>> {
    let run = |operation: &str, input: Value| engine.run(operation, input, &Caller::Person, PATIENCE);
    let interrupted = watch_for_ctrl_c()?;
    let mut shown = String::new();
    let mut answer = run(operation, input.clone())?;
    while let Some(work) = answer.work.take() {
        let step = answer.data["step"].as_str().unwrap_or_default();
        if step != shown && stderr().is_terminal() {
            eprint!("\r\x1b[K{step}");
            shown = step.into();
        }
        if interrupted.swap(false, SeqCst) {
            run("cancel", json!({"work": work}))?;
        }
        answer = run("wait", json!({"work": work}))?;
    }
    if !shown.is_empty() {
        eprint!("\r\x1b[K");
    }
    Ok(answer)
}

/// Becomes true when the person presses Ctrl-C. Pressing it twice ends the program at once.
fn watch_for_ctrl_c() -> io::Result<Arc<AtomicBool>> {
    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = interrupted.clone();
    let runtime = runtime::Builder::new_current_thread().enable_io().build()?;
    let mut presses = {
        let _inside = runtime.enter();
        signal(SignalKind::interrupt())?
    };
    thread::spawn(move || {
        runtime.block_on(presses.recv());
        flag.store(true, SeqCst);
        runtime.block_on(presses.recv());
        exit(130)
    });
    Ok(interrupted)
}
