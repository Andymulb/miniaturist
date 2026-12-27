//! The installer and the way back. Every person here has a home folder of their own.

use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

use crate::{PROGRAM, text, until};

const LINE: &str = "export PATH=\"$HOME/.local/bin:$PATH\" # for Miniaturist";

struct Person {
    folder: TempDir,
    home: PathBuf,
    /// The installer as a release has it.
    script: String,
}

impl Person {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        fs::create_dir(&home).unwrap();
        let release = folder.path().join("release");
        fs::create_dir(&release).unwrap();
        fs::copy(PROGRAM, release.join("miniaturist")).unwrap();
        let archive = release.join("miniaturist-mac.tar.xz");
        let pack = |command: &mut Command| {
            let output = command.output().unwrap();
            assert!(output.status.success(), "{output:?}");
            text(&output.stdout).to_owned()
        };
        pack(Command::new("tar").arg("-cf").arg(&archive).arg("-C").arg(&release).arg("miniaturist"));
        let sum = pack(Command::new("shasum").args(["-a", "256"]).arg(&archive));
        let script = include_str!("../../../../scripts/install.sh")
            .replace("version=VERSION", "version=1.2.3")
            .replace("sha256=SHA256", &format!("sha256={}", sum.split(' ').next().unwrap()));
        Self { folder, home, script }
    }

    /// A command as in a new Terminal window. Claude Code and Codex only write down how they were called. They know no
    /// server, or every server with the variable KNOWS_IT.
    fn command(&self, program: impl AsRef<Path>) -> Command {
        let programs = self.folder.path().join("programs");
        for agent in ["claude", "codex"] {
            let file = programs.join(agent);
            fs::create_dir_all(&programs).unwrap();
            let script = format!(
                "#!/bin/sh\necho {agent} $* >> '{}'\n[ \"$2\" != get ] || [ -n \"$KNOWS_IT\" ]\n",
                self.calls().display()
            );
            fs::write(&file, script).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut command = Command::new(program.as_ref());
        command.env_clear().env("HOME", &self.home).env("SHELL", "/bin/zsh").env("BROWSER", "true");
        command.env("PATH", format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", programs.display()));
        command
    }

    fn calls(&self) -> PathBuf {
        self.folder.path().join("calls")
    }

    /// Hands the script to the shell, as `curl` does.
    fn install(&self, script: &str, variables: &[(&str, &str)]) -> Output {
        let mut command = self.command("/bin/sh");
        command.env("MINIATURIST_FROM", format!("file://{}/release", self.folder.path().display()));
        command.envs(variables.iter().copied());
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut shell = command.spawn().unwrap();
        shell.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
        shell.wait_with_output().unwrap()
    }

    fn program(&self) -> PathBuf {
        self.home.join(".local/bin/miniaturist")
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let entries = fs::read_dir(self.home.join(folder)).unwrap();
        entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
    }
}

#[test]
fn installs_updates_and_leaves_nothing_but_the_projects() {
    let person = Person::new();
    let profile = person.home.join(".zshrc");
    fs::write(&profile, "alias a=b\n").unwrap();
    for _ in 0..2 {
        let output = person.install(&person.script, &[]);
        assert!(output.status.success(), "{output:?}");
        assert!(text(&output.stdout).contains("Miniaturist 1.2.3 is in "), "{output:?}");
        assert_eq!(fs::read_to_string(&profile).unwrap(), format!("alias a=b\n\n{LINE}\n"));
    }
    let run = |line: &str| {
        let output = person.command("/bin/zsh").args(["-ic", line]).stdin(Stdio::null()).output().unwrap();
        assert!(output.status.success(), "{line}: {output:?}");
        text(&output.stdout).to_owned()
    };
    run("miniaturist connect claude && miniaturist connect codex && miniaturist new Luna");
    fs::write(person.home.join(".agents/skills/miniaturist/own.md"), "").unwrap();
    // Not the one of the engine.
    fs::write(person.home.join("Miniaturist/settings.json"), "own").unwrap();
    run("miniaturist full-control on");
    let support = person.home.join("Library/Application Support");
    let model = support.join("Miniaturist/model");
    fs::create_dir_all(&model).unwrap();
    fs::write(model.join("network.part"), "").unwrap();
    let engine = fs::read_to_string(person.home.join("Miniaturist/.engine.json")).unwrap();
    assert!(engine.contains("127.0.0.1"));

    let said = run("miniaturist uninstall");
    assert!(support.exists() && !support.join("Miniaturist").exists(), "10 GB don't stay behind");
    let projects = person.home.join("Miniaturist");
    assert_eq!(said, format!("Miniaturist is gone.\nYour projects are still in {}.\n", projects.display()));
    let mut left = person.names("Miniaturist");
    left.sort_unstable();
    assert_eq!(left, ["luna", "settings.json"]);
    assert_eq!(fs::read_to_string(projects.join("settings.json")).unwrap(), "own");
    assert_eq!(person.names(".agents/skills/miniaturist"), ["own.md"]);
    assert!(person.names(".local/bin").is_empty());
    assert_eq!(fs::read_to_string(&profile).unwrap(), "alias a=b\n");
    let calls = fs::read_to_string(person.calls()).unwrap();
    for removed in ["claude mcp remove miniaturist --scope user\n", "codex mcp remove miniaturist\n"] {
        assert!(calls.contains(removed), "{calls}");
    }
}

#[test]
fn somebody_who_only_looked_keeps_nothing() {
    let person = Person::new();
    assert!(person.install(&person.script, &[]).status.success());
    assert!(person.command(person.program()).arg("open").output().unwrap().status.success());
    until("the engine runs", || person.home.join("Miniaturist/.engine.json").exists());
    fs::write(person.home.join("Miniaturist/.DS_Store"), "").unwrap();
    // This one belongs to the person.
    let model = person.folder.path().join("model");
    fs::create_dir(&model).unwrap();
    let mut uninstall = person.command(person.program());
    let output = uninstall.arg("uninstall").env("MINIATURIST_MODEL", &model).output().unwrap();
    let stays = format!("The AI model is still in {}, the folder that you have chosen.", model.display());
    assert_eq!(text(&output.stdout), format!("Miniaturist is gone.\n{stays}\n"));
    assert_eq!(person.names(""), [".local"]);
}

#[test]
fn says_what_to_do_where_it_cannot_help() {
    let person = Person::new();
    let locked = person.home.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join(".zshrc"), "").unwrap();
    fs::set_permissions(locked.join(".zshrc"), fs::Permissions::from_mode(0o400)).unwrap();
    let elsewhere = person.home.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    let path = format!("/usr/bin:/bin:/usr/sbin:/sbin:{}/.local/bin", person.home.display());
    let own_line = format!("  {LINE}");
    for (variables, end) in [
        ([("ZDOTDIR", locked.to_str().unwrap())], &*own_line),
        ([("ZDOTDIR", "/nowhere")], &own_line),
        ([("SHELL", "/bin/bash")], &own_line),
        ([("SHELL", "/opt/homebrew/bin/fish")], "  fish_add_path ~/.local/bin"),
        ([("PATH", &path)], "Miniaturist 1.2.3 is in "),
        ([("ZDOTDIR", elsewhere.to_str().unwrap())], "From the next Terminal window on, "),
    ] {
        let output = person.install(&person.script, &variables);
        let said = text(&output.stdout);
        assert!(output.status.success() && !text(&output.stderr).contains("zshrc"), "{output:?}");
        assert!(said.lines().last().unwrap().starts_with(end), "{variables:?}: {output:?}");
    }
    assert!(!person.home.join(".zshrc").exists());
    assert_eq!(fs::read_to_string(elsewhere.join(".zshrc")).unwrap(), format!("\n{LINE}\n"));

    let mut uninstall = person.command(person.program());
    uninstall.arg("uninstall").env("ZDOTDIR", &elsewhere).env("KNOWS_IT", "1");
    let bin = person.program().parent().unwrap().to_owned();
    let calls = fs::read_to_string(person.calls()).unwrap_or_default();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o500)).unwrap();
    let output = uninstall.output().unwrap();
    let reason = format!("{} can't be deleted: Permission denied", person.program().display());
    assert!(!output.status.success() && text(&output.stderr).contains(&reason), "{output:?}");
    assert!(elsewhere.join(".zshrc").exists(), "nothing has changed");
    assert_eq!(fs::read_to_string(person.calls()).unwrap_or_default(), calls);

    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let output = uninstall.output().unwrap();
    assert!(!elsewhere.join(".zshrc").exists() && !person.program().exists());
    let left = "Take it out of this agent yourself: codex mcp remove miniaturist\n";
    assert!(text(&output.stdout).contains(left), "{output:?}");
}

#[test]
fn a_damaged_download_changes_nothing() {
    let person = Person::new();
    // A connection that breaks off leaves only the beginning of the script.
    let script = &person.script;
    let end = script.trim_end().len();
    for length in (0..end).step_by(100).chain([end - 1, end - "install".len()]) {
        person.install(&script[..length], &[]);
        assert!(person.names("").is_empty(), "after {length} characters");
    }
    fs::create_dir_all(person.program().parent().unwrap()).unwrap();
    fs::write(person.program(), "old").unwrap();
    let archive = person.folder.path().join("release/miniaturist-mac.tar.xz");
    fs::write(&archive, "damaged").unwrap();
    for reason in ["The download is damaged.", "The download failed."] {
        let output = person.install(script, &[]);
        assert_eq!(output.status.code(), Some(1));
        assert!(text(&output.stderr).ends_with(&format!("{reason} Nothing was changed.\n")), "{output:?}");
        let _ = fs::remove_file(&archive);
    }
    let bin = person.program().parent().unwrap().to_owned();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o500)).unwrap();
    let output = person.install(script, &[]);
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let reason = format!("Nothing can be written to {}. Nothing was changed.\n", bin.display());
    assert!(output.status.code() == Some(1) && text(&output.stderr).ends_with(&reason), "{output:?}");

    assert_eq!(fs::read_to_string(person.program()).unwrap(), "old");
    assert_eq!(
        (person.names(""), person.names(".local/bin")),
        (vec![".local".into()], vec!["miniaturist".into()])
    );
}
