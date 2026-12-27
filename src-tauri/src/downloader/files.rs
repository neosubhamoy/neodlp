//! Moving unfinished downloads out of the folder that earlier versions used.

use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};

/// Where unfinished downloads were on Linux before 0.4.6. `/tmp` is often in memory and too small.
pub fn old_partial_dir() -> PathBuf {
    std::env::temp_dir().join("com.neosubhamoy.neodlp").join("downloads")
}

/// Moves unfinished files to where they are now kept, so that paused downloads go on from them, and
/// returns how many there were. Those that are there already are left alone, as are links.
pub fn move_partial(old: &Path, new: &Path) -> Result<usize> {
    let entries = match std::fs::read_dir(old) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(0),
        entries => entries?,
    };
    let (mut moved, mut result) = (0, Ok(()));
    for entry in entries {
        let entry = entry?;
        let (from, to, kind) = (entry.path(), new.join(entry.file_name()), entry.file_type()?);
        let done = if kind.is_dir() {
            move_partial(&from, &to)
        } else if kind.is_file() && !to.exists() {
            move_file(&from, &to).map(|()| 1)
        } else {
            Ok(0)
        };
        // One that fails doesn't keep the others from moving.
        match done {
            Ok(count) => moved += count,
            Err(e) => result = Err(e),
        }
    }
    // Only works if it is empty.
    let _ = std::fs::remove_dir(old);
    result.map(|()| moved)
}

fn move_file(from: &Path, to: &Path) -> Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    // It is on another disk. Half a copy must not look like the file.
    let mut name = to.file_name().unwrap_or_default().to_os_string();
    name.push(".moving");
    let copy = to.with_file_name(name);
    let copied = std::fs::copy(from, &copy).and_then(|_| std::fs::rename(&copy, to));
    if copied.is_err() {
        let _ = std::fs::remove_file(&copy);
    }
    copied?;
    std::fs::remove_file(from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn partial_files_move_to_the_new_folder() {
        let root = tempfile::tempdir().unwrap();
        let (old, new) = (root.path().join("app/downloads"), root.path().join("NeoDLP/.tempdownloads"));
        assert_eq!(move_partial(&old, &new).unwrap(), 0);
        assert!(!new.exists(), "there was nothing to move");
        fs::create_dir_all(old.join("List[01ID]")).unwrap();
        fs::create_dir_all(new.join("List[01ID]")).unwrap();
        for file in ["a.mp4.part", "b.mp4.part", "List[01ID]/c.f137.mp4.part"] {
            fs::write(old.join(file), "old").unwrap();
        }
        fs::write(new.join("b.mp4.part"), "newer").unwrap();
        assert_eq!(move_partial(&old, &new).unwrap(), 2);
        let read = |file: &str| fs::read_to_string(new.join(file)).unwrap();
        assert_eq!((read("a.mp4.part"), read("List[01ID]/c.f137.mp4.part")), ("old".into(), "old".into()));
        assert_eq!(read("b.mp4.part"), "newer");
        assert!(old.join("b.mp4.part").exists() && !old.join("a.mp4.part").exists());
        fs::remove_file(old.join("b.mp4.part")).unwrap();
        assert_eq!(move_partial(&old, &new).unwrap(), 0);
        assert!(!old.exists(), "an empty folder isn't left behind");
    }

    /// `/tmp` is usually another file system than the user's files.
    #[cfg(target_os = "linux")]
    #[test]
    fn partial_files_move_to_another_disk() {
        use std::os::unix::fs::MetadataExt;
        let (Ok(memory), Ok(disk)) = (tempfile::tempdir_in("/dev/shm"), tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")))
        else {
            return;
        };
        let device = |dir: &tempfile::TempDir| dir.path().metadata().unwrap().dev();
        assert_ne!(device(&memory), device(&disk));
        let (old, new) = (memory.path().join("downloads"), disk.path().join("new"));
        fs::create_dir(&old).unwrap();
        fs::write(old.join("a.part"), "abc").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", old.join("link")).unwrap();
        assert_eq!(move_partial(&old, &new).unwrap(), 1);
        assert_eq!(fs::read_to_string(new.join("a.part")).unwrap(), "abc");
        assert_eq!(fs::read_dir(&new).unwrap().count(), 1, "no link and nothing half copied");
        assert!(!old.join("a.part").exists());
    }
}
