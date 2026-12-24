//! Files built into the executable, and the Lucide icons.

use gpui_icons::LucideAssetSource;
use gpui_kit::{AssetSource, SharedString};
use std::borrow::Cow;

type File = (&'static str, &'static [u8]);

const FILES: &[File] = &[
    (
        "icons/chrome.svg",
        include_bytes!("../assets/icons/chrome.svg"),
    ),
    (
        "icons/close.svg",
        include_bytes!("../assets/icons/close.svg"),
    ),
    (
        "icons/firefox.svg",
        include_bytes!("../assets/icons/firefox.svg"),
    ),
    (
        "icons/flag-india.svg",
        include_bytes!("../assets/icons/flag-india.svg"),
    ),
    (
        "icons/github.svg",
        include_bytes!("../assets/icons/github.svg"),
    ),
    (
        "icons/logo-arrow.svg",
        include_bytes!("../assets/icons/logo-arrow.svg"),
    ),
    (
        "icons/maximize.svg",
        include_bytes!("../assets/icons/maximize.svg"),
    ),
    (
        "icons/minimize.svg",
        include_bytes!("../assets/icons/minimize.svg"),
    ),
    (
        "icons/unmaximize.svg",
        include_bytes!("../assets/icons/unmaximize.svg"),
    ),
    (
        "icons/verified.svg",
        include_bytes!("../assets/icons/verified.svg"),
    ),
    (
        "images/neosubhamoy.jpg",
        include_bytes!("../assets/images/neosubhamoy.jpg"),
    ),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        match FILES.iter().find(|(name, _)| *name == path) {
            Some((_, bytes)) => Ok(Some(Cow::Borrowed(*bytes))),
            None => LucideAssetSource.load(path),
        }
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| (*name).into())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_found_by_name() {
        assert!(
            Assets
                .load("icons/close.svg")
                .unwrap()
                .unwrap()
                .starts_with(b"<svg")
        );
        // The components' own icons.
        let lucide = Assets.load(gpui_icons::LucideIcon::X.asset_path()).unwrap();
        assert!(lucide.unwrap().starts_with(b"<svg"));
        let count = |folder| Assets.list(folder).unwrap().len();
        assert_eq!(count("icons/") + count("images/"), FILES.len());
    }
}
