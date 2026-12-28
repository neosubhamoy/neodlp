//! What surrounds the pages: the sidebar, the bar above them and the dialogs opened from there.

pub mod chosen;
pub mod footer;
pub mod logs;
pub mod navbar;
pub mod sidebar;
pub mod update;

use crate::state::Page;
use gpui_icons::LucideIcon;
use gpui_kit::{Pixels, Window, px};

pub const HOMEPAGE: &str = "https://neodlp.neosubhamoy.com";
pub const REPOSITORY: &str = "https://github.com/neosubhamoy/neodlp";

/// Windows narrower than this show the sidebar over the page instead of next to it.
const NARROW: Pixels = px(768.);

pub fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width < NARROW
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Downloader => "Downloader",
            Page::Library => "Library",
            Page::Settings => "Settings",
        }
    }

    fn icon(self) -> LucideIcon {
        match self {
            Page::Downloader => LucideIcon::Download,
            Page::Library => LucideIcon::SquarePlay,
            Page::Settings => LucideIcon::Settings,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Page::Downloader => "nav-downloader",
            Page::Library => "nav-library",
            Page::Settings => "nav-settings",
        }
    }
}
