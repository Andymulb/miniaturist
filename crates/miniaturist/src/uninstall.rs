//! Takes back what `scripts/install.sh` and `miniaturist connect` have done. Only the projects stay.

use std::{env, error::Error, fs, io, path::Path, process::Command};

use miniaturist_engine::{Client, remove_ai_model};

use crate::{LAST_PROJECT, agents, folder_in, terminal::print};

/// What the installer adds to the settings of zsh, below an empty line, so that Terminal finds the program.
const LINE: &str = "export PATH=\"$HOME/.local/bin:$PATH\" # for Miniaturist\n";

/// Removes the program and everything that it has left on this computer, except for the projects in `home`.
pub fn uninstall(engine: &Client, home: &Path) -> Result<(), Box<dyn Error>> {
    let person = env::home_dir().ok_or("your home folder can't be found")?;
    let program = env::current_exe()?;
    // First: if that fails, everything is still as it was. And without it, no agent starts another engine.
    delete(&program).map_err(|e| format!("{} can't be deleted: {e}", program.display()))?;
    for agent in agents::disconnect(&person) {
        print(&format!("Take it out of this agent yourself: {agent} mcp remove miniaturist"))?;
    }
    let profile = folder_in("ZDOTDIR").unwrap_or(person).join(".zshrc");
    if clean(&profile).is_err() {
        print(&format!("Take this line out of {} yourself: {}", profile.display(), LINE.trim_end()))?;
    }
    engine.clear()?;
    let ai_model = remove_ai_model();
    let _ = fs::remove_file(home.join(LAST_PROJECT));
    // The Finder leaves it wherever somebody has looked.
    let _ = fs::remove_file(home.join(".DS_Store"));
    // This only works if the folder is empty.
    let _ = fs::remove_dir(home);
    print("Miniaturist is gone.")?;
    if home.exists() {
        print(&format!("Your projects are still in {}.", home.display()))?;
    }
    if let Some(folder) = ai_model.filter(|folder| folder.exists()) {
        print(&format!("The AI model is still in {}, the folder that you have chosen.", folder.display()))?;
    }
    Ok(())
}

fn clean(profile: &Path) -> io::Result<()> {
    let bytes = match fs::read(profile) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        read => read?,
    };
    if !String::from_utf8_lossy(&bytes).contains(LINE) {
        return Ok(());
    }
    match without_line(&String::from_utf8(bytes).map_err(io::Error::other)?) {
        // The installer has made it. Behind a link, the file belongs to somebody else.
        rest if rest.trim().is_empty() && !profile.is_symlink() => fs::remove_file(profile),
        rest => fs::write(profile, rest),
    }
}

fn without_line(profile: &str) -> String {
    profile.replace(&format!("\n\n{LINE}"), "\n").replace(LINE, "")
}

/// Cargo keeps a list of the programs that it has installed. So it has to delete those itself.
fn delete(program: &Path) -> io::Result<()> {
    let root = program.ancestors().nth(2).filter(|root| root.join(".crates.toml").exists());
    if let Some(root) = root {
        let _ = Command::new("cargo").args(["uninstall", "miniaturist", "--root"]).arg(root).output();
    }
    fs::remove_file(program).or_else(|e| match e.kind() {
        io::ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_of_the_profile_stays_as_it_was() {
        let line = "export PATH=\"$HOME/.local/bin:$PATH\" # for Miniaturist";
        for (before, after) in [
            (format!("alias a=b\n\n{line}\n"), "alias a=b\n"),
            (format!("alias a=b\n\n\n{line}\nalias c=d\n"), "alias a=b\n\nalias c=d\n"),
            // The file didn't end with a new line, and something else came after.
            (format!("alias a=b\n{line}\nalias c=d\n"), "alias a=b\nalias c=d\n"),
            (format!("\n{line}\n"), "\n"),
            ("export PATH=\"$HOME/.local/bin:$PATH\"\n".into(), "export PATH=\"$HOME/.local/bin:$PATH\"\n"),
        ] {
            assert_eq!(without_line(&before), after);
        }
    }

    #[test]
    fn a_profile_that_is_a_link_or_has_other_letters() {
        let folder = tempfile::tempdir().unwrap();
        let [profile, target] = [".zshrc", "dotfiles"].map(|name| folder.path().join(name));
        clean(&profile).unwrap();
        fs::write(&target, format!("\n{LINE}")).unwrap();
        std::os::unix::fs::symlink(&target, &profile).unwrap();
        clean(&profile).unwrap();
        assert!(profile.is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "\n");

        // An ü as old programs wrote it. Nothing gets lost, and the person hears of the line.
        let old = [b"# f\xfcr mich\n", LINE.as_bytes()].concat();
        fs::write(&target, &old).unwrap();
        assert!(clean(&profile).is_err());
        assert_eq!(fs::read(&target).unwrap(), old);
        fs::write(&target, b"# f\xfcr mich\n").unwrap();
        clean(&profile).unwrap();
    }
}
