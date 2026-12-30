//! Starting with the system. The packages install an entry for every user that runs the app with
//! `--hidden --autostart`; whether it then stays is a setting. So nothing in the system has to be
//! changed, which would need an administrator for the MSI, and updating the app, which writes the
//! entry again, doesn't bring back what the user has turned off.

use neodlp_core::settings::Settings;

const AUTOSTART: &str = "--autostart";

/// Whether the system has started this app, and not the user or the browser.
pub fn is_autostart() -> bool {
    asks(std::env::args())
}

fn asks(mut arguments: impl Iterator<Item = String>) -> bool {
    arguments.any(|argument| argument == AUTOSTART)
}

/// Settings that can't be read don't keep the app from starting.
pub fn is_wanted(saved: &Result<Settings, String>) -> bool {
    saved.as_ref().map_or(true, |settings| settings.autostart)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(text: &str) -> impl Iterator<Item = String> + '_ {
        text.split(' ').map(String::from)
    }

    #[test]
    fn only_the_systems_entry_counts() {
        assert!(asks(arguments("neodlp --hidden --autostart")));
        // How the browser's host starts it.
        assert!(!asks(arguments("neodlp --hidden")));
    }

    #[test]
    fn it_only_stays_if_the_user_wants_it() {
        let with = |autostart| {
            Ok(Settings {
                autostart,
                ..Default::default()
            })
        };
        assert!(is_wanted(&with(true)) && !is_wanted(&with(false)));
        assert!(is_wanted(&Err("locked".into())));
    }

    /// An entry without the argument would ignore the setting.
    #[test]
    fn every_entry_has_the_argument() {
        for entry in [
            include_str!("../../../../src-tauri/resources/autostart/linux/autostart.desktop"),
            include_str!("../../../../src-tauri/resources/autostart/macos/autostart.plist"),
            include_str!("../../../../src-tauri/installer/windows/nsis/hooks.nsi"),
            include_str!("../../../../src-tauri/installer/windows/wix/reg-fragment.wxs"),
        ] {
            assert!(
                entry.contains("--hidden") && entry.contains(AUTOSTART),
                "{entry}"
            );
        }
    }
}
