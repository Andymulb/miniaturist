//! Adds the program to AI agents.

use std::{
    env,
    error::Error,
    fs, io,
    path::{Path, PathBuf, absolute},
    process::{Command, ExitCode},
};

use crate::{folder_in, terminal::print};

/// Codex doesn't tell its newest models which MCP servers there are, but it tells them which skills there are.
const CODEX_SKILL: &str = include_str!("codex_skill.md");
const SKILL_FILE: &str = "SKILL.md";

fn skill_folder(person: &Path) -> PathBuf {
    person.join(".agents/skills/miniaturist")
}

/// Adds this program to an agent as an MCP server, with the agent's own command for that.
pub fn connect(agent: &str) -> Result<ExitCode, Box<dyn Error>> {
    let program = env::current_exe()?.display().to_string();
    let mut words = vec!["mcp", "add", "miniaturist"];
    // Without the scope, Claude Code would know it only in the present folder.
    if agent == "claude" {
        words.extend(["--scope", "user"]);
    }
    // Codex doesn't pass its variables on. The agent would work in another folder.
    let mut variables = Vec::new();
    for variable in ["MINIATURIST_HOME", "MINIATURIST_MODEL"] {
        if let Some(folder) = folder_in(variable) {
            variables.push(format!("{variable}={}", absolute(folder)?.display()));
        }
    }
    words.extend(variables.iter().flat_map(|variable| ["--env", variable]));
    words.extend(["--", &program, "mcp"]);
    print(&format!("{agent} {}", words.join(" ")))?;
    let status = Command::new(agent).args(words).status().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => format!("there is no command \"{agent}\" on this computer"),
        _ => e.to_string(),
    })?;
    if !status.success() {
        return Ok(ExitCode::FAILURE);
    }
    if agent == "codex" {
        let skill = skill_folder(&env::home_dir().ok_or("your home folder can't be found")?);
        fs::create_dir_all(&skill)?;
        fs::write(skill.join(SKILL_FILE), CODEX_SKILL)?;
        print(&format!("Wrote a skill for it: {}", skill.display()))?;
    }
    print(
        "Start a new session and ask for a figure, for example: \"Make a figure from luna.jpg with Miniaturist.\"\n\
         Pictures that the agent looks at go to the company that runs it.",
    )?;
    Ok(ExitCode::SUCCESS)
}

/// Takes the program out of all agents. Returns those that still know it, for example because their settings can't be
/// written. One that isn't there or doesn't know it is no reason to stop.
pub fn disconnect(person: &Path) -> Vec<&'static str> {
    let skill = skill_folder(person);
    let _ = fs::remove_file(skill.join(SKILL_FILE));
    // This only works if the folder is empty. The person may keep something of their own there.
    let _ = fs::remove_dir(skill);
    let mcp = |agent: &str, words: &[&str]| Command::new(agent).arg("mcp").args(words).output();
    let _ = mcp("claude", &["remove", "miniaturist", "--scope", "user"]);
    let _ = mcp("codex", &["remove", "miniaturist"]);
    let knows_it =
        |agent: &&str| mcp(agent, &["get", "miniaturist"]).is_ok_and(|output| output.status.success());
    ["claude", "codex"].into_iter().filter(knows_it).collect()
}
