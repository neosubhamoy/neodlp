//! The card with the URL field.

use super::state::Downloader;
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::card::{card, card_content, card_header, card_title};
use crate::ui::input::{Input, InputEvent, InputState};
use crate::ui::spinner::Spinner;
use crate::ui::theme::{UiTheme, primitives::text};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Subscription, TestSupportExt as _, Window, div};

pub struct SearchCard {
    downloader: Entity<Downloader>,
    input: Entity<InputState>,
    _subscriptions: [Subscription; 2],
}

impl SearchCard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let downloader = AppState::get(cx).downloader;
        let url = downloader.read(cx).url().to_owned();
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Enter Video/Playlist URL to Download")
        });
        input.update(cx, |input, cx| input.set_value(url, window, cx));
        let typed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                let url = input.read(cx).value();
                this.downloader
                    .update(cx, |downloader, cx| downloader.set_url(&url, cx));
            }
            InputEvent::PressEnter { .. } => {
                this.downloader
                    .update(cx, |downloader, cx| downloader.search(cx));
            }
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let changed = cx.observe_in(&downloader, window, |this, downloader, window, cx| {
            let url = downloader.read(cx).url().to_owned();
            this.input.update(cx, |input, cx| {
                if input.value() != url {
                    input.set_value(url, window, cx);
                }
            });
            cx.notify();
        });
        Self {
            downloader,
            input,
            _subscriptions: [typed, changed],
        }
    }

    /// Paste into an empty field, clear a filled one, cancel a search.
    fn side_button(&self, cx: &mut Context<Self>) -> Button {
        let state = self.downloader.read(cx);
        let downloader = self.downloader.clone();
        let quiet = |id, label| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .border_color(UiTheme::read(cx).colors.input)
                .aria_label(label)
        };
        let button = if state.is_searching() {
            Button::new("cancel-search")
                .variant(ButtonVariant::Destructive)
                .aria_label("Cancel search")
                .icon(LucideIcon::X)
                .on_click(move |_, _, cx| {
                    downloader.update(cx, |downloader, cx| downloader.cancel_search(cx))
                })
        } else if state.url().is_empty() {
            quiet("paste-url", "Paste")
                .icon(LucideIcon::Clipboard)
                .on_click(move |_, _, cx| {
                    let text = cx.read_from_clipboard().and_then(|item| item.text());
                    if let Some(text) = text.filter(|text| !text.is_empty()) {
                        downloader.update(cx, |downloader, cx| downloader.set_url(&text, cx));
                    }
                })
        } else {
            quiet("clear-url", "Clear")
                .icon(LucideIcon::X)
                .on_click(move |_, _, cx| {
                    downloader.update(cx, |downloader, cx| downloader.set_url("", cx))
                })
        };
        button.size(ButtonSize::Icon)
    }
}

impl Render for SearchCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let state = self.downloader.read(cx);
        let (searching, can_search) = (state.is_searching(), state.can_search());
        let error = state.url_error();
        let downloader = self.downloader.clone();
        let field = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(theme.space(3.))
            .child(
                div().id("url").test_support().child(
                    Input::new(&self.input)
                        .aria_label("URL")
                        .invalid(error.is_some())
                        .disabled(searching),
                ),
            )
            .when_some(error, |field, error| {
                field.child(
                    text::sm(div(), &theme)
                        .id("url-error")
                        .test_support()
                        .aria_label(error.clone())
                        .text_color(theme.colors.destructive)
                        .child(error),
                )
            });
        let search = Button::new("search")
            .disabled(!can_search)
            .map(|button| {
                if searching {
                    let spinner = Spinner::new("searching").color(theme.colors.primary_foreground);
                    button
                        .aria_label("Searching")
                        .child(spinner)
                        .child("Searching")
                } else {
                    button.label("Search")
                }
            })
            .on_click(move |_, _, cx| {
                downloader.update(cx, |downloader, cx| downloader.search(cx))
            });
        card(cx)
            .flex_none()
            .gap(theme.space(4.))
            .child(
                card_header(cx).child(
                    card_title(cx)
                        .flex()
                        .items_center()
                        .gap(theme.space(3.))
                        .child(
                            lucide(LucideIcon::PackageSearch)
                                .size(theme.space(5.))
                                .text_color(theme.colors.primary),
                        )
                        .child("NeoDLP Search"),
                ),
            )
            .child(
                card_content(cx).child(
                    div()
                        .flex()
                        .items_start()
                        .gap(theme.space(2.))
                        .child(field)
                        .child(self.side_button(cx))
                        .child(search),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::testing::{FakeBackend, open_window, open_window_with, settle, video};
    use futures::channel::oneshot;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{ClipboardItem, TestAppContext, VisualTestContext};

    const URL: &str = "https://example.com/v";

    fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
        settle(cx);
        cx.update(|window, _| window.try_find(id).is_some())
    }

    #[gpui_kit::test]
    fn a_url_is_pasted_searched_and_cleared(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(Loaded::default());
        *backend.metadata.borrow_mut() = Ok(video());
        let (_, app, backend, cx) = open_window_with(backend, cx);
        assert!(!has("clear-url", cx) && !has("cancel-search", cx));
        cx.write_to_clipboard(ClipboardItem::new_string(URL.into()));
        cx.update(|window, cx| window.click("paste-url", cx));
        settle(cx);
        cx.update(|window, cx| window.click("search", cx));
        settle(cx);
        cx.update(|_, cx| assert!(app.downloader.read(cx).found().is_some()));
        assert!(backend.calls().contains(&format!("fetch_metadata {URL}")));

        assert!(!has("paste-url", cx));
        cx.update(|window, cx| window.click("clear-url", cx));
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("URL is required");
        });
    }

    #[gpui_kit::test]
    fn typing_checks_the_url_and_enter_searches(cx: &mut TestAppContext) {
        let (_, app, backend, cx) = open_window_with(FakeBackend::new(Loaded::default()), cx);
        cx.update(|window, cx| window.click("url", cx));
        cx.simulate_input("example");
        settle(cx);
        cx.update(|window, _| {
            window.find_by_label("Invalid URL format");
        });
        cx.simulate_keystrokes("enter");
        assert!(backend.calls().is_empty());
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input(URL);
        cx.update(|_, cx| assert_eq!(app.downloader.read(cx).url(), URL));
        cx.simulate_keystrokes("enter");
        assert_eq!(backend.calls(), [format!("fetch_metadata {URL}")]);
    }

    #[gpui_kit::test]
    fn a_running_search_can_only_be_cancelled(cx: &mut TestAppContext) {
        let backend = FakeBackend::new(Loaded::default());
        let (_finish, hold) = oneshot::channel();
        *backend.hold_metadata.borrow_mut() = Some(hold);
        let (_, app, backend, cx) = open_window_with(backend, cx);
        cx.update(|_, cx| {
            app.downloader
                .update(cx, |downloader, cx| downloader.request(URL, cx))
        });
        assert!(!has("paste-url", cx) && !has("clear-url", cx));
        cx.update(|window, cx| {
            window.find_by_label("Searching");
            window.click("search", cx);
        });
        assert_eq!(backend.calls(), [format!("fetch_metadata {URL}")]);
        cx.update(|window, cx| window.click("cancel-search", cx));
        cx.update(|_, cx| assert!(!app.downloader.read(cx).is_searching()));
        assert!(has("clear-url", cx), "the URL stays");
    }

    #[gpui_kit::test]
    fn the_url_survives_the_window(cx: &mut TestAppContext) {
        let (_, app, cx) = open_window(cx);
        cx.update(|_, cx| {
            app.downloader
                .update(cx, |downloader, cx| downloader.set_url(URL, cx))
        });
        cx.update(|window, cx| {
            let card = cx.new(|cx| SearchCard::new(window, cx));
            assert_eq!(card.read(cx).input.read(cx).value(), URL);
        });
    }
}
