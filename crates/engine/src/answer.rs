use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{changes::checked_name, facts, refused::Refused};

/// Who asks for an operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Caller {
    /// The person, on the command line or in the browser.
    Person,
    /// An AI agent.
    Agent {
        /// Name of the program it runs in, for example "Claude Code".
        name: String,
    },
}

impl Caller {
    /// An AI agent in a program that gives itself this name. Without a name that fits in a line, it is just an agent.
    pub fn agent(name: &str) -> Self {
        Self::Agent { name: checked_name(name, "name").unwrap_or_else(|_| "AI agent".into()) }
    }

    /// For lists of what happened.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Person => "a person",
            Self::Agent { name } => name,
        }
    }
}

/// What an operation answers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Answer {
    /// Sentences for a person or an agent. Says what happened, what was found, and what makes sense next.
    pub text: String,
    /// The same facts for programs.
    pub data: Value,
    /// Pictures that help to judge the result.
    pub pictures: Vec<Picture>,
    /// Id of work that hasn't finished yet, or of a request that waits for a person's click.
    pub work: Option<String>,
    /// True if the operation didn't do what was asked. `text` says why and what to do.
    pub failed: bool,
}

impl Answer {
    /// Answer to an operation that didn't do what was asked. The text says why and what to do.
    pub(crate) fn failed(refused: impl Into<Refused>) -> Self {
        let Refused { text, reason } = refused.into();
        Self { text, data: facts::data(reason), failed: true, ..Self::default() }
    }
}

/// A picture with a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Picture {
    /// What it shows, for example "from the front".
    pub name: String,
    /// Path of the PNG file on this computer.
    pub file: std::path::PathBuf,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_has_a_name_for_one_line() {
        let long = "x".repeat(5000);
        let names = ["Claude Code", " codex\n", "", "two\nlines", "\u{1b}[31mred", &long];
        let expected = ["Claude Code", "codex", "AI agent", "AI agent", "AI agent", "AI agent"];
        assert_eq!(names.map(|name| Caller::agent(name).name().to_owned()), expected);
    }
}
