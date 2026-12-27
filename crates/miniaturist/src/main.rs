//! Miniaturist turns photos into 3D figures and checks whether they can be printed.
//!
//! The program is a command line, an MCP server and the engine. The first two turn a request into an operation, hand it to
//! the engine in the background and show the answer. The engine also serves the app in the browser.

mod agents;
mod arguments;
mod commands;
mod mcp;
mod names;
mod terminal;
mod uninstall;

use std::{
    env,
    error::Error,
    fs,
    io::{self, IsTerminal, stderr, stdout},
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, ExitCode},
};

use clap::ArgMatches;
use miniaturist_engine::{Access, Client, Engine, help, licences, serve, show_page, usual_home};
use terminal::print;
use tokio::runtime::Runtime;
use tracing_subscriber::filter::LevelFilter;

/// A file in the folder with the projects. It names the project of the last command.
const LAST_PROJECT: &str = ".last-project";

fn main() -> ExitCode {
    let mut words: Vec<_> = env::args_os().collect();
    // Whoever types just the name wants the app. Another program gets the help.
    if words.len() == 1 && stdout().is_terminal() {
        words.push(commands::OPEN.into());
    }
    carry_out(&commands::all().get_matches_from(words)).unwrap_or_else(|problem| {
        eprintln!("error: {problem}");
        ExitCode::FAILURE
    })
}

fn carry_out(matches: &ArgMatches) -> Result<ExitCode, Box<dyn Error>> {
    let (command, options) = matches.subcommand().expect("clap asks for a command");
    let level = if command == "engine" { LevelFilter::INFO } else { LevelFilter::WARN };
    tracing_subscriber::fmt().with_writer(stderr).with_max_level(level).init();

    let home = home()?;
    let engine = Client::new(&home)?;
    if let Some((operation, input)) = commands::operation(command, options) {
        return terminal::carry_out(&engine, &home, &operation, input, options);
    }
    let choice = |name| options.get_one::<String>(name).map(String::as_str);
    match command {
        commands::OPEN => {
            let address = engine.new_page()?;
            if !show_page(&address) {
                let problem = "no browser could be started. Open this address in yours within five minutes";
                return Err(format!("{problem}: {address}").into());
            }
            print("Miniaturist is open in your browser.")?;
        }
        "connect" => return agents::connect(choice("agent").unwrap_or_default()),
        "full-control" if choice("switch") == Some("on") => {
            engine.set_full_control(true)?;
            print("AI agents may now export, delete and load the AI model without asking you.")?;
        }
        "full-control" => {
            engine.set_full_control(false)?;
            print("AI agents have to wait for your click before they export, delete or load the AI model.")?;
        }
        "network" => match engine.set_network(choice("switch") == Some("on"))? {
            Some(Access { address, password }) => {
                let address = address.unwrap_or_else(|| {
                    "none found yet. As soon as this computer is connected to a network, type `miniaturist \
                     network on` again."
                        .into()
                });
                print(&format!(
                    "Other computers in your network can use Miniaturist in their browser now.\n\n  \
                     Address:  {address}\n  Password: {password}\n\n\
                     The connection isn't encrypted, so only do this in a network you trust. Whoever has the password can \
                     see, change and delete all projects, and answer the questions of AI agents.\n\n\
                     macOS may ask whether Miniaturist may accept incoming connections. It asks on the screen of this computer, not on the \
                     other one. Allow it here."
                ))?;
            }
            None => print("Other computers can't use Miniaturist any more.")?,
        },
        "mcp" => mcp::serve(engine)?,
        "engine" => {
            close_inherited_files()?;
            if Runtime::new()?.block_on(serve(Engine::open(home)?))? {
                return Err(Command::new(env::current_exe()?).arg("engine").exec().into());
            }
        }
        "helper" => help()?,
        "stop" if engine.stop()? => print("The engine has ended.")?,
        "stop" => print("The engine wasn't running.")?,
        "licences" => print(&licences())?,
        "uninstall" => uninstall::uninstall(&engine, &home)?,
        _ => unreachable!("clap knows no other command"),
    }
    Ok(ExitCode::SUCCESS)
}

/// The folder with the projects.
fn home() -> io::Result<PathBuf> {
    chosen_home().or_else(usual_home).ok_or_else(|| io::Error::other("your home folder can't be found"))
}

/// The folder that the person has chosen for the projects, if any.
fn chosen_home() -> Option<PathBuf> {
    folder_in("MINIATURIST_HOME")
}

/// The folder that a variable names.
fn folder_in(variable: &str) -> Option<PathBuf> {
    env::var_os(variable).filter(|name| !name.is_empty()).map(PathBuf::from)
}

/// Closes the files and pipes that came from the program that started this one, all but stdin, stdout and stderr. The
/// engine would keep them open long after that program, and whoever reads such a pipe to its end would have to wait.
fn close_inherited_files() -> io::Result<()> {
    let number = |entry: io::Result<fs::DirEntry>| entry.ok()?.file_name().to_str()?.parse::<i32>().ok();
    let open: Vec<_> = fs::read_dir("/dev/fd")?.filter_map(number).collect();
    for file in open.into_iter().filter(|file| *file > 2) {
        // This fails for the list itself, which is closed by now.
        let _ = nix::unistd::close(file);
    }
    Ok(())
}
