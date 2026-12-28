//! Bringing the window to the front when something outside of it asks for that, such as the browser.
//!
//! On Wayland an app may only do so right after a click or key press of its own. KWin, KDE's window
//! manager, lets KRunner switch between windows, and the app uses the same way for its own window.
//! Other desktops only tell the user that the window wants attention.

/// Doesn't wait for it. Does nothing where there is no KWin.
pub fn raise() {
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| {
        if let Err(e) = kwin::raise(std::process::id()) {
            log::info!("KWin can't bring the window to the front: {e}");
        }
    });
}

#[cfg(target_os = "linux")]
mod kwin {
    use neodlp_core::paths::APP_NAME;
    use std::collections::HashMap;
    use zbus::blocking::Connection;
    use zbus::zvariant::{OwnedValue, Value};

    /// The id, text, icon, kind, relevance and more of a window. The kind has a sign in some
    /// versions.
    type Match<Kind> = (
        String,
        String,
        String,
        Kind,
        f64,
        HashMap<String, OwnedValue>,
    );

    pub fn raise(process: u32) -> zbus::Result<()> {
        let bus = Connection::session()?;
        let runner = |method: &str, arguments: (&str, &str)| {
            let (to, path) = (Some("org.kde.KWin"), "/WindowsRunner");
            let interface = Some("org.kde.krunner1");
            match method {
                "Match" => bus.call_method(to, path, interface, method, &(arguments.0,)),
                _ => bus.call_method(to, path, interface, method, &arguments),
            }
        };
        let found = runner("Match", (APP_NAME, ""))?.body();
        let ids: Vec<String> = match found.deserialize::<Vec<Match<i32>>>() {
            Ok(windows) => windows.into_iter().map(|window| window.0).collect(),
            Err(_) => {
                let windows: Vec<Match<u32>> = found.deserialize()?;
                windows.into_iter().map(|window| window.0).collect()
            }
        };
        for id in ids {
            // Others can have the name in their title, e.g. a browser that shows the website.
            let Some(window) = window_of(&id) else {
                continue;
            };
            let (to, interface) = (Some("org.kde.KWin"), Some("org.kde.KWin"));
            let info = bus.call_method(to, "/KWin", interface, "getWindowInfo", &(window,))?;
            let info: HashMap<String, OwnedValue> = info.body().deserialize()?;
            if info.get("pid").is_some_and(|pid| is_process(pid, process)) {
                runner("Run", (&id, ""))?;
                return Ok(());
            }
        }
        Err(zbus::Error::Failure("it doesn't list the window".into()))
    }

    /// What KWin calls the window, from the id of a match: the action, `_` and the window.
    pub(super) fn window_of(id: &str) -> Option<&str> {
        id.split_once('_').map(|(_, window)| window)
    }

    pub(super) fn is_process(pid: &OwnedValue, process: u32) -> bool {
        // The type depends on the version of KWin.
        let pid = match **pid {
            Value::I32(pid) => i64::from(pid),
            Value::U32(pid) => i64::from(pid),
            Value::I64(pid) => pid,
            _ => return false,
        };
        pid == i64::from(process)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::kwin::*;
    use zbus::zvariant::{OwnedValue, Value};

    #[test]
    fn the_window_is_found_in_the_id_of_a_match() {
        assert_eq!(window_of("0_{b6ec-3d}"), Some("{b6ec-3d}"));
        assert_eq!(window_of("12_{a_b}"), Some("{a_b}"));
        assert_eq!(window_of("else"), None);
    }

    #[test]
    fn only_the_own_process_counts() {
        let value = |value: Value| OwnedValue::try_from(value).unwrap();
        for pid in [Value::I32(7), Value::U32(7), Value::I64(7)] {
            let pid = value(pid);
            assert!(is_process(&pid, 7) && !is_process(&pid, 8));
        }
        assert!(!is_process(&value(Value::I32(-1)), u32::MAX));
        assert!(!is_process(&value(Value::new("7")), 7));
    }
}
