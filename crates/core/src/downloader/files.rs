//! Deleting what was downloaded.

use super::repo::DownloadState;
use crate::logic::library::is_several;
use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
enum Target {
    File(PathBuf),
    Folder(PathBuf),
}

/// Several videos of a playlist share a folder (see `args.rs`), of which only the last file is
/// known. A custom command may have put them elsewhere, even among the user's other files, so then
/// the folder has to carry this download's id.
fn target(download: &DownloadState) -> Option<Target> {
    let row = &download.record;
    let file = Path::new(row.filepath.as_deref().filter(|path| !path.is_empty())?);
    let folder = file.parent().filter(|folder| folder.file_name().is_some());
    if let Some(folder) = folder.filter(|_| is_several(download)) {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let custom = row.custom_command.as_deref().is_some_and(|command| !command.is_empty());
        if !custom || name.ends_with(&format!("[{}]", row.download_id)) {
            return Some(Target::Folder(folder.into()));
        }
    }
    Some(Target::File(file.into()))
}

/// Files that are already gone are fine.
pub fn delete(download: &DownloadState) -> Result<()> {
    let result = match target(download) {
        Some(Target::Folder(folder)) => std::fs::remove_dir_all(folder),
        Some(Target::File(file)) => std::fs::remove_file(file),
        None => Ok(()),
    };
    match result {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Empties the app's own folder for unfinished files and returns how many things were in it.
pub fn clean(temp_dir: &Path) -> Result<usize> {
    let entries = match std::fs::read_dir(temp_dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(0),
        entries => entries?,
    };
    let mut removed = 0;
    for entry in entries {
        let entry = entry?;
        // Doesn't follow links, so those are removed like files.
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
        removed += 1;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn cleaning_empties_the_folder_but_keeps_it() {
        let root = tempfile::tempdir().unwrap();
        let temp = root.path().join("downloads");
        assert_eq!(clean(&temp).unwrap(), 0, "nothing was downloaded yet");
        fs::create_dir_all(temp.join("List[01ID]")).unwrap();
        for file in ["a.mp4.part", "List[01ID]/b.f137.mp4.part"] {
            fs::write(temp.join(file), "").unwrap();
        }
        fs::write(root.path().join("mine.txt"), "").unwrap();
        assert_eq!(clean(&temp).unwrap(), 2);
        assert!(temp.exists() && fs::read_dir(&temp).unwrap().next().is_none());
        assert_eq!(clean(&temp).unwrap(), 0);
        assert!(root.path().join("mine.txt").exists());
    }

    /// Someone may have moved it to a bigger disk.
    #[cfg(unix)]
    #[test]
    fn cleaning_removes_links_but_not_what_they_point_to() {
        let root = tempfile::tempdir().unwrap();
        let (temp, videos) = (root.path().join("downloads"), root.path().join("videos"));
        for folder in [&temp, &videos] {
            fs::create_dir(folder).unwrap();
        }
        fs::write(videos.join("mine.mp4"), "").unwrap();
        std::os::unix::fs::symlink(&videos, temp.join("link")).unwrap();
        assert_eq!(clean(&temp).unwrap(), 1);
        assert!(videos.join("mine.mp4").exists());
    }

    fn download(file: &Path, indices: Option<&str>, command: Option<&str>) -> DownloadState {
        let mut download = DownloadState::default();
        let row = &mut download.record;
        row.download_id = "01ID".into();
        row.filepath = Some(file.to_string_lossy().into_owned());
        row.playlist_id = indices.map(|_| "p".into());
        row.playlist_indices = indices.map(Into::into);
        row.custom_command = command.map(Into::into);
        download
    }

    /// A download folder with a file of the user, one download next to it and one in `folder`.
    fn files(folder: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("mine.txt"), "").unwrap();
        let (single, nested) = (root.path().join("a.mp4"), root.path().join(folder).join("b.mp4"));
        fs::create_dir(nested.parent().unwrap()).unwrap();
        for file in [&single, &nested, &nested.with_file_name("c.mp4")] {
            fs::write(file, "").unwrap();
        }
        (root, single, nested)
    }

    #[test]
    fn a_video_loses_only_its_file() {
        let (root, single, nested) = files("List");
        delete(&download(&single, None, None)).unwrap();
        delete(&download(&nested, Some("7"), None)).unwrap();
        assert!(!single.exists() && !nested.exists());
        assert!(nested.with_file_name("c.mp4").exists() && root.path().join("mine.txt").exists());
    }

    #[test]
    fn several_videos_lose_their_folder() {
        let (root, single, nested) = files("List");
        delete(&download(&nested, Some("1,2"), None)).unwrap();
        assert!(!nested.parent().unwrap().exists());
        assert!(single.exists() && root.path().join("mine.txt").exists());
    }

    #[test]
    fn a_folder_chosen_by_a_custom_command_is_kept() {
        let (root, single, nested) = files("List [01ID]");
        // Without this, everything in the download folder would be gone.
        delete(&download(&single, Some("1,2"), Some("-o %(title)s.%(ext)s"))).unwrap();
        assert!(!single.exists() && nested.exists() && root.path().join("mine.txt").exists());
        // This one is ours after all.
        let nested_download = download(&nested, Some("1,2"), Some("--geo-bypass"));
        assert_eq!(target(&nested_download), Some(Target::Folder(nested.parent().unwrap().into())));
    }

    #[test]
    fn missing_files_are_no_problem_but_other_errors_are_reported() {
        let (root, single, _) = files("List");
        delete(&DownloadState::default()).unwrap();
        fs::remove_file(&single).unwrap();
        delete(&download(&single, None, None)).unwrap();
        // A folder where a file is expected.
        assert!(delete(&download(&root.path().join("List"), None, None)).is_err());
    }

    #[test]
    fn the_root_is_never_a_download_folder() {
        let file = Path::new("/b.mp4");
        assert_eq!(target(&download(file, Some("1,2"), None)), Some(Target::File(file.into())));
    }
}
