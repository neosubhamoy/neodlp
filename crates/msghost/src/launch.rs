//! Starting NeoDLP in the background when the browser needs it.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The app belonging to this program: beside it, or on macOS the bundle it is in.
pub fn find_app(own_path: &Path) -> Option<PathBuf> {
    let folder = own_path.parent()?;
    let app = if cfg!(target_os = "macos") {
        folder.ancestors().find(|path| path.extension().is_some_and(|extension| extension == "app"))?.to_path_buf()
    } else {
        folder.join(format!("neodlp{}", std::env::consts::EXE_SUFFIX))
    };
    app.exists().then_some(app)
}

fn command(app: &Path) -> Command {
    if cfg!(target_os = "macos") {
        // Hidden and without taking the focus from the browser.
        let mut command = Command::new("/usr/bin/open");
        command.arg("-gj").arg("-a").arg(app).args(["--args", "--hidden"]);
        command
    } else {
        let mut command = Command::new(app);
        command.arg("--hidden");
        command
    }
}

/// The app has to outlive this program and the browser.
pub fn start(app: &Path) -> io::Result<()> {
    let prepare = |flags: u32| {
        let mut command = command(app);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let _ = flags;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(flags);
        }
        command.spawn().map(drop)
    };
    const DETACHED: u32 = 0x0000_0008 | 0x0000_0200; // DETACHED_PROCESS, CREATE_NEW_PROCESS_GROUP
    const OUTSIDE_THE_JOB: u32 = 0x0100_0000; // CREATE_BREAKAWAY_FROM_JOB
    // Browsers on Windows end everything in this program's job with it, but may not allow leaving it.
    prepare(DETACHED | OUTSIDE_THE_JOB).or_else(|_| prepare(DETACHED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_is_found_where_the_packages_put_it() {
        let root = std::env::temp_dir().join(format!("neodlp-msghost-{}", std::process::id()));
        let (own, app) = if cfg!(target_os = "macos") {
            (root.join("NeoDLP.app/Contents/Resources/neodlp-msghost"), root.join("NeoDLP.app"))
        } else {
            (root.join("neodlp-msghost"), root.join(format!("neodlp{}", std::env::consts::EXE_SUFFIX)))
        };
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        if !cfg!(target_os = "macos") {
            assert_eq!(find_app(&own), None, "only this program is there");
            std::fs::write(&app, "").unwrap();
        }
        assert_eq!(find_app(&own), Some(app));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn it_starts_without_a_window() {
        let command = command(Path::new("/x/neodlp"));
        assert_eq!(command.get_args().last().unwrap(), "--hidden");
    }
}
