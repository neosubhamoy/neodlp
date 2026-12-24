//! The kinds of segments SponsorBlock knows, and which of them a setting stands for.

use crate::downloader::settings::DownloadSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Remove,
    Mark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub code: &'static str,
    pub label: &'static str,
}

const fn category(code: &'static str, label: &'static str) -> Category {
    Category { code, label }
}

const HIGHLIGHT: &str = "poi_highlight";
const FILLER: &str = "filler";

const CATEGORIES: [Category; 11] = [
    category("sponsor", "Sponsorship"),
    category("intro", "Intro"),
    category("outro", "Outro"),
    category("interaction", "Interaction"),
    category("selfpromo", "Self Promotion"),
    category("music_offtopic", "Music Offtopic"),
    category("preview", "Preview"),
    category(FILLER, "Filler"),
    category(HIGHLIGHT, "Point of Interest"),
    category("chapter", "Chapter"),
    category("hook", "Hook"),
];

impl Action {
    /// The categories it can be applied to. A highlight is a moment, so there is nothing to remove.
    pub fn categories(self) -> impl Iterator<Item = Category> {
        CATEGORIES.into_iter().filter(move |c| self == Action::Mark || c.code != HIGHLIGHT)
    }

    /// The codes that are in effect: all, yt-dlp's default or the user's own choice.
    pub fn chosen(self, settings: &DownloadSettings) -> Vec<String> {
        let (choice, own) = self.saved(settings);
        match choice {
            "custom" => own.to_vec(),
            "default" => self
                .categories()
                .filter(|c| self == Action::Mark || c.code != FILLER)
                .map(|c| c.code.into())
                .collect(),
            _ => self.categories().map(|c| c.code.into()).collect(),
        }
    }

    fn saved(self, settings: &DownloadSettings) -> (&str, &[String]) {
        match self {
            Action::Remove => (&settings.sponsorblock_remove, &settings.sponsorblock_remove_categories),
            Action::Mark => (&settings.sponsorblock_mark, &settings.sponsorblock_mark_categories),
        }
    }

    /// The action the settings ask for.
    pub fn current(settings: &DownloadSettings) -> Self {
        if settings.sponsorblock_mode == "mark" { Action::Mark } else { Action::Remove }
    }
}

/// Whether SponsorBlock would have anything to do.
pub fn is_configured(settings: &DownloadSettings) -> bool {
    !Action::current(settings).chosen(settings).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(action: Action, choice: &str) -> Vec<String> {
        let settings = DownloadSettings {
            sponsorblock_remove: choice.into(),
            sponsorblock_mark: choice.into(),
            sponsorblock_remove_categories: vec!["intro".into()],
            sponsorblock_mark_categories: vec!["outro".into(), "hook".into()],
            ..Default::default()
        };
        action.chosen(&settings)
    }

    #[test]
    fn a_highlight_can_only_be_marked() {
        assert_eq!((Action::Remove.categories().count(), Action::Mark.categories().count()), (10, 11));
        assert!(!codes(Action::Remove, "all").contains(&"poi_highlight".into()));
        assert!(codes(Action::Mark, "all").contains(&"poi_highlight".into()));
    }

    #[test]
    fn filler_is_only_removed_on_request() {
        assert_eq!(codes(Action::Remove, "default").len(), 9);
        assert!(!codes(Action::Remove, "default").contains(&"filler".into()));
        assert_eq!(codes(Action::Mark, "default").len(), 11);
    }

    #[test]
    fn a_custom_choice_is_the_users_own() {
        assert_eq!(codes(Action::Remove, "custom"), ["intro"]);
        assert_eq!(codes(Action::Mark, "custom"), ["outro", "hook"]);
    }

    #[test]
    fn only_an_empty_custom_choice_is_not_configured() {
        let mut settings = DownloadSettings::default();
        assert!(is_configured(&settings));
        settings.sponsorblock_remove = "custom".into();
        assert!(!is_configured(&settings));
        settings.sponsorblock_mode = "mark".into();
        assert!(is_configured(&settings), "marking still has its default");
    }
}
