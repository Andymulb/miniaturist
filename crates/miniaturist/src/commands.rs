//! The commands. Those for the operations are made from the list of operations, so that each operation has a command
//! and nothing is described twice.

use std::{
    iter,
    path::{PathBuf, absolute},
};

use clap::{Arg, ArgAction, ArgGroup, ArgMatches, Command};
use miniaturist_engine::operations::{Entry, Operation};
use serde_json::Value;

use crate::{
    arguments::{arguments, description, input, on_command_line},
    names,
};

/// Id of the argument for a project that is named without an option, as in `miniaturist look luna`.
const NAMED: &str = "named";

/// The command that opens the app.
pub const OPEN: &str = "open";

/// The command line of the program.
pub fn all() -> Command {
    let mut all = Command::new("miniaturist")
        .about(env!("CARGO_PKG_DESCRIPTION"))
        .version(env!("CARGO_PKG_VERSION"))
        .after_help("Ctrl-C cancels the work of a command.")
        .subcommand_required(true)
        .arg_required_else_help(true);
    for entry in Operation::list() {
        let command = command(&entry);
        all = all.subcommand(command.clone());
        if entry.name == "undo" {
            let about = description(&entry.input["properties"]["redo"]);
            let command = command.name("redo").about(about).long_about(None);
            // It takes no other values, and redo is one.
            all = all.subcommand(command.mut_arg("back_to", |argument| argument.hide(true)));
        }
    }
    let switch = Arg::new("switch").value_name("SWITCH").required(true).value_parser(["on", "off"]);
    all.subcommands([
        Command::new(OPEN)
            .about("Opens the app in the browser. In a terminal, the command alone does the same."),
        Command::new("connect")
            .about("Adds Miniaturist to an AI agent, so that the agent can make figures with it.")
            .arg(Arg::new("agent").value_name("AGENT").required(true).value_parser(["claude", "codex"])),
        Command::new("full-control")
            .about(
                "Lets AI agents export, delete and load the AI model without a person's click, or ends that.",
            )
            .arg(switch.clone()),
        Command::new("network")
            .about("Lets other computers in your network use Miniaturist in their browser, or ends that.")
            .arg(switch),
        Command::new("mcp")
            .about("Serves an AI agent over stdin and stdout. The agent starts this command itself."),
        Command::new("engine")
            .about("Runs the engine that does the work. Other commands start it when they need it."),
        Command::new("helper")
            .about("Makes 3D models from photos. The engine starts this command itself.")
            .hide(true),
        Command::new("stop").about("Ends the engine and the work it is doing. Every change is saved."),
        Command::new("licences").about("Prints the licences of Miniaturist and of everything in it."),
        Command::new("uninstall")
            .about("Removes the program and takes it out of the AI agents. Your projects stay."),
    ])
}

/// The operation that a command asks for, and its input. `None` if the command is about the program itself.
pub fn operation(command: &str, options: &ArgMatches) -> Option<(Entry, Value)> {
    let redo = command == "redo";
    let command = if redo { "undo" } else { command };
    let entry = Operation::list().into_iter().find(|entry| names::command(entry.name).0 == command)?;
    let mut input = input(options);
    if let Some(project) = input.as_object_mut().and_then(|input| input.remove(NAMED)) {
        input["project"] = project;
    }
    if redo {
        input["redo"] = true.into();
    }
    if entry.name == "create_project" {
        name_after_file(&mut input);
    }
    Some((entry, input))
}

/// In `miniaturist new luna.glb luna.jpg`, the project is called after the first file. If there is no such file, the
/// engine says so.
fn name_after_file(input: &mut Value) {
    const ENDINGS: [&str; 12] =
        ["ply", "stl", "obj", "glb", "3mf", "jpg", "jpeg", "png", "webp", "heic", "tif", "tiff"];
    let is_file = |name: &PathBuf| {
        let ending = name.extension().map(|ending| ending.to_string_lossy().to_lowercase());
        name.is_file() || ending.is_some_and(|ending| ENDINGS.contains(&&*ending))
    };
    let file = input["name"].as_str().map(PathBuf::from).filter(is_file);
    let Some((name, path)) =
        file.and_then(|file| Some((file.file_stem()?.to_str()?.into(), absolute(&file).ok()?)))
    else {
        return;
    };
    let others = input["files"].as_array().into_iter().flatten().cloned();
    input["files"] = iter::once(path.to_string_lossy().into()).chain(others).collect();
    input["name"] = name;
}

/// The command of an operation.
fn command(entry: &Entry) -> Command {
    let (name, without_option) = names::command(entry.name);
    let about = on_command_line(&entry.description);
    let first_sentence = about.split_inclusive(". ").next().unwrap_or_default().trim_end().to_owned();
    let arguments = arguments(&entry.input, without_option).into_iter().flat_map(|argument| {
        let help = "Id of the project. If left out, it is the only one, or the one of the command before.";
        match argument.get_id().as_str() {
            // It is a command of its own.
            "redo" => vec![],
            "back_to" => vec![argument.value_name("CHANGE")],
            // Only the output with --json tells it.
            value if names::is_for_programs(entry.name, value) => vec![argument.hide(true)],
            "project" if without_option.is_empty() => {
                let named = argument.clone().id(NAMED).long(None).help(help);
                vec![named, argument.short('p').hide(true).conflicts_with(NAMED)]
            }
            "project" => vec![argument.short('p').help(help)],
            "name" if entry.name == "create_project" => vec![argument.help(
                "Name of the project, for example \"Luna\". If left out, it is called after the first file.",
            )],
            _ => vec![argument],
        }
    });
    let command = Command::new(name)
        .about(first_sentence)
        .long_about(about)
        .args(arguments)
        .arg(flag("json", "Prints the answer as JSON."));
    let no_open = flag("no-open", "Prints where the pictures are without opening them.");
    match name {
        "look" | "compare" => command.arg(no_open),
        "drafts" | "finish" => {
            let yes = "Loads the AI model without asking, if it isn't there, and accepts Meta's licence for DINOv3.";
            let command = command.arg(flag("yes", yes));
            if name == "drafts" { command.arg(no_open) } else { command }
        }
        "colours" => {
            let yes = "Loads what the AI model lacks for colours from the photo without asking, and accepts Meta's licence \
                       for DINOv3 if that is among it.";
            command.arg(flag("yes", yes))
        }
        "delete" => command
            .arg(flag("yes", "Deletes without asking. The project has to be named then.").requires("which"))
            .group(ArgGroup::new("which").args([NAMED, "project"])),
        // The rest of the description is about calling it again. This command does that itself.
        "wait" => command.long_about(None),
        _ => command,
    }
}

fn flag(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name).long(name).help(help).action(ArgAction::SetTrue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_are_sound() {
        all().debug_assert();
    }

    #[test]
    fn help_shows_only_what_a_person_can_use() {
        let help = |name| all().find_subcommand(name).unwrap().clone().render_long_help().to_string();
        for (command, shown) in [("export", "--folder"), ("repair", "--problem")] {
            let help = help(command);
            assert!(help.contains(shown), "{help}");
            assert!(!help.contains("--figure") && !help.contains("--colours"), "{help}");
        }
        assert!(help("colours").contains("--figure <"));
        for command in all().get_subcommands() {
            let help = command.clone().render_long_help().to_string();
            assert!(!help.contains("\"\""), "a command is quoted once: {help}");
        }
    }
}
