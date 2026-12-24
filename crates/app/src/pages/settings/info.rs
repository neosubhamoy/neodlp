use super::dependencies::{Dependency, GROUPS};
use super::rows::{panel, section};
use crate::frame::{HOMEPAGE, REPOSITORY};
use crate::state::AppState;
use crate::ui::avatar::Avatar;
use crate::ui::badge::{Badge, BadgeVariant};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::card::card;
use crate::ui::dialog::{
    DialogHandle, dialog_close, dialog_description, dialog_header, dialog_popup, dialog_title,
    dialog_with,
};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::logo::logo;
use crate::widgets::notice::notice;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, ElementId, FontWeight, SharedString, Stateful, Svg, TestSupportExt as _,
    Window, div, svg,
};
use neodlp_core::paths::APP_NAME;

const AUTHOR: &str = "Subhamoy Biswas";
const AUTHOR_HOMEPAGE: &str = "https://neosubhamoy.com";
const SPONSOR: &str = "https://github.com/sponsors/neosubhamoy";
const BUG_REPORT_MAIL: &str = "mailto:support@neodlp.neosubhamoy.com?subject=[BUG]%20Title%20Here&body=Describe%20The%20Bug%20Here.%20Follow%20this%20issue%20template%3A%20https%3A%2F%2Fgithub.com%2Fneosubhamoy%2Fneodlp%2Fissues%2Fnew%3Ftemplate%3Dbug_report.md";
const SUPPORTED_SITES: &str = "https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md";

pub struct Info {
    dependencies: DialogHandle,
}

impl Info {
    pub fn new() -> Self {
        Self {
            dependencies: DialogHandle::new(false),
        }
    }
}

impl Default for Info {
    fn default() -> Self {
        Self::new()
    }
}

/// Something to click that opens `url`.
fn link(id: impl Into<ElementId>, name: impl Into<SharedString>, url: &str) -> Stateful<Div> {
    let url = url.to_owned();
    div()
        .id(id)
        .role(gpui_kit::Role::Link)
        .aria_label(name)
        .cursor_pointer()
        .on_click(move |_, _, cx| cx.open_url(&url))
}

fn link_button(id: &'static str, icon: LucideIcon, name: &'static str, url: String) -> Button {
    Button::new(id)
        .size(ButtonSize::Sm)
        .icon(icon)
        .label(name)
        .on_click(move |_, _, cx| cx.open_url(&url))
}

fn app_card(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let color = theme.colors.foreground;
    let icon = |id, name, url, icon: Svg| {
        link(id, name, url).child(icon.size(theme.space(3.5)).text_color(color))
    };
    let page = |id, name: &'static str, path: &str| {
        link(id, name, &format!("{HOMEPAGE}/{path}"))
            .hover(|style| style.underline())
            .child(name)
    };
    let dot = || div().child("•");
    card(cx)
        .flex_row()
        .items_center()
        .gap(theme.space(4.))
        .p(theme.space(4.))
        .child(logo(theme.space(18.), cx).rounded(theme.radius.lg))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(2.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(APP_NAME)
                        .child(
                            Badge::new(format!("v{}", AppState::get(cx).environment.version))
                                .variant(BadgeVariant::Outline)
                                .px(theme.space(1.5))
                                .border_2()
                                .border_color(theme.colors.primary.opacity(0.75)),
                        ),
                )
                .child(
                    text::xs(div(), theme)
                        .text_color(theme.colors.muted_foreground)
                        .child("Modern Video/Audio Downloader based on YT-DLP"),
                )
                .child(
                    text::xs(div(), theme)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(theme.space(2.))
                        .child(icon(
                            "info-homepage",
                            "Homepage",
                            HOMEPAGE,
                            lucide(LucideIcon::Globe),
                        ))
                        .child(icon(
                            "info-github",
                            "GitHub",
                            REPOSITORY,
                            svg().path("icons/github.svg"),
                        ))
                        .child(dot())
                        .child(page("privacy-policy", "Privacy Policy", "privacy-policy"))
                        .child(dot())
                        .child(page("terms-of-use", "Terms of Use", "terms-of-use")),
                ),
        )
}

fn developer(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let badge = theme.space(5.);
    let picture = div()
        .relative()
        .flex_none()
        .child(
            Avatar::new("developer")
                .aria_label(AUTHOR)
                .image("images/neosubhamoy.jpg")
                .fallback("SB")
                .w(theme.space(11.))
                .h(theme.space(11.)),
        )
        .child(
            // Filled, with the check in the background's colour.
            div()
                .absolute()
                .bottom(-theme.space(1.))
                .right(-theme.space(1.5))
                .size(badge)
                .child(
                    svg()
                        .path("icons/verified.svg")
                        .absolute()
                        .size(badge)
                        .text_color(theme.colors.primary),
                )
                .child(
                    lucide(LucideIcon::BadgeCheck)
                        .absolute()
                        .size(badge)
                        .text_color(theme.colors.background),
                ),
        );
    card(cx)
        .flex_row()
        .items_center()
        .gap(theme.space(4.))
        .p(theme.space(4.))
        .child(picture)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme.space(1.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(AUTHOR))
                .child(
                    text::xs(div(), theme)
                        .text_color(theme.colors.muted_foreground)
                        .child("Full-Stack Developer"),
                ),
        )
        .child(
            Button::new("developer-homepage")
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Icon)
                .w(theme.space(10.))
                .h(theme.space(10.))
                .aria_label("Official Website")
                .icon(LucideIcon::Globe)
                .on_click(|_, _, cx| cx.open_url(AUTHOR_HOMEPAGE)),
        )
        .child(
            Button::new("sponsor")
                .h(theme.space(10.))
                .icon(LucideIcon::Heart)
                .label("Sponsor")
                .on_click(|_, _, cx| cx.open_url(SPONSOR)),
        )
}

/// What doesn't work in the way the app was installed.
fn health(cx: &App) -> impl IntoElement {
    let environment = AppState::get(cx).environment;
    if environment.flatpak {
        notice(
            "flatpak-limits",
            LucideIcon::TriangleAlert,
            "Flatpak Sandbox Detected!",
            "It looks like you are running NeoDLP in a Flatpak sandbox. Some features like \
             browser integration, desktop notifications, cookies, changing download folder, \
             revealing completed downloads in explorer, and auto-launch on startup are not \
             available in Flatpak due to sandbox restrictions. To use these features, please \
             install the native linux build (DEB, RPM or AUR) of NeoDLP.",
            cx,
        )
    } else if environment.appimage {
        notice(
            "appimage-limits",
            LucideIcon::TriangleAlert,
            "Appimage Environment Detected!",
            "Looks like you are using NeoDLP Appimage. NeoDLP's browser integration features are \
             not available on Appimage environment due to it's limitations. To use NeoDLP's \
             browser integration features please install the native linux build (DEB, RPM or AUR) \
             of NeoDLP.",
            cx,
        )
    } else {
        notice(
            "all-set",
            LucideIcon::CircleCheck,
            "All Set! Cheers :)",
            "NeoDLP is running as normal without any limitations! You should be able to use all \
             the features of NeoDLP without any issues. If you face any problem, feel free to \
             report it to us.",
            cx,
        )
    }
}

fn dependency_card(dependency: &'static Dependency, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let part = |name: &str| SharedString::from(format!("{name}-{}", dependency.key));
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme.space(4.))
        .p(theme.space(4.))
        .rounded(theme.radius.md)
        .border_1()
        .border_color(theme.colors.border)
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    link(part("dependency"), dependency.name, dependency.url)
                        .flex()
                        .items_center()
                        .gap(theme.space(2.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .hover(|style| style.underline())
                        .child(dependency.name)
                        .child(
                            lucide(LucideIcon::ExternalLink)
                                .size(theme.space(3.))
                                .text_color(theme.colors.muted_foreground),
                        )
                        .test_support(),
                )
                .child(
                    text::xs(div(), theme)
                        .text_color(theme.colors.muted_foreground)
                        .child(dependency.description),
                ),
        )
        .child(
            link(
                part("license"),
                format!("License of {}: {}", dependency.name, dependency.license),
                dependency.license_url,
            )
            .flex_none()
            .child(Badge::new(dependency.license).variant(BadgeVariant::Outline))
            .test_support(),
        )
}

fn dependency_list(window: &Window, cx: &App) -> Stateful<Div> {
    let theme = UiTheme::read(cx);
    let list = text::sm(div(), theme)
        .id("dependency-list")
        .flex()
        .flex_col()
        .gap(theme.space(4.))
        .max_h(window.viewport_size().height * 0.45)
        .overflow_y_scroll();
    GROUPS.iter().fold(list, |list, (title, dependencies)| {
        let cards = dependencies.iter().map(|it| dependency_card(it, cx));
        list.child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .child(*title),
        )
        .children(cards.map(|card| card.flex_none()))
    })
}

impl Render for Info {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = dialog_with(
            "dependencies-dialog",
            &self.dependencies,
            |window, cx| {
                dialog_popup("dependencies-popup", "Dependencies", cx)
                    .max_w(UiTheme::read(cx).space(150.))
                    .child(
                        dialog_header(cx)
                            .child(dialog_title("dependencies-title", cx).child("Dependencies"))
                            .child(
                                dialog_description("dependencies-description", cx)
                                    .child("Major dependencies of NeoDLP"),
                            ),
                    )
                    .child(dependency_list(window, cx))
                    .child(dialog_close("dependencies-close", cx))
            },
            window,
            cx,
        )
        .into_any_element();
        let dependencies = self.dependencies.clone();
        let theme = UiTheme::read(cx);
        let buttons = || div().flex().flex_wrap().items_center().gap(theme.space(4.));
        panel(
            [
                app_card(cx),
                section("Developer", "Meet the Creator of NeoDLP", cx).child(developer(cx)),
                section("Health Check", "Ensure everything is working fine", cx).child(health(cx)),
                section(
                    "Bug Report",
                    "Noticed any bug or inconsistencies? Report it to help us improve",
                    cx,
                )
                .child(
                    buttons()
                        .child(
                            link_button(
                                "report-by-mail",
                                LucideIcon::Mail,
                                "Write Us an Email",
                                BUG_REPORT_MAIL.into(),
                            )
                            .variant(ButtonVariant::Outline)
                            .px(theme.space(4.)),
                        )
                        .child(
                            link_button(
                                "report-on-github",
                                LucideIcon::Bug,
                                "Create a GitHub Issue",
                                format!("{REPOSITORY}/issues/new?template=bug_report.md"),
                            )
                            .px(theme.space(4.)),
                        ),
                ),
                section("License and Usage", "License and usage terms of NeoDLP", cx)
                    .child(div().mb(theme.space(3.)).child(
                        "NeoDLP is a Fully Open-Source Software Licensed under the MIT license. \
                         Anyone can view, modify, use (personal and commercial) or distribute \
                         it's sources without any extra permission (Just include the LICENSE \
                         file :)",
                    ))
                    .child(
                        div()
                            .relative()
                            .mb(theme.space(3.))
                            .child(
                                lucide(LucideIcon::TriangleAlert)
                                    .absolute()
                                    .top(theme.space(0.5))
                                    .size(theme.space(4.))
                                    .text_color(theme.colors.primary),
                            )
                            // The spaces make room for the icon.
                            .child(
                                "\u{2003}\u{2002}DISCLAIMER: NeoDLP facilitates downloading from \
                                 various Online Platforms with different Policies and Terms of \
                                 Use which Users must follow. We strictly do not promote any \
                                 unauthorized downloading of copyrighted content. NeoDLP is only \
                                 made for downloading content that the user holds the copyright \
                                 to or has the authority for. Users must use the downloaded \
                                 content wisely and solely at their own legal responsibility. \
                                 The developer is not responsible for any action taken by the \
                                 user, and takes zero direct or indirect liability for that \
                                 matter.",
                            ),
                    )
                    .child(
                        buttons()
                            .child(
                                link_button(
                                    "info-license",
                                    LucideIcon::Scale,
                                    "MIT License",
                                    format!("{REPOSITORY}/blob/main/LICENSE"),
                                )
                                .variant(ButtonVariant::Outline)
                                .px(theme.space(4.)),
                            )
                            .child(
                                Button::new("dependencies")
                                    .variant(ButtonVariant::Outline)
                                    .size(ButtonSize::Sm)
                                    .icon(LucideIcon::Package)
                                    .label("Dependencies")
                                    .on_click(move |_, window, cx| dependencies.open(window, cx)),
                            )
                            .child(
                                link_button(
                                    "supported-sites",
                                    LucideIcon::ExternalLink,
                                    "Supported Sites",
                                    SUPPORTED_SITES.into(),
                                )
                                .px(theme.space(4.)),
                            ),
                    ),
            ],
            cx,
        )
        .child(dialog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependencies_are_listed_once() {
        let keys: Vec<_> = GROUPS
            .iter()
            .flat_map(|(_, dependencies)| dependencies.iter().map(|it| it.key))
            .collect();
        let unique: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len());
    }
}
