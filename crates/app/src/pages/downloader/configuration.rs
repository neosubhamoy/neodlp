//! Settings that only apply to the download about to be started.

use super::state::Downloader;
use crate::state::AppState;
use crate::ui::checkbox::Checkbox;
use crate::ui::dialog::{
    DialogHandle, dialog_close, dialog_description, dialog_header, dialog_popup, dialog_title,
    dialog_with,
};
use crate::ui::label::{OnChange, label, label_for};
use crate::ui::radio_group::RadioGroup;
use crate::ui::switch::Switch;
use crate::ui::tabs::{Tab, Tabs};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::widgets::notice::{notice, radio};
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, SharedString, Subscription, Window, div};
use neodlp_core::downloader::model::{DownloadConfig, FileType};
use neodlp_core::downloader::settings::DownloadSettings;
use neodlp_core::logic::selection::{DownloadMode, Selection};
use std::rc::Rc;

const COMMANDS: &str = "commands";
/// Leaves it to the settings.
const AUTO: &str = "auto";
const VIDEO: [&str; 3] = ["mp4", "webm", "mkv"];
const AUDIO: [&str; 3] = ["m4a", "opus", "mp3"];

pub struct Configuration {
    dialog: DialogHandle,
    downloader: Entity<Downloader>,
    commands: bool,
    _subscriptions: [Subscription; 2],
}

impl Configuration {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let app = AppState::get(cx);
        Self {
            dialog: DialogHandle::new(false),
            _subscriptions: [
                cx.observe(&app.downloader, |_, _, cx| cx.notify()),
                cx.observe(&app.settings, |_, _, cx| cx.notify()),
            ],
            downloader: app.downloader,
            commands: false,
        }
    }

    /// Opens on the page that has an effect.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = AppState::get(cx).settings;
        self.commands = settings.read(cx).values.downloads.use_custom_commands;
        self.dialog.open(window, cx);
        cx.notify();
    }
}

fn change(downloader: &Entity<Downloader>, cx: &mut App, change: impl FnOnce(&mut DownloadConfig)) {
    downloader.update(cx, |downloader, cx| {
        downloader.select(|selection| change(&mut selection.config), cx)
    });
}

impl Render for Configuration {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let commands = self.commands;
        let downloader = self.downloader.clone();
        let choose_tab = cx.listener(|this, commands: &bool, _, cx| {
            this.commands = *commands;
            cx.notify();
        });
        dialog_with(
            "configuration",
            &self.dialog,
            |_, cx| {
                let theme = UiTheme::read(cx).clone();
                let tabs = Tabs::new("configuration-tabs")
                    .aria_label("Configurations")
                    .selected(if commands { COMMANDS } else { "options" })
                    .item(Tab::new("tab-options", "options", "Options"))
                    .item(Tab::new("tab-commands", COMMANDS, "Commands"))
                    .on_change(move |value, window, cx| {
                        choose_tab(&(*value == COMMANDS), window, cx)
                    });
                dialog_popup("configuration-popup", "Configurations", cx)
                    .child(
                        dialog_header(cx)
                            .child(dialog_title("configuration-title", cx).child("Configurations"))
                            .child(
                                dialog_description("configuration-description", cx)
                                    .child("Tweak this download's configurations"),
                            ),
                    )
                    .child(
                        div()
                            .id("configuration-body")
                            .max_h(theme.space(75.))
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(theme.space(4.))
                                    .child(div().flex().child(tabs))
                                    .child(if commands {
                                        custom_commands(&downloader, cx)
                                    } else {
                                        options(&downloader, cx)
                                    }),
                            ),
                    )
                    .child(dialog_close("configuration-close", cx))
            },
            window,
            cx,
        )
    }
}

fn small_label(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    label(text, cx)
        .text_size(theme.text(12.))
        .line_height(theme.text(12.))
}

/// Radio buttons in a row, the first of which follows the settings.
fn choices(
    id: &'static str,
    name: &str,
    values: &[&str],
    current: Option<&str>,
    disabled: bool,
    cx: &App,
) -> RadioGroup {
    let theme = UiTheme::read(cx);
    let group = RadioGroup::new(id)
        .aria_label(name.to_owned())
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(theme.space(4.))
        .value(current.unwrap_or(AUTO).to_owned())
        .disabled(disabled)
        .item(radio(format!("{id}-auto"), AUTO, "Follow Settings", cx));
    values.iter().fold(group, |group, value| {
        // Containers are abbreviations, the others words.
        let name = match *value {
            "remove" => "Remove".into(),
            "mark" => "Mark".into(),
            container => container.to_uppercase(),
        };
        group.item(radio(format!("{id}-{value}"), value, name, cx))
    })
}

/// What the output format can be forced to, and what that depends on.
fn output_formats(selection: &Selection, file_type: FileType) -> (&'static str, Vec<&'static str>) {
    match file_type {
        _ if selection.mode == DownloadMode::Combine => ("Video", VIDEO.into()),
        FileType::Video | FileType::VideoAudio => ("Video", VIDEO.into()),
        FileType::Audio => ("Audio", AUDIO.into()),
        FileType::Unknown => ("Unknown", [VIDEO, AUDIO].concat()),
    }
}

fn settings(cx: &App) -> DownloadSettings {
    let settings = AppState::get(cx).settings;
    settings.read(cx).values.downloads.clone()
}

fn options(downloader: &Entity<Downloader>, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let settings = settings(cx);
    let off = settings.use_custom_commands;
    let state = downloader.read(cx);
    let selection = state.selection();
    let config = &selection.config;
    let file_type = state
        .summary(cx)
        .map_or(FileType::Unknown, |summary| summary.file_type);
    let (kind, formats) = output_formats(selection, file_type);
    let embeds_thumbnail = selection.embeds_thumbnail(file_type, &settings);
    let to = || downloader.clone();
    let (output, sponsorblock) = (to(), to());
    let on_change = |set: fn(&mut DownloadConfig, bool)| -> OnChange {
        let downloader = to();
        Rc::new(move |on, _, cx| change(&downloader, cx, |config| set(config, *on)))
    };
    let metadata = on_change(|config, on| config.embed_metadata = Some(on));
    let thumbnail = on_change(|config, on| config.embed_thumbnail = Some(on));
    let crop = on_change(|config, on| config.square_crop_thumbnail = Some(on));
    let (metadata_label, thumbnail_label, crop_label) =
        (metadata.clone(), thumbnail.clone(), crop.clone());
    let embeds_metadata = selection.embeds_metadata(file_type, &settings);
    let crops = config.square_crop_thumbnail.unwrap_or(false);
    let no_crop = off || !embeds_thumbnail;
    let format = config.output_format.as_deref();
    let segments = config.sponsorblock.as_deref();
    let row = || div().flex().items_center().gap(theme.space(2.));
    div()
        .flex()
        .flex_col()
        .gap(theme.space(3.))
        .when(off, |options| {
            options.child(notice(
                "options-unavailable",
                LucideIcon::CircleAlert,
                "Options Unavailable!",
                "You cannot use these options when custom commands are enabled. To use these \
                 options, disable custom commands from Settings.",
                cx,
            ))
        })
        .child(small_label(format!("Output Format ({kind})"), cx))
        .child(
            choices("output", "Output Format", &formats, format, off, cx).on_change(
                move |value, _, cx| {
                    change(&output, cx, |config| {
                        config.output_format = Some(value.to_string())
                    })
                },
            ),
        )
        .child(small_label("Sponsorblock Mode", cx))
        .child(
            choices(
                "sponsorblock",
                "Sponsorblock Mode",
                &["remove", "mark"],
                segments,
                off,
                cx,
            )
            .on_change(move |value, _, cx| {
                change(&sponsorblock, cx, |config| {
                    config.sponsorblock = Some(value.to_string())
                })
            }),
        )
        .child(small_label("Embedding Options", cx))
        .child(
            row()
                .child(
                    Switch::new("embed-metadata")
                        .aria_label("Embed Metadata")
                        .checked(embeds_metadata)
                        .disabled(off)
                        .on_change(move |on, window, cx| metadata(on, window, cx)),
                )
                .child(label_for(
                    "embed-metadata",
                    "Embed Metadata",
                    embeds_metadata,
                    off,
                    metadata_label,
                    cx,
                )),
        )
        .child(
            row()
                .child(
                    Switch::new("embed-thumbnail")
                        .aria_label("Embed Thumbnail")
                        .checked(embeds_thumbnail)
                        .disabled(off)
                        .on_change(move |on, window, cx| thumbnail(on, window, cx)),
                )
                .child(label_for(
                    "embed-thumbnail",
                    "Embed Thumbnail",
                    embeds_thumbnail,
                    off,
                    thumbnail_label,
                    cx,
                ))
                .child(
                    row()
                        .ml(theme.space(4.))
                        .gap(theme.space(3.))
                        .child(
                            Checkbox::new("square-crop")
                                .aria_label("Square Crop")
                                .checked(crops)
                                .disabled(no_crop)
                                .on_change(move |on, window, cx| crop(on, window, cx)),
                        )
                        .child(label_for(
                            "square-crop",
                            "Square Crop",
                            crops,
                            no_crop,
                            crop_label,
                            cx,
                        )),
                ),
        )
}

fn custom_commands(downloader: &Entity<Downloader>, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let settings = settings(cx);
    let on = settings.use_custom_commands;
    let chosen = downloader
        .read(cx)
        .selection()
        .config
        .custom_command
        .clone();
    let commands = if settings.custom_commands.is_empty() {
        text::sm(div(), theme)
            .text_color(theme.colors.muted_foreground)
            .child("NO CUSTOM COMMAND TEMPLATE ADDED YET!")
            .into_any_element()
    } else {
        let downloader = downloader.clone();
        let group = RadioGroup::new("custom-commands")
            .aria_label("Run Custom Command")
            .disabled(!on)
            .when_some(chosen, |group, chosen| group.value(chosen))
            .on_change(move |id, _, cx| {
                change(&downloader, cx, |config| {
                    config.custom_command = Some(id.to_string())
                })
            });
        settings
            .custom_commands
            .into_iter()
            .fold(group, |group, command| {
                let id = format!("command-{}", command.id);
                group.item(radio(id, &command.id, command.label, cx))
            })
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .gap(theme.space(3.))
        .when(!on, |page| {
            page.child(notice(
                "commands-unavailable",
                LucideIcon::CircleAlert,
                "Enable Custom Commands!",
                "To run custom commands for downloads, please enable it from the Settings.",
                cx,
            ))
        })
        .child(small_label("Run Custom Command", cx))
        .child(commands)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{open_found, settle, video};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, VisualTestContext};

    fn click(id: &'static str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn config(app: &AppState, cx: &mut VisualTestContext) -> DownloadConfig {
        cx.update(|_, cx| app.downloader.read(cx).selection().config.clone())
    }

    fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, _| window.try_find(id).is_some())
    }

    #[test]
    fn the_formats_on_offer_depend_on_the_streams() {
        let mut selection = Selection::default();
        assert_eq!(output_formats(&selection, FileType::Audio).0, "Audio");
        assert_eq!(output_formats(&selection, FileType::VideoAudio).1, VIDEO);
        assert_eq!(output_formats(&selection, FileType::Unknown).1.len(), 6);
        selection.choose_mode(DownloadMode::Combine);
        assert_eq!(output_formats(&selection, FileType::Unknown).0, "Video");
    }

    #[gpui_kit::test]
    fn each_option_changes_only_this_download(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        click("open-configuration", cx);
        assert!(!has("output-mp3", cx) && !has("options-unavailable", cx));
        for id in [
            "output-mkv",
            "sponsorblock-mark",
            "square-crop",
            "embed-metadata",
        ] {
            click(id, cx);
        }
        let changed = config(&app, cx);
        assert_eq!(changed.output_format.as_deref(), Some("mkv"));
        assert_eq!(changed.sponsorblock.as_deref(), Some("mark"));
        assert_eq!(changed.square_crop_thumbnail, None, "without a thumbnail");
        assert_eq!(changed.embed_metadata, Some(true));
        for id in ["embed-thumbnail", "square-crop", "output-auto"] {
            click(id, cx);
        }
        let changed = config(&app, cx);
        assert_eq!(changed.embed_thumbnail, Some(true));
        assert_eq!(changed.square_crop_thumbnail, Some(true));
        assert_eq!(changed.output_format.as_deref(), Some("auto"));
        cx.update(|window, _| {
            window.find_by_label("Auto - MP4 (1920x1080) • SPBLOCK • 3.94 MB");
        });
    }

    #[gpui_kit::test]
    fn the_names_of_the_embedding_options_can_be_clicked(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        click("open-configuration", cx);
        click("square-crop-label", cx);
        assert_eq!(config(&app, cx).square_crop_thumbnail, None, "disabled");
        for on in [true, false] {
            click("embed-metadata-label", cx);
            assert_eq!(config(&app, cx).embed_metadata, Some(on));
        }
        click("embed-thumbnail-label", cx);
        click("square-crop-label", cx);
        let changed = config(&app, cx);
        assert_eq!(changed.embed_thumbnail, Some(true));
        assert_eq!(changed.square_crop_thumbnail, Some(true));
    }

    #[gpui_kit::test]
    fn options_and_custom_commands_exclude_each_other(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        click("open-configuration", cx);
        click("tab-commands", cx);
        assert!(has("commands-unavailable", cx));
        click("configuration-close", cx);

        cx.update(|_, cx| {
            app.settings.update(cx, |settings, cx| {
                settings.values.downloads.use_custom_commands = true;
                cx.notify();
            })
        });
        settle(cx);
        click("open-configuration", cx);
        assert!(!has("commands-unavailable", cx), "opens on the commands");
        click("tab-options", cx);
        assert!(has("options-unavailable", cx));
        for id in ["output-mkv", "sponsorblock-mark"] {
            click(id, cx);
        }
        let unchanged = config(&app, cx);
        assert_eq!(
            (unchanged.output_format, unchanged.sponsorblock),
            (None, None)
        );
    }
}
