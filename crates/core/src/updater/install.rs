//! Puts a downloaded and verified update in place.

use super::manifest::Package;
use semver::Version;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What the app has to do to finish the update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// The installer is running and starts the app again.
    Quit,
    /// The new app is in place.
    Restart(PathBuf),
}

/// Blocks. The old app stays usable if this fails.
pub fn install(package: Package, file: &[u8], version: &Version) -> Result<Next, String> {
    match package {
        Package::Nsis | Package::Msi => {
            let installer = save_installer(package, file, version)
                .map_err(|e| format!("Could not save the installer: {e}"))?;
            let system_root = std::env::var_os("SYSTEMROOT").unwrap_or_else(|| "C:\\Windows".into());
            let (program, arguments) = installer_command(package, &installer, Path::new(&system_root));
            start_installer(&program, &arguments)?;
            Ok(Next::Quit)
        }
        Package::App => {
            let program = std::env::current_exe().map_err(|e| e.to_string())?;
            let app = app_bundle(&program).ok_or("NeoDLP isn't running from an app bundle")?;
            replace_app(file, app, replace_as_admin)?;
            Ok(Next::Restart(app.into()))
        }
        Package::Deb | Package::Rpm => Err("On Linux, updates are installed by the package manager".into()),
    }
}

/// In a folder of its own: installers also load libraries from beside them.
fn save_installer(package: Package, file: &[u8], version: &Version) -> io::Result<PathBuf> {
    let ending = if package == Package::Msi { "msi" } else { "exe" };
    let dir = tempfile::Builder::new().prefix("neodlp-update-").tempdir()?.keep();
    let path = dir.join(format!("NeoDLP-{version}-installer.{ending}"));
    std::fs::write(&path, file)?;
    Ok(path)
}

/// Shows progress but asks nothing, and opens the app at the end. The same as Tauri's updater does.
fn installer_command(package: Package, installer: &Path, system_root: &Path) -> (PathBuf, OsString) {
    if package == Package::Msi {
        let mut arguments = OsString::from("/i \"");
        arguments.push(installer);
        arguments.push("\" /passive /promptrestart AUTOLAUNCHAPP=True");
        (system_root.join("System32").join("msiexec.exe"), arguments)
    } else {
        (installer.into(), "/P /UPDATE /R".into())
    }
}

#[cfg(windows)]
fn start_installer(program: &Path, arguments: &std::ffi::OsStr) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOW};
    let wide = |text: &std::ffi::OsStr| text.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (open, program, arguments) = (wide("open".as_ref()), wide(program.as_os_str()), wide(arguments));
    // SAFETY: the texts end with a zero and outlive the call; the others may be null.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            open.as_ptr(),
            program.as_ptr(),
            arguments.as_ptr(),
            std::ptr::null(),
            SW_SHOW,
        )
    };
    match result as isize {
        // SE_ERR_ACCESSDENIED: also when the user answers "No" to Windows.
        5 => Err("Windows didn't allow the installer to start".into()),
        code @ ..=32 => Err(format!("The installer could not be started (error {code})")),
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
fn start_installer(_: &Path, _: &std::ffi::OsStr) -> Result<(), String> {
    Err("This installer is for Windows".into())
}

/// `<X>.app` of `<X>.app/Contents/MacOS/<program>`.
fn app_bundle(program: &Path) -> Option<&Path> {
    let app = program.parent()?.parent()?.parent()?;
    (app.extension()? == "app" && program.starts_with(app.join("Contents/MacOS"))).then_some(app)
}

/// `as_admin` gets the new app, the place of the old one and where to move that, if the user isn't
/// allowed to replace it.
fn replace_app(
    archive: &[u8],
    app: &Path,
    as_admin: impl FnOnce(&Path, &Path, &Path) -> Result<(), String>,
) -> Result<(), String> {
    let error = |e: io::Error| format!("Could not replace the app: {e}");
    // Beside the app, as files can only be moved within a disk. An administrator can do more.
    let mut names = tempfile::Builder::new();
    names.prefix(".neodlp-update-");
    let beside = app.parent().and_then(|parent| names.tempdir_in(parent).ok());
    let allowed = beside.is_some();
    let dir = match beside {
        Some(dir) => dir,
        None => names.tempdir().map_err(error)?,
    };
    let new = unpack(archive, &dir.path().join("new")).map_err(|e| format!("Could not unpack the update: {e}"))?;
    let old = dir.path().join("old.app");
    let moved = if allowed { swap(&new, app, &old) } else { Err(io::ErrorKind::PermissionDenied.into()) };
    match moved {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => as_admin(&new, app, &old)?,
        moved => moved.map_err(error)?,
    }
    // Makes the Finder notice the new version and icon.
    let _ = Command::new("touch").arg(app).status();
    Ok(())
}

/// Returns the app that was in the archive.
fn unpack(archive: &[u8], dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir(dir)?;
    tar::Archive::new(flate2::read::GzDecoder::new(archive)).unpack(dir)?;
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ending| ending == "app") && path.join("Contents/MacOS").is_dir() {
            return Ok(path);
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "there is no app in it"))
}

/// Puts the old app back if the new one can't be moved.
fn swap(new: &Path, app: &Path, old: &Path) -> io::Result<()> {
    std::fs::rename(app, old)?;
    std::fs::rename(new, app).inspect_err(|_| {
        if let Err(e) = std::fs::rename(old, app) {
            log::error!("Could not put {} back: {e}", app.display());
        }
    })
}

/// macOS asks for the password.
fn replace_as_admin(new: &Path, app: &Path, old: &Path) -> Result<(), String> {
    const SCRIPT: &str = r#"on run {new, app, old}
set {new, app, old} to {quoted form of new, quoted form of app, quoted form of old}
do shell script "mv -f " & app & " " & old & " && { mv -f " & new & " " & app & " || { mv -f " & old & " " & app & "; exit 1; }; } && rm -rf " & old with administrator privileges
end run"#;
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", SCRIPT])
        .args([new, app, old])
        .output()
        .map_err(|e| format!("Could not ask for permission to replace the app: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("Could not replace the app: {}", String::from_utf8_lossy(&output.stderr).trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installers_run_without_questions() {
        let root = Path::new("root");
        let (program, arguments) = installer_command(Package::Nsis, Path::new("a b/x.exe"), root);
        assert_eq!((program.as_path(), arguments.to_str()), (Path::new("a b/x.exe"), Some("/P /UPDATE /R")));
        let (program, arguments) = installer_command(Package::Msi, Path::new("a b/x.msi"), root);
        assert_eq!(program, root.join("System32").join("msiexec.exe"));
        assert_eq!(arguments, "/i \"a b/x.msi\" /passive /promptrestart AUTOLAUNCHAPP=True");
    }

    #[test]
    fn the_installer_is_saved_alone() {
        let version = Version::new(1, 2, 3);
        let path = save_installer(Package::Msi, b"file", &version).unwrap();
        assert_eq!(path.file_name().unwrap(), "NeoDLP-1.2.3-installer.msi");
        assert_eq!(std::fs::read(&path).unwrap(), b"file");
        let dir = path.parent().unwrap();
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_app_is_found_from_its_program() {
        let bundle = |program| app_bundle(Path::new(program)).and_then(Path::to_str);
        assert_eq!(bundle("/Applications/NeoDLP.app/Contents/MacOS/neodlp"), Some("/Applications/NeoDLP.app"));
        assert_eq!(bundle("/home/me/target/debug/neodlp"), None);
        assert_eq!(bundle("/x.app/bin/debug/neodlp"), None);
        assert_eq!(bundle("neodlp"), None);
    }

    #[cfg(unix)]
    mod app {
        use super::*;
        use std::cell::Cell;
        use std::os::unix::fs::PermissionsExt;

        const PROGRAM: &str = "Contents/MacOS/neodlp";

        fn make_app(app: &Path, content: &str) {
            std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            std::fs::write(app.join(PROGRAM), content).unwrap();
            std::fs::set_permissions(app.join(PROGRAM), std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn archive(dir: &Path) -> Vec<u8> {
            make_app(&dir.join("NeoDLP.app"), "new");
            let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), Default::default()));
            tar.append_dir_all("NeoDLP.app", dir.join("NeoDLP.app")).unwrap();
            tar.into_inner().unwrap().finish().unwrap()
        }

        fn never(_: &Path, _: &Path, _: &Path) -> Result<(), String> {
            panic!("no administrator is needed")
        }

        #[test]
        fn the_app_is_replaced_under_its_own_name() {
            let (built, applications) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let app = applications.path().join("Neo Renamed.app");
            make_app(&app, "old");
            std::fs::write(app.join("Contents/gone"), "").unwrap();
            replace_app(&archive(built.path()), &app, never).unwrap();
            assert_eq!(std::fs::read_to_string(app.join(PROGRAM)).unwrap(), "new");
            assert_eq!(std::fs::metadata(app.join(PROGRAM)).unwrap().permissions().mode() & 0o777, 0o755);
            assert!(!app.join("Contents/gone").exists());
            assert_eq!(std::fs::read_dir(applications.path()).unwrap().count(), 1, "nothing is left behind");
        }

        #[test]
        fn a_broken_archive_changes_nothing() {
            let (built, applications) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let app = applications.path().join("NeoDLP.app");
            make_app(&app, "old");
            let archive = archive(built.path());
            for broken in [&archive[..archive.len() / 2], b"nonsense", b""] {
                assert!(replace_app(broken, &app, never).is_err());
            }
            assert_eq!(std::fs::read_to_string(app.join(PROGRAM)).unwrap(), "old");
            assert_eq!(std::fs::read_dir(applications.path()).unwrap().count(), 1);
        }

        #[test]
        fn the_old_app_comes_back_if_the_new_one_cannot_be_moved() {
            let dir = tempfile::tempdir().unwrap();
            let app = dir.path().join("NeoDLP.app");
            make_app(&app, "old");
            assert!(swap(&dir.path().join("missing.app"), &app, &dir.path().join("old.app")).is_err());
            assert_eq!(std::fs::read_to_string(app.join(PROGRAM)).unwrap(), "old");
        }

        #[test]
        fn an_administrator_is_asked_when_the_folder_is_protected() {
            let (built, applications) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let app = applications.path().join("NeoDLP.app");
            make_app(&app, "old");
            let archive = archive(built.path());
            let protect = |mode| {
                std::fs::set_permissions(applications.path(), std::fs::Permissions::from_mode(mode)).unwrap()
            };
            protect(0o555);
            let asked = Cell::new(false);
            let result = replace_app(&archive, &app, |new, place, _| {
                asked.set(true);
                assert_eq!(std::fs::read_to_string(new.join(PROGRAM)).unwrap(), "new");
                assert_eq!(place, app);
                Err("declined".into())
            });
            protect(0o755);
            assert!(asked.get());
            assert_eq!(result, Err("declined".into()));
            assert_eq!(std::fs::read_to_string(app.join(PROGRAM)).unwrap(), "old");
        }
    }
}
