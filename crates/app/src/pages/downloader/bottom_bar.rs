//! What is about to be downloaded, its last adjustments and the button that starts it.

use super::configuration::Configuration;
use super::state::Downloader;
use super::trimmer::Trimmer;
use super::{WIDE, container_width};
use crate::state::AppState;
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::spinner::Spinner;
use crate::ui::theme::{UiTheme, primitives::text};
use crate::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Subscription, TestSupportExt as _, Window, div};
use neodlp_core::downloader::model::FileType;
use neodlp_core::logic::selection::{DownloadMode, Trim};

pub struct BottomBar {
    downloader: Entity<Downloader>,
    trimmer: Entity<Trimmer>,
    configuration: Entity<Configuration>,
    _subscriptions: [Subscription; 2],
}

impl BottomBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app = AppState::get(cx);
        Self {
            _subscriptions: [
                cx.observe(&app.downloader, |_, _, cx| cx.notify()),
                cx.observe(&app.settings, |_, _, cx| cx.notify()),
            ],
            downloader: app.downloader,
            trimmer: cx.new(|cx| Trimmer::new(window, cx)),
            configuration: cx.new(Configuration::new),
        }
    }
}

impl Render for BottomBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let colors = theme.colors;
        let state = self.downloader.read(cx);
        let Some((found, summary)) = state.found().zip(state.summary(cx)) else {
            return div().into_any_element();
        };
        let selection = state.selection();
        let trim = Trim::new(&found.media, selection);
        let (complete, starting) = (selection.is_complete(), state.is_starting());
        let icon = match summary.file_type {
            _ if selection.mode == DownloadMode::Combine => LucideIcon::Video,
            FileType::Video | FileType::VideoAudio => LucideIcon::Video,
            FileType::Audio => LucideIcon::Music,
            FileType::Unknown => LucideIcon::File,
        };
        let title_width = theme.space(if window.viewport_size().width >= WIDE {
            200.
        } else {
            120.
        });
        let trimmed = trim.as_ref().is_some_and(Trim::is_trimmed);
        let trimmer = self.trimmer.clone();
        let configuration = self.configuration.clone();
        let downloader = self.downloader.clone();
        let description = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(theme.space(1.))
            .child(
                text::sm(div(), &theme)
                    .max_w(title_width)
                    .truncate()
                    .child(summary.title.clone()),
            )
            .child(
                text::xs(div(), &theme)
                    .id("summary")
                    .test_support()
                    .aria_label(summary.text.clone())
                    .text_color(colors.muted_foreground)
                    .child(summary.text),
            );
        let trim_button = Button::new("open-trimmer")
            .variant(ButtonVariant::Outline)
            .size(ButtonSize::Icon)
            .aria_label("Trimmer")
            .disabled(!complete || trim.is_none())
            .on_click(move |_, window, cx| {
                let dialog = trimmer.read(cx).dialog().clone();
                dialog.open(window, cx)
            })
            .child(
                lucide(LucideIcon::Scissors)
                    .size(theme.space(4.))
                    .text_color(if trimmed {
                        colors.primary
                    } else {
                        colors.foreground
                    }),
            )
            .anchored_tooltip(|_, cx| text_tooltip("Trimmer".into(), cx));
        let configure_button = Button::new("open-configuration")
            .variant(ButtonVariant::Outline)
            .size(ButtonSize::Icon)
            .aria_label("Configurations")
            .disabled(!complete)
            .icon(LucideIcon::Settings2)
            .on_click(move |_, window, cx| {
                configuration.update(cx, |configuration, cx| configuration.open(window, cx))
            })
            .anchored_tooltip(|_, cx| text_tooltip("Configurations".into(), cx));
        let start_button = Button::new("start-download")
            .disabled(starting || !summary.can_start)
            .map(|button| {
                if starting {
                    button
                        .aria_label("Starting Download")
                        .child(Spinner::new("starting").color(colors.primary_foreground))
                        .child("Starting Download")
                } else {
                    button.label("Start Download")
                }
            })
            .on_click(move |_, _, cx| downloader.update(cx, |downloader, cx| downloader.start(cx)));
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .w_full()
            .child(
                div()
                    .id("bottom-bar")
                    .test_support()
                    .occlude()
                    .mx_auto()
                    .w_full()
                    .max_w(container_width(window))
                    .p(theme.space(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(2.))
                    .rounded_t(theme.radius.lg)
                    .border_t_1()
                    .border_color(colors.border)
                    .bg(colors.background)
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(theme.space(4.))
                            .child(
                                div()
                                    .flex_none()
                                    .p(theme.space(3.))
                                    .rounded(theme.radius.md)
                                    .border_1()
                                    .border_color(colors.border)
                                    .child(
                                        lucide(icon)
                                            .size(theme.space(4.))
                                            .text_color(colors.primary),
                                    ),
                            )
                            .child(description),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(theme.space(2.))
                            .child(trim_button)
                            .child(configure_button)
                            .child(start_button),
                    ),
            )
            .child(self.trimmer.clone())
            .child(self.configuration.clone())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use crate::settings;
    use crate::state::AppState;
    use crate::state::Page;
    use crate::testing::{FakeBackend, open_found, playlist, settle, video};
    use futures::channel::oneshot;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{ElementId, TestAppContext, VisualTestContext};
    use neodlp_core::downloader::manager::StartParams;
    use neodlp_core::downloader::model::DownloadConfig;
    use neodlp_core::downloader::settings::CustomCommand;

    fn click(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    /// `StartParams` can't be compared, but shows all of its fields.
    fn assert_started(backend: &FakeBackend, expected: &[StartParams]) {
        assert_eq!(
            format!("{:#?}", backend.started.borrow()),
            format!("{expected:#?}")
        );
    }

    #[gpui_kit::test]
    fn a_found_video_starts_as_yt_dlp_would_choose(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_found(video(), cx);
        cx.update(|window, _| {
            window.find_by_label("Auto - MP4 (1920x1080) • 3.94 MB");
        });
        click("start-download", cx);
        assert_started(
            &backend,
            &[StartParams {
                url: "https://www.youtube.com/watch?v=abc".into(),
                selected_format: "137+140".into(),
                ..Default::default()
            }],
        );
    }

    #[gpui_kit::test]
    fn starting_leads_to_the_queue_unless_that_is_off(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        cx.update(|_, cx| settings::save(|s| s.open_queue_on_start = false, cx));
        click("start-download", cx);
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Downloader));
        cx.update(|_, cx| settings::save(|s| s.open_queue_on_start = true, cx));
        click("start-download", cx);
        cx.update(|_, cx| assert_eq!(*app.page.read(cx), Page::Queue));
    }

    #[gpui_kit::test]
    fn what_was_selected_is_started(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_found(video(), cx);
        for id in ["subtitle-en", "subtitle-de", "format-399+251"] {
            click(id, cx);
        }
        click("start-download", cx);
        cx.update(|_, cx| app.go_to(Page::Downloader, cx));
        settle(cx);
        for id in ["mode-combine", "format-140", "format-251", "format-137"] {
            click(id, cx);
        }
        click("start-download", cx);
        let url = "https://www.youtube.com/watch?v=abc";
        assert_started(
            &backend,
            &[
                StartParams {
                    url: url.into(),
                    selected_format: "399+251".into(),
                    selected_subtitles: Some("en,de".into()),
                    ..Default::default()
                },
                StartParams {
                    url: url.into(),
                    selected_format: "137+140+251".into(),
                    selected_subtitles: Some("en,de".into()),
                    override_tbr: Some(4288.),
                    override_filesize: Some(4_288_000),
                    ..Default::default()
                },
            ],
        );
    }

    #[gpui_kit::test]
    fn playlist_videos_are_started_in_order(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_found(playlist(4), cx);
        for position in [4usize, 2, 1] {
            click(("video", position), cx);
        }
        click("format-140", cx);
        click("start-download", cx);
        assert_started(
            &backend,
            &[StartParams {
                url: "https://youtube.com/playlist?list=abc".into(),
                selected_format: "140".into(),
                playlist_items: Some("2,4".into()),
                override_tbr: Some(256.),
                override_filesize: Some(256_000),
                ..Default::default()
            }],
        );
    }

    #[gpui_kit::test]
    fn it_can_only_be_started_once_at_a_time(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_found(video(), cx);
        let (finish, hold) = oneshot::channel();
        *backend.hold_start.borrow_mut() = Some(hold);
        *backend.starting.borrow_mut() = Err("no space".into());
        click("start-download", cx);
        cx.update(|window, _| {
            window.find_by_label("Starting Download");
        });
        click("start-download", cx);
        assert_eq!(backend.started.borrow().len(), 1);
        let _ = finish.send(());
        settle(cx);
        cx.update(|_, cx| {
            let toasts = app.toasts.read(cx);
            assert_eq!(
                toasts.iter().last().unwrap().title,
                "Failed to Start Download"
            );
        });
        // The toast covers the button for a moment.
        cx.update(|_, cx| {
            app.downloader
                .update(cx, |downloader, cx| downloader.start(cx))
        });
        assert_eq!(backend.started.borrow().len(), 2);
    }

    fn opens(button: &'static str, close: &'static str, cx: &mut VisualTestContext) -> bool {
        click(button, cx);
        cx.update(|window, _| window.try_find(close).is_some())
    }

    #[gpui_kit::test]
    fn nothing_can_be_done_before_the_streams_are_chosen(cx: &mut TestAppContext) {
        let (_, backend, cx) = open_found(video(), cx);
        for id in ["mode-combine", "format-140"] {
            click(id, cx);
        }
        cx.update(|window, _| {
            window.find_by_label("Choose a video and audio streams to combine");
        });
        assert!(!opens("open-trimmer", "trimmer-close", cx));
        assert!(!opens("open-configuration", "configuration-close", cx));
        click("start-download", cx);
        assert!(backend.started.borrow().is_empty());
        click("format-137", cx);
        assert!(opens("open-trimmer", "trimmer-close", cx));
        click("trimmer-close", cx);
        click("start-download", cx);
        assert_eq!(backend.started.borrow().len(), 1);
    }

    #[gpui_kit::test]
    fn several_videos_cannot_be_trimmed(cx: &mut TestAppContext) {
        let (_, _, cx) = open_found(playlist(2), cx);
        click(("video", 2usize), cx);
        assert!(!opens("open-trimmer", "trimmer-close", cx));
        assert!(opens("open-configuration", "configuration-close", cx));
    }

    fn use_custom_commands(app: &AppState, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            app.settings.update(cx, |settings, cx| {
                settings.values.downloads.use_custom_commands = true;
                settings.values.downloads.custom_commands = vec![CustomCommand {
                    id: "flac".into(),
                    label: "Best audio".into(),
                    args: "-x".into(),
                }];
                cx.notify();
            })
        });
        settle(cx);
    }

    #[gpui_kit::test]
    fn custom_commands_need_one_to_be_chosen(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_found(video(), cx);
        use_custom_commands(&app, cx);
        click("start-download", cx);
        assert!(backend.started.borrow().is_empty());
        assert!(opens("open-configuration", "configuration-close", cx));
        click("command-flac", cx);
        click("configuration-close", cx);
        click("start-download", cx);
        assert_started(
            &backend,
            &[StartParams {
                url: "https://www.youtube.com/watch?v=abc".into(),
                selected_format: "137+140".into(),
                download_config: DownloadConfig {
                    custom_command: Some("flac".into()),
                    ..Default::default()
                },
                ..Default::default()
            }],
        );
    }
}
