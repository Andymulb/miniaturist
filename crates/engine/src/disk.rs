//! Writing files so that nothing gets lost or stays half done, even if the engine is killed or the power fails.

use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hasher},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// Writes a file so that either the old or the new one is there, whatever happens. Only the user can read it.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Two answers can write the same picture at the same time.
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let mut new = path.as_os_str().to_owned();
    new.push(format!(".{}.new", COUNT.fetch_add(1, Ordering::Relaxed)));
    let write = || {
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
        file.write_all(bytes)?;
        settle(&file)?;
        fs::rename(&new, path)
    };
    write().inspect_err(|_| {
        // If the disk is full, its room is needed.
        let _ = fs::remove_file(&new);
    })?;
    path.parent().into_iter().for_each(keep_names);
    Ok(())
}

/// Writes new files that belong together. If one of them can't be written, none stays.
pub(crate) fn write_new(paths: &[PathBuf], contents: &[Vec<u8>]) -> io::Result<()> {
    let mut begun = Vec::new();
    let mut files = paths.iter().zip(contents);
    let result = files.try_for_each(|(path, content)| {
        let mut file = File::create_new(path)?;
        begun.push(path);
        file.write_all(content)?;
        settle(&file)
    });
    result.inspect_err(|_| {
        for path in &begun {
            let _ = fs::remove_file(path);
        }
    })
}

/// A short text that is the same for the same contents. In the name of a file, it keeps other contents away from it.
pub(crate) fn fingerprint(contents: impl AsRef<[u8]>) -> String {
    let mut hasher = DefaultHasher::new();
    hasher.write(contents.as_ref());
    format!("{:016x}", hasher.finish())
}

/// Makes sure that the names in a folder are still the same after a power cut.
pub(crate) fn keep_names(folder: &Path) {
    // The files are written, even if this disk can't promise more.
    let _ = File::open(folder).and_then(|folder| settle(&folder));
}

/// Waits until a file is really on the disk. Network drives may refuse that, which is no fault of the file.
fn settle(file: &File) -> io::Result<()> {
    file.sync_all().or_else(|e| match e.kind() {
        io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput => Ok(()),
        _ => Err(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> =
            fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_file_that_fails_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        // A file can't take the place of a folder.
        fs::create_dir(folder.path().join("project.json")).unwrap();
        write_whole(&folder.path().join("project.json"), b"new").unwrap_err();
        assert_eq!(names(folder.path()), ["project.json"]);
    }

    #[test]
    fn new_files_come_together_or_not_at_all() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name| folder.path().join(name);
        fs::write(path("luna.stl"), "old").unwrap();
        let contents = [b"new".to_vec(), b"new".to_vec()];
        write_new(&[path("luna.3mf"), path("luna.stl")], &contents).unwrap_err();
        assert_eq!(names(folder.path()), ["luna.stl"]);
        assert_eq!(fs::read(path("luna.stl")).unwrap(), b"old");
        write_new(&[path("luna-2.3mf"), path("luna-2.stl")], &contents).unwrap();
        assert_eq!(names(folder.path()), ["luna-2.3mf", "luna-2.stl", "luna.stl"]);
    }
}
