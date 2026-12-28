//! Only one NeoDLP runs at a time: a second launch brings the first one's window up and ends. One
//! with `--hidden` leaves the window as it is.

use std::io;

/// Held while this is the running app.
pub enum Launch {
    First(#[allow(dead_code)] Option<Guard>),
    /// Another instance is running and was asked to show itself.
    Second,
}

pub const HIDDEN: &str = "--hidden";

pub fn is_hidden() -> bool {
    std::env::args().any(|arg| arg == HIDDEN)
}

/// `on_second_launch` runs on a thread of its own each time the user launches the app again.
pub fn claim(on_second_launch: impl Fn() + Send + Sync + 'static) -> Launch {
    match platform::acquire(on_second_launch) {
        Ok(Some(guard)) => Launch::First(Some(guard)),
        Ok(None) => Launch::Second,
        Err(e) => {
            log::warn!("Can't tell whether NeoDLP is already running, starting anyway: {e}");
            Launch::First(None)
        }
    }
}

#[cfg(target_os = "linux")]
use dbus as platform;
#[cfg(target_os = "linux")]
pub use dbus::Guard;
#[cfg(not(target_os = "linux"))]
pub use socket::Guard;

/// Windows and macOS.
#[cfg(not(target_os = "linux"))]
mod platform {
    use super::*;

    pub fn acquire(on_second_launch: impl Fn() + Send + 'static) -> io::Result<Option<Guard>> {
        // Other users of this computer have their own NeoDLP. On macOS their folders differ already.
        let user = if cfg!(windows) {
            std::env::var("USERNAME").unwrap_or_default()
        } else {
            String::new()
        };
        super::socket::acquire(
            &format!("{}{user}", neodlp_core::paths::APP_ID),
            is_hidden(),
            on_second_launch,
        )
    }
}

/// Linux: a name on the session bus, which also works between a Flatpak and itself. The names and
/// the method are those of version 0.4.5, so either version notices the other.
#[cfg(target_os = "linux")]
mod dbus {
    use super::io;
    use zbus::blocking::Connection;
    use zbus::blocking::connection::Builder;

    const NAME: &str = "com.neosubhamoy.neodlp.SingleInstance";
    const PATH: &str = "/com/neosubhamoy/neodlp/SingleInstance";

    pub struct Guard {
        _connection: Connection,
    }

    struct Instance<F>(F);

    #[zbus::interface(name = "org.SingleInstance.DBus")]
    impl<F: Fn() + Send + Sync + 'static> Instance<F> {
        fn execute_callback(&self, argv: Vec<String>, _cwd: String) {
            if !argv.iter().any(|arg| arg == super::HIDDEN) {
                (self.0)();
            }
        }
    }

    pub fn acquire(
        on_second_launch: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Option<Guard>> {
        match claim_name(on_second_launch) {
            Ok(connection) => Ok(Some(Guard {
                _connection: connection,
            })),
            Err(zbus::Error::NameTaken) => {
                let argv: Vec<String> = std::env::args_os()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect();
                let cwd = std::env::current_dir()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                Connection::session()
                    .and_then(|bus| {
                        let interface = Some("org.SingleInstance.DBus");
                        bus.call_method(
                            Some(NAME),
                            PATH,
                            interface,
                            "ExecuteCallback",
                            &(argv, cwd),
                        )
                    })
                    // It is running either way; a second one could damage its downloads.
                    .map_or_else(
                        |e| log::warn!("The running NeoDLP doesn't answer: {e}"),
                        drop,
                    );
                Ok(None)
            }
            Err(e) => Err(io::Error::other(e)),
        }
    }

    fn claim_name(on_second_launch: impl Fn() + Send + Sync + 'static) -> zbus::Result<Connection> {
        Builder::session()?
            .serve_at(PATH, Instance(on_second_launch))?
            .name(NAME)?
            .replace_existing_names(false)
            .allow_name_replacements(false)
            .build()
    }
}

/// A local socket (a named pipe on Windows). The message is one byte: whether to show the window.
#[cfg(any(test, not(target_os = "linux")))]
mod socket {
    use super::io;
    use interprocess::local_socket::{ListenerOptions, Name, prelude::*};
    use std::io::{Read, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::Duration;

    const SHOW: u8 = b's';
    const STAY: u8 = b'h';

    pub struct Guard {
        name: String,
        closing: Arc<AtomicBool>,
        listener: Option<JoinHandle<()>>,
    }

    /// `None` when another process holds `name`; that one has then been woken.
    pub fn acquire(
        name: &str,
        hidden: bool,
        on_wake: impl Fn() + Send + 'static,
    ) -> io::Result<Option<Guard>> {
        if wake(name, hidden) {
            return Ok(None);
        }
        let listener = match ListenerOptions::new()
            .name(address(name)?)
            .try_overwrite(true)
            .create_sync()
        {
            Ok(listener) => listener,
            // Launched twice at the same moment, and the other one was faster.
            Err(_) if wake(name, hidden) => return Ok(None),
            Err(e) => return Err(e),
        };
        let closing = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("single-instance".into())
            .spawn({
                let closing = closing.clone();
                move || {
                    for connection in listener.incoming() {
                        if closing.load(Ordering::Acquire) {
                            break;
                        }
                        match connection {
                            Ok(mut connection) => {
                                let mut message = [SHOW];
                                let _ = connection.read(&mut message);
                                if message == [SHOW] {
                                    on_wake();
                                }
                            }
                            // Don't spin if it keeps failing.
                            Err(_) => std::thread::sleep(Duration::from_millis(100)),
                        }
                    }
                }
            })?;
        Ok(Some(Guard {
            name: name.into(),
            closing,
            listener: Some(thread),
        }))
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            self.closing.store(true, Ordering::Release);
            // Ends the wait for the next connection.
            if wake(&self.name, true)
                && let Some(listener) = self.listener.take()
            {
                let _ = listener.join();
            }
        }
    }

    /// Whether somebody was there.
    fn wake(name: &str, hidden: bool) -> bool {
        // Windows only lets the program the user just started bring a window to the front, unless
        // that program passes the right on.
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
            AllowSetForegroundWindow(ASFW_ANY);
        }
        let Ok(mut connection) = address(name).and_then(LocalSocketStream::connect) else {
            return false;
        };
        let _ = connection.write_all(&[if hidden { STAY } else { SHOW }]);
        // Ends when the other side hangs up. Leaving earlier could look like nobody came.
        let _ = connection.read(&mut [0]);
        true
    }

    #[cfg(windows)]
    fn address(name: &str) -> io::Result<Name<'static>> {
        name.to_string()
            .to_ns_name::<interprocess::local_socket::GenericNamespaced>()
    }

    #[cfg(unix)]
    fn address(name: &str) -> io::Result<Name<'static>> {
        path(name).to_fs_name::<interprocess::local_socket::GenericFilePath>()
    }

    /// macOS gives every user an own temporary folder.
    #[cfg(unix)]
    pub fn path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("{name}.sock"))
    }
}

#[cfg(test)]
mod tests {
    use super::socket::*;
    use futures::StreamExt;
    use futures::channel::mpsc::unbounded;
    use futures::executor::block_on;

    fn unique(name: &str) -> String {
        format!("neodlp-test-{name}-{}", std::process::id())
    }

    #[test]
    fn a_second_launch_wakes_the_first() {
        let name = unique("wake");
        let (sender, mut woken) = unbounded();
        let first = acquire(&name, false, move || drop(sender.unbounded_send(()))).unwrap();
        assert!(first.is_some());
        for _ in 0..3 {
            assert!(
                acquire(&name, false, || {}).unwrap().is_none(),
                "somebody else is running"
            );
            assert_eq!(block_on(woken.next()), Some(()));
        }
    }

    /// The browser extension starts the app in the background, whether or not it is running.
    #[test]
    fn a_hidden_launch_does_not_wake_the_first() {
        let name = unique("hidden");
        let (sender, mut woken) = unbounded();
        let first = acquire(&name, false, move || drop(sender.unbounded_send(()))).unwrap();
        assert!(first.is_some());
        assert!(acquire(&name, true, || {}).unwrap().is_none());
        drop(first);
        assert_eq!(block_on(woken.next()), None);
    }

    #[test]
    fn the_place_is_free_again_after_quitting() {
        let name = unique("again");
        drop(acquire(&name, false, || {}).unwrap().unwrap());
        assert!(acquire(&name, false, || {}).unwrap().is_some());
    }

    /// A crash leaves the socket file behind on macOS.
    #[cfg(unix)]
    #[test]
    fn a_leftover_from_a_crash_is_replaced() {
        let name = unique("crash");
        std::fs::remove_file(path(&name)).ok();
        drop(std::os::unix::net::UnixListener::bind(path(&name)).unwrap());
        assert!(path(&name).exists());
        assert!(acquire(&name, false, || {}).unwrap().is_some());
    }
}
