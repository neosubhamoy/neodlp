//! Sponsored content: a card above settings and a banner below the search. See `sponsored.rs` of
//! the app for what is shown and when.

use crate::images::{ImageSize, Picture};
use crate::sponsored::{open, seen};
use crate::state::AppState;
use crate::ui::avatar::Avatar;
use crate::ui::badge::{Badge, BadgeVariant};
use crate::ui::card::card;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Div, FontWeight, Pixels, Role, SharedString, Stateful, TestSupportExt as _, div, px,
};
use neodlp_core::sponsored::{Placement, Slot};

/// The height of a banner's picture. With less room than the lowest there is no banner.
const LOWEST: Pixels = px(90.);
const HIGHEST: Pixels = px(152.);
/// What a banner has besides its picture, with a long description.
const AROUND_PICTURE: Pixels = px(125.);

fn placement(slot: Slot, cx: &App) -> Option<Placement> {
    let content = AppState::get(cx).sponsored;
    content.read(cx).get(slot).cloned()
}

fn picture(placement: &Placement, size: ImageSize, cx: &mut App) -> Picture {
    let images = AppState::get(cx).images;
    images.update(cx, |images, cx| images.get(&placement.image, size, cx))
}

/// Opens the sponsor's page wherever it is clicked. Its id is `sponsored-<slot>`.
fn frame(slot: Slot, placement: &Placement, cx: &App) -> Stateful<Div> {
    let target = placement.clone();
    let theme = UiTheme::read(cx);
    card(cx)
        .relative()
        .gap(theme.space(4.))
        .p(theme.space(4.))
        .child(
            div()
                .absolute()
                .top(theme.space(3.))
                .right(theme.space(3.))
                .child(badge(cx)),
        )
        .id(SharedString::from(format!("sponsored-{}", slot.name())))
        .role(Role::Link)
        .aria_label(SharedString::from(format!(
            "Sponsored: {}",
            placement.title
        )))
        .cursor_pointer()
        .on_click(move |_, _, cx| open(slot, &target, cx))
}

fn title(placement: &Placement, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(theme.space(1.5))
        // Room for the badge.
        .pr(theme.space(22.))
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(placement.title.clone()),
        )
        .child(
            lucide(LucideIcon::ExternalLink)
                .flex_none()
                .size(theme.space(3.5))
                .text_color(theme.colors.muted_foreground),
        )
}

fn description(placement: &Placement, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    text::xs(div(), theme)
        .text_color(theme.colors.muted_foreground)
        .child(placement.description.clone())
}

fn badge(cx: &App) -> Badge {
    Badge::new("Sponsored")
        .variant(BadgeVariant::Outline)
        .border_color(UiTheme::read(cx).colors.primary)
}

pub fn card_for(slot: Slot, cx: &mut App) -> Option<impl IntoElement + use<>> {
    let placement = placement(slot, cx)?;
    seen(slot, &placement.id, cx);
    let picture = picture(&placement, ImageSize::Small, cx);
    let theme = UiTheme::read(cx);
    let avatar = Avatar::new("sponsored-picture")
        .aria_label(placement.title.clone())
        .initials(placement.title.clone())
        .w(theme.space(11.))
        .h(theme.space(11.));
    let avatar = match picture {
        Picture::Ready(image) => avatar.image(image),
        Picture::Loading | Picture::Failed => avatar,
    };
    Some(
        frame(slot, &placement, cx)
            .flex_row()
            .items_center()
            .child(div().flex_none().child(avatar))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(theme.space(1.))
                    .child(title(&placement, cx))
                    .child(description(&placement, cx)),
            )
            .test_support(),
    )
}

/// Only there once its picture is, so that nothing jumps. `available` is the height it may take.
pub fn banner(slot: Slot, available: Pixels, cx: &mut App) -> Option<impl IntoElement + use<>> {
    let height = (available - AROUND_PICTURE).min(HIGHEST);
    if height < LOWEST {
        return None;
    }
    let placement = placement(slot, cx)?;
    let Picture::Ready(_) = picture(&placement, ImageSize::Full, cx) else {
        return None;
    };
    seen(slot, &placement.id, cx);
    let theme = UiTheme::read(cx);
    let head = div()
        .flex()
        .flex_col()
        .gap(theme.space(1.))
        .child(title(&placement, cx))
        .child(description(&placement, cx));
    let picture = Thumbnail::new(
        "sponsored-picture",
        Some(placement.image.clone()),
        ImageSize::Full,
    )
    .radius(theme.radius.lg)
    .cover();
    Some(
        frame(slot, &placement, cx)
            .gap(theme.space(2.5))
            .p(theme.space(3.))
            .w(height * (16. / 9.) + theme.space(6.))
            .max_w_full()
            .child(head)
            .child(picture)
            .test_support(),
    )
}

/// Puts a card on top of the settings it is shown with.
pub fn above(card: Option<impl IntoElement>, sections: Div, cx: &App) -> Div {
    match card {
        Some(card) => div()
            .flex()
            .flex_col()
            .gap(UiTheme::read(cx).space(4.))
            .child(card)
            .child(sections),
        None => sections,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::pages::settings::state::{AppTab, Server, show};
    use crate::state::Page;
    use crate::testing::{
        FakeBackend, accepted, click, open_settings, open_window_with, settle, video,
    };
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{TestAppContext, VisualTestContext, size};
    use neodlp_core::settings::Settings;
    use neodlp_core::sponsored::example;
    use std::rc::Rc;

    fn open_with(
        placements: Vec<Placement>,
        cx: &mut TestAppContext,
    ) -> (AppState, Rc<FakeBackend>, &mut VisualTestContext) {
        let backend = FakeBackend::new(Loaded::default());
        *backend.sponsored.borrow_mut() = Ok(placements);
        let (_, app, backend, cx) = open_window_with(backend, cx);
        cx.update(|_, cx| {
            app.settings.update(cx, |settings, cx| {
                settings.set_loaded(Settings::default(), false, accepted());
                cx.notify();
            })
        });
        settle(cx);
        (app, backend, cx)
    }

    fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, _| window.try_find(id).is_some())
    }

    fn reports(backend: &FakeBackend) -> Vec<String> {
        let mut calls = backend.calls();
        calls.retain(|call| call.starts_with("report_sponsored"));
        calls
    }

    #[gpui_kit::test]
    fn a_banner_is_below_the_search_until_something_is_found(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_with(vec![example("a", &[Slot::Downloader])], cx);
        assert!(has("sponsored-downloader", cx));
        click("sponsored-downloader", cx);
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
        assert_eq!(
            reports(&backend),
            [
                "report_sponsored a Downloader Impression",
                "report_sponsored a Downloader Click"
            ]
        );
        *backend.metadata.borrow_mut() = Ok(video());
        cx.update(|_, cx| {
            app.downloader.update(cx, |downloader, cx| {
                downloader.request("https://example.com/v", cx)
            })
        });
        settle(cx);
        assert!(!has("sponsored-downloader", cx));
    }

    #[gpui_kit::test]
    fn a_banner_needs_its_picture_and_room(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_with(vec![example("a", &[Slot::Downloader])], cx);
        let bounds = cx.update(|window, _| window.find("sponsored-downloader").bounds());
        assert!(bounds.bottom() <= px(680.), "{bounds:?}");
        cx.simulate_resize(size(px(640.), px(400.)));
        settle(cx);
        assert!(!has("sponsored-downloader", cx));
        assert_eq!(reports(&backend).len(), 1);
    }

    #[gpui_kit::test]
    fn a_banner_without_its_picture_is_neither_shown_nor_counted(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(Loaded::default());
        *backend.sponsored.borrow_mut() = Ok(vec![example("a", &[Slot::Downloader])]);
        *backend.thumbnail.borrow_mut() = Err("offline".into());
        let (_, app, backend, cx) = open_window_with(backend, cx);
        cx.update(|_, cx| {
            app.settings.update(cx, |settings, cx| {
                settings.set_loaded(Settings::default(), false, accepted());
                cx.notify();
            })
        });
        settle(cx);
        assert!(backend.calls().contains(&"sponsored".into()));
        assert!(!has("sponsored-downloader", cx));
        assert!(reports(&backend).is_empty());
    }

    #[gpui_kit::test]
    fn cards_are_above_the_proxy_and_the_mcp_server(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_with(vec![example("a", &[Slot::Proxy, Slot::Mcp])], cx);
        assert!(!has("sponsored-downloader", cx));
        assert!(reports(&backend).is_empty(), "nothing was seen yet");
        cx.simulate_resize(size(px(1200.), px(2000.)));
        cx.update(|_, cx| {
            show(|view| view.app_tab = AppTab::Network, cx);
            app.go_to(Page::Settings, cx);
        });
        settle(cx);
        click("sponsored-proxy", cx);
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
        for (server, shown) in [
            (Server::Extension, false),
            (Server::Api, false),
            (Server::Mcp, true),
        ] {
            cx.update(|_, cx| {
                show(
                    |view| {
                        view.integrations = true;
                        view.integration_tab = server;
                    },
                    cx,
                )
            });
            settle(cx);
            assert_eq!(has("sponsored-mcp", cx), shown, "{server:?}");
        }
        assert_eq!(
            reports(&backend),
            [
                "report_sponsored a Proxy Impression",
                "report_sponsored a Proxy Click",
                "report_sponsored a Mcp Impression"
            ]
        );
    }

    #[gpui_kit::test]
    fn the_switch_hides_it_at_once(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_settings(Settings::default(), AppTab::General, cx);
        click("telemetry-and-sponsored-content", cx);
        assert_eq!(backend.saved(), ["telemetry_and_sponsored_content=false"]);
        cx.update(|_, cx| assert!(!app.settings.read(cx).allows_telemetry()));
    }
}
