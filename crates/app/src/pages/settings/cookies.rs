use super::field::{Access, FormField, form_field, form_row};
use super::pick::{Pick, pick};
use super::rows::{
    choices, enabled, panel, section, select, setting_row, settings, status, subtitle, watch,
};
use crate::settings::save;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::select::{Select, SelectState};
use crate::ui::theme::UiTheme;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Subscription, Window};

const BROWSERS: [(&str, &str); 9] = [
    ("firefox", "Firefox (Recommended)"),
    ("chrome", "Chrome"),
    ("chromium", "Chromium"),
    ("safari", "Safari"),
    ("brave", "Brave"),
    ("edge", "Edge"),
    ("opera", "Opera"),
    ("vivaldi", "Vivaldi"),
    ("whale", "Whale"),
];

pub struct Cookies {
    browser: Entity<SelectState>,
    file: Entity<FormField>,
    _subscriptions: Vec<Subscription>,
}

impl Cookies {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (browser, shown) = select(
            &BROWSERS,
            |s| &s.downloads.cookies_browser,
            |s, browser| s.downloads.cookies_browser = browser,
            window,
            cx,
        );
        let file = cx.new(|cx| {
            FormField::new(
                "cookies-file",
                "Cookies File",
                "Select cookies text file",
                |cx| settings(cx).downloads.cookies_file.clone(),
                |_| None,
                window,
                cx,
            )
        });
        let mut subscriptions = watch(cx);
        subscriptions.extend(shown);
        Self {
            browser,
            file,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for Cookies {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx);
        let downloads = &settings(cx).downloads;
        let flatpak = AppState::get(cx).environment.flatpak;
        let off = downloads.use_custom_commands || flatpak;
        let unused = !downloads.use_cookies || off;
        let from_browser = downloads.import_cookies_from == "browser";
        let configured = if from_browser || !downloads.cookies_file.is_empty() {
            "Yes"
        } else {
            "No"
        };
        let summary = format!(
            "(Configured: {configured}, From: {}, Status: {})",
            if from_browser { "Browser" } else { "Text" },
            enabled(downloads.use_cookies && !downloads.use_custom_commands)
        );
        let access = Access {
            disabled: from_browser || !downloads.use_cookies,
            read_only: true,
        };
        panel(
            [section(
                "Cookies",
                "Use cookies to access exclusive/private (login-protected) contents from sites \
                 (use wisely, over-use can even block/ban your account)",
                cx,
            )
            .child(
                setting_row(
                    "use-cookies",
                    "Use Cookies",
                    downloads.use_cookies,
                    off,
                    |s, on| s.downloads.use_cookies = on,
                    cx,
                )
                .mb(theme.space(4.)),
            )
            .child(choices(
                "cookies-from",
                "Import Cookies from",
                &[
                    ("browser", "Import from Browser"),
                    ("file", "Import from Text File"),
                ],
                &downloads.import_cookies_from,
                unused,
                |s, from| s.downloads.import_cookies_from = from,
                cx,
            ))
            .child(
                subtitle("Import Cookies from Browser", cx)
                    .mt(theme.space(5.))
                    .mb(theme.space(2.)),
            )
            .child(
                Select::new(&self.browser)
                    .aria_label("Browser")
                    .placeholder("Select browser to import cookies")
                    .disabled(!from_browser || unused)
                    .w(theme.space(57.5)),
            )
            .child(
                subtitle("Import Cookies from Text File (Netscape format)", cx)
                    .mt(theme.space(5.))
                    .mb(theme.space(2.)),
            )
            .child(
                form_row(
                    [form_field(&self.file, None, None, access, cx)],
                    Button::new("browse-cookies-file")
                        .variant(ButtonVariant::Outline)
                        .icon(LucideIcon::FolderOpen)
                        .label("Browse")
                        .disabled(from_browser || unused)
                        .on_click(|_, _, cx| {
                            pick(
                                Pick::File,
                                |file, cx| {
                                    save(move |s| s.downloads.cookies_file = file.clone(), cx)
                                },
                                cx,
                            )
                        }),
                    cx,
                )
                .mb(theme.space(2.)),
            )
            .child(status(summary, cx))],
            cx,
        )
    }
}
