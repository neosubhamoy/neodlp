//! Opening a link in one particular browser. An extension can only be installed from the browser it
//! is for, so the default one won't do.

use crate::tools::ytdlp::Platform;
use std::io::{Error, ErrorKind, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Firefox,
    Edge,
    Opera,
    Brave,
    Vivaldi,
    Zen,
}

impl Browser {
    pub const ALL: [Browser; 7] = [
        Browser::Chrome,
        Browser::Firefox,
        Browser::Edge,
        Browser::Opera,
        Browser::Brave,
        Browser::Vivaldi,
        Browser::Zen,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Browser::Chrome => "Chrome",
            Browser::Firefox => "Firefox",
            Browser::Edge => "Edge",
            Browser::Opera => "Opera",
            Browser::Brave => "Brave",
            Browser::Vivaldi => "Vivaldi",
            Browser::Zen => "Zen",
        }
    }

    /// What it may be installed as, the likeliest first.
    fn programs(self, platform: Platform) -> &'static [&'static str] {
        match (platform, self) {
            (Platform::Linux, Browser::Chrome) => &["google-chrome", "google-chrome-stable"],
            (Platform::Linux, Browser::Edge) => &["microsoft-edge", "microsoft-edge-stable"],
            (Platform::Linux, Browser::Brave) => &["brave", "brave-browser"],
            (Platform::Linux, Browser::Vivaldi) => &["vivaldi", "vivaldi-stable"],
            (Platform::Linux, Browser::Zen) => &["zen", "zen-browser"],
            (Platform::MacOs, Browser::Chrome) => &["Google Chrome"],
            (Platform::MacOs, Browser::Firefox) => &["Firefox"],
            (Platform::MacOs, Browser::Edge) => &["Microsoft Edge"],
            (Platform::MacOs, Browser::Opera) => &["Opera"],
            (Platform::MacOs, Browser::Brave) => &["Brave Browser"],
            (Platform::MacOs, Browser::Vivaldi) => &["Vivaldi"],
            (Platform::MacOs, Browser::Zen) => &["Zen"],
            (_, Browser::Chrome) => &["chrome"],
            (_, Browser::Firefox) => &["firefox"],
            (_, Browser::Edge) => &["msedge"],
            (_, Browser::Opera) => &["opera"],
            (_, Browser::Brave) => &["brave"],
            (_, Browser::Vivaldi) => &["vivaldi"],
            (_, Browser::Zen) => &["zen"],
        }
    }
}

/// Can block for a moment.
pub fn open_in(browser: Browser, url: &str) -> Result<()> {
    first_installed(browser.programs(Platform::current()), |program| open::with_detached(url, program))
}

/// Tries one name after the other until one exists.
fn first_installed(programs: &[&str], mut open: impl FnMut(&str) -> Result<()>) -> Result<()> {
    let mut result = Err(Error::from(ErrorKind::NotFound));
    for program in programs {
        result = open(program);
        if !matches!(&result, Err(e) if e.kind() == ErrorKind::NotFound) {
            break;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_browser_has_a_program_everywhere() {
        for browser in Browser::ALL {
            for platform in [Platform::Linux, Platform::MacOs, Platform::Windows] {
                assert!(!browser.programs(platform).is_empty());
            }
        }
    }

    #[test]
    fn other_names_are_tried_only_when_a_program_is_missing() {
        let run = |answers: &[Option<ErrorKind>]| {
            let mut tried = Vec::new();
            let result = first_installed(&["a", "b"], |program| {
                tried.push(program.to_owned());
                answers[tried.len() - 1].map_or(Ok(()), |kind| Err(kind.into()))
            });
            (tried.len(), result.map_err(|e| e.kind()))
        };
        assert_eq!(run(&[None]), (1, Ok(())));
        assert_eq!(run(&[Some(ErrorKind::NotFound), None]), (2, Ok(())));
        assert_eq!(run(&[Some(ErrorKind::PermissionDenied)]), (1, Err(ErrorKind::PermissionDenied)));
        assert_eq!(run(&[Some(ErrorKind::NotFound); 2]), (2, Err(ErrorKind::NotFound)));
    }
}
