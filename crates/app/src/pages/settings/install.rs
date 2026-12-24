use super::rows::section;
use super::state::open_in;
use crate::ui::button::{Button, ButtonVariant};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::sliding_button::SlidingButton;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, FontWeight, div, svg};
use neodlp_core::links::Browser;

const CHROME_STORE: &str =
    "https://chromewebstore.google.com/detail/neo-downloader-plus/mehopeailfjmiloiiohgicphlcgpompf";
const FIREFOX_STORE: &str = "https://addons.mozilla.org/en-US/firefox/addon/neo-downloader-plus";

/// The browsers that share a store with Chrome or Firefox.
const OTHERS: [(Browser, &str, &str); 5] = [
    (Browser::Edge, "get-edge", CHROME_STORE),
    (Browser::Opera, "get-opera", CHROME_STORE),
    (Browser::Brave, "get-brave", CHROME_STORE),
    (Browser::Vivaldi, "get-vivaldi", CHROME_STORE),
    (Browser::Zen, "get-zen", FIREFOX_STORE),
];

pub fn install(cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    section(
        "NeoDLP Extension",
        "Integrate NeoDLP with your favourite browser",
        cx,
    )
    .child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme.space(4.))
            .mt(theme.space(1.))
            .mb(theme.space(4.))
            .child(store_button(
                "get-chrome",
                Browser::Chrome,
                CHROME_STORE,
                "icons/chrome.svg",
                "from Chrome Web Store",
                cx,
            ))
            .child(store_button(
                "get-firefox",
                Browser::Firefox,
                FIREFOX_STORE,
                "icons/firefox.svg",
                "from Mozilla Addons Store",
                cx,
            )),
    )
    .child(
        div()
            .flex()
            .flex_wrap()
            .gap(theme.space(2.))
            .mb(theme.space(4.))
            .children(OTHERS.map(|(browser, id, store)| {
                Button::new(id)
                    .variant(ButtonVariant::Outline)
                    .label(browser.name())
                    .on_click(move |_, _, cx| open_in(browser, store, cx))
            })),
    )
    .child(
        text::xs(div(), theme)
            .mb(theme.space(2.))
            .text_color(theme.colors.muted_foreground)
            .child(
                "* These links opens with coresponding browsers only. Make sure the browser is \
                 installed before clicking the link",
            ),
    )
}

fn store_button(
    id: &'static str,
    browser: Browser,
    store: &'static str,
    icon: &'static str,
    from: &'static str,
    cx: &App,
) -> SlidingButton {
    let theme = UiTheme::read(cx);
    let color = theme.colors.primary_foreground;
    let line = || {
        text::sm(div(), theme)
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.space(2.))
    };
    let hovered = line()
        .child(
            lucide(LucideIcon::ArrowRight)
                .size(theme.space(4.))
                .text_color(color),
        )
        .child("Get Now");
    SlidingButton::new(id, hovered, move |_, cx| open_in(browser, store, cx))
        .child(
            line()
                .font_weight(FontWeight::SEMIBOLD)
                .child(svg().path(icon).size(theme.space(4.)).text_color(color))
                .child(format!("Get {} Extension", browser.name())),
        )
        .child(text::xs(div(), theme).child(from))
}
