//! The right side: which streams and subtitles to download.

use super::state::{Downloader, Found};
use super::{columns, heading, scroll_column};
use crate::ui::alert::Alert;
use crate::ui::tabs::{Tab, Tabs};
use crate::ui::theme::{UiTheme, primitives::text};
use crate::ui::toggle::{Toggle, ToggleSize, ToggleVariant};
use crate::widgets::choice_card::ChoiceCard;
use gpui_icons::LucideIcon;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Div, ElementId, Entity, ScrollHandle, SharedString, TestSupportExt as _, Window, div,
};
use neodlp_core::logic::media::Format;
use neodlp_core::logic::selection::{BEST, DownloadMode, Selection, can_choose_subtitle};

const COMBINE: &str = "combine";
const EXTRACT: &str = "extract";

pub fn options(
    downloader: &Entity<Downloader>,
    found: &Found,
    scroll: &ScrollHandle,
    window: &Window,
    cx: &App,
) -> Div {
    let theme = UiTheme::read(cx);
    let selection = downloader.read(cx).selection();
    let section = Section {
        downloader,
        selection,
        columns: columns(window),
        cx,
    };
    let (tab, content) = match selection.mode {
        DownloadMode::Selective => ("selective", section.selective(found)),
        DownloadMode::Combine => (COMBINE, section.combine(found)),
        DownloadMode::Extract => (EXTRACT, section.extract(found)),
    };
    let mode = downloader.clone();
    div()
        .w_full()
        .pl(theme.space(4.))
        .flex()
        .flex_col()
        .gap(theme.space(2.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(theme.space(2.))
                .child(heading(LucideIcon::CloudDownload, "Download Options", cx))
                .child(
                    Tabs::new("download-mode")
                        .aria_label("Download mode")
                        .selected(tab)
                        .item(Tab::new("mode-selective", "selective", "Selective"))
                        .item(Tab::new("mode-combine", COMBINE, "Combine"))
                        .item(Tab::new("mode-extract", EXTRACT, "Extract"))
                        .on_change(move |value, _, cx| {
                            let chosen = match value.as_ref() {
                                COMBINE => DownloadMode::Combine,
                                EXTRACT => DownloadMode::Extract,
                                _ => DownloadMode::Selective,
                            };
                            mode.update(cx, |downloader, cx| {
                                downloader.select(|selection| selection.choose_mode(chosen), cx)
                            })
                        }),
                ),
        )
        .child(scroll_column(
            "download-options",
            scroll,
            content,
            window,
            cx,
        ))
}

struct Section<'a> {
    downloader: &'a Entity<Downloader>,
    selection: &'a Selection,
    columns: u16,
    cx: &'a App,
}

impl Section<'_> {
    fn column(&self, gap: f32) -> Div {
        let gap = UiTheme::read(self.cx).space(gap);
        div().flex().flex_col().gap(gap)
    }

    fn selective(&self, found: &Found) -> Div {
        let choices = &found.choices;
        let chosen = |format: &str| self.selection.format == format;
        let choose = |selection: &mut Selection, format: &str| selection.choose_format(format);
        let formats = self
            .column(3.)
            .when_some(choices.best.as_ref(), |column, best| {
                column
                    .child(self.title("suggested", "Suggested"))
                    .child(self.card(BEST, best, chosen(BEST), false, choose))
            })
            .children(choices.groups().into_iter().filter_map(|group| {
                self.formats(group.id, group.title, group.formats, chosen, choose)
            }));
        self.column(2.)
            .children(self.subtitles(found))
            .child(formats)
    }

    fn combine(&self, found: &Found) -> Div {
        let choices = &found.choices;
        if choices.audio.is_empty() || choices.video.is_empty() {
            return self.column(2.).child(
                Alert::new("cannot-combine")
                    .icon(LucideIcon::CircleAlert)
                    .title("Unable to use Combine Mode!")
                    .description(
                        "Cannot use combine mode for this video as it does not have both audio \
                         and video formats available. Use Selective Mode or try another video.",
                    ),
            );
        }
        let audios = &self.selection.combine_audios;
        let audio = self.grid().children(choices.audio.iter().map(|format| {
            let chosen = audios.contains(&format.format_id);
            self.card(&format.format_id, format, chosen, true, |selection, id| {
                let mut audios = selection.combine_audios.clone();
                match audios.iter().position(|audio| audio == id) {
                    Some(index) => drop(audios.remove(index)),
                    None => audios.push(id.into()),
                }
                selection.choose_combine_audios(audios);
            })
        }));
        self.column(2.)
            .children(self.subtitles(found))
            .child(self.title("audio", "Audio"))
            .child(audio)
            .children(self.formats(
                "video",
                "Video",
                &choices.video,
                |format| self.selection.combine_video == format,
                |selection, format| selection.choose_combine_video(format),
            ))
    }

    /// Without subtitles, as an audio file has no place for them.
    fn extract(&self, found: &Found) -> Div {
        let formats = self.formats(
            "combined",
            "Video",
            &found.choices.combined,
            |format| self.selection.extract == format,
            |selection, format| selection.choose_extract(format),
        );
        self.column(2.).child(formats.unwrap_or_else(|| {
            div().child(
                Alert::new("cannot-extract")
                    .icon(LucideIcon::CircleAlert)
                    .title("Unable to use Extract Mode!")
                    .description(
                        "Cannot use extract mode for this video as it does not have any format \
                         with both audio and video. Choose an audio format in Selective Mode or \
                         try another video.",
                    ),
            )
        }))
    }

    fn title(&self, id: &'static str, title: &'static str) -> impl IntoElement + use<> {
        text::xs(div(), UiTheme::read(self.cx))
            .id(SharedString::from(format!("section-{id}")))
            .test_support()
            .aria_label(title)
            .child(title)
    }

    fn grid(&self) -> Div {
        div()
            .grid()
            .grid_cols(self.columns)
            .gap(UiTheme::read(self.cx).space(2.))
    }

    fn formats(
        &self,
        id: &'static str,
        title: &'static str,
        formats: &[Format],
        chosen: impl Fn(&str) -> bool,
        choose: fn(&mut Selection, &str),
    ) -> Option<Div> {
        let cards = formats.iter().map(|format| {
            let id = &format.format_id;
            self.card(id, format, chosen(id), false, choose)
        });
        (!formats.is_empty()).then(|| {
            self.column(3.)
                .child(self.title(id, title))
                .child(self.grid().children(cards))
        })
    }

    fn card(
        &self,
        id: &str,
        format: &Format,
        chosen: bool,
        multiple: bool,
        choose: fn(&mut Selection, &str),
    ) -> ChoiceCard {
        let downloader = self.downloader.clone();
        let element = ElementId::from(SharedString::from(format!("format-{id}")));
        let id = id.to_owned();
        ChoiceCard::format(element, format, self.cx)
            .multiple(multiple)
            .selected(chosen)
            .on_click(move |_, cx| {
                downloader.update(cx, |downloader, cx| {
                    downloader.select(|selection| choose(selection, &id), cx)
                })
            })
    }

    fn subtitles(&self, found: &Found) -> Option<Div> {
        let languages = &found.choices.languages;
        let theme = UiTheme::read(self.cx);
        let colors = theme.colors;
        let chosen = &self.selection.subtitles;
        let toggles = languages.iter().map(|language| {
            let pressed = chosen.contains(&language.code);
            let downloader = self.downloader.clone();
            let code = language.code.clone();
            Toggle::new(SharedString::from(format!("subtitle-{code}")))
                .variant(ToggleVariant::Outline)
                .size(ToggleSize::Sm)
                .pressed(pressed)
                .disabled(!can_choose_subtitle(&code, chosen))
                .aria_label(language.name.clone())
                .border_2()
                .text_size(theme.text(12.))
                .whitespace_nowrap()
                .when(pressed, |toggle| {
                    toggle
                        .border_color(colors.primary)
                        .bg(colors.background.blend(colors.primary.opacity(0.1)))
                })
                .on_change(move |_, _, cx| {
                    downloader.update(cx, |downloader, cx| {
                        downloader.select(|selection| toggle(&mut selection.subtitles, &code), cx)
                    })
                })
                .child(language.name.clone())
        });
        (!languages.is_empty()).then(|| {
            self.column(2.)
                .child(self.title("subtitles", "Subtitle Languages"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(theme.space(2.))
                        .children(toggles),
                )
        })
    }
}

fn toggle(values: &mut Vec<String>, value: &str) {
    match values.iter().position(|known| known == value) {
        Some(index) => drop(values.remove(index)),
        None => values.push(value.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use crate::testing::{open_found, settle, video};
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{TestAppContext, VisualTestContext};

    fn click(id: &'static str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn selection(app: &AppState, cx: &mut VisualTestContext) -> Selection {
        cx.update(|_, cx| app.downloader.read(cx).selection().clone())
    }

    fn sections(cx: &mut VisualTestContext) -> Vec<&'static str> {
        let all = [
            "subtitles",
            "suggested",
            "presets",
            "audio",
            "video",
            "combined",
        ];
        cx.update(|window, _| {
            all.into_iter()
                .filter(|id| {
                    window
                        .try_find(SharedString::from(format!("section-{id}")))
                        .is_some()
                })
                .collect()
        })
    }

    #[gpui_kit::test]
    fn one_format_is_chosen_in_selective_mode(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        let all = [
            "subtitles",
            "suggested",
            "presets",
            "audio",
            "video",
            "combined",
        ];
        assert_eq!(sections(cx), all);
        for (id, format) in [
            ("format-140", "140"),
            ("format-399+251", "399+251"),
            ("format-18", "18"),
            ("format-best", "best"),
        ] {
            click(id, cx);
            assert_eq!(selection(&app, cx).format, format);
        }
    }

    #[gpui_kit::test]
    fn combine_mode_takes_one_video_and_several_audio_streams(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        click("mode-combine", cx);
        assert_eq!(sections(cx), ["subtitles", "audio", "video"]);
        for id in ["format-140", "format-251", "format-399", "format-137"] {
            click(id, cx);
        }
        let chosen = selection(&app, cx);
        assert_eq!(chosen.combine_audios, ["140", "251"]);
        assert_eq!(chosen.combine_video, "137");
        click("format-140", cx);
        assert_eq!(selection(&app, cx).combine_audios, ["251"]);
        click("mode-selective", cx);
        assert_eq!(selection(&app, cx).mode, DownloadMode::Selective);
    }

    #[gpui_kit::test]
    fn combining_needs_both_kinds_of_streams(cx: &mut TestAppContext) {
        let mut media = video();
        media.formats.retain(|format| format.format_id == "18");
        let (_, _, cx) = open_found(media, cx);
        click("mode-combine", cx);
        assert!(sections(cx).is_empty(), "not even subtitles");
        cx.update(|window, _| {
            window.find("cannot-combine");
        });
    }

    #[gpui_kit::test]
    fn extract_mode_takes_the_sound_of_a_video(cx: &mut TestAppContext) {
        let (app, backend, cx) = open_found(video(), cx);
        click("subtitle-en", cx);
        click("mode-extract", cx);
        assert_eq!(sections(cx), ["combined"]);
        cx.update(|window, _| {
            assert_eq!(
                window.find("section-combined").label(),
                Some("Video".into())
            );
        });
        cx.update(|window, _| {
            assert!(window.try_find("format-140").is_none());
            window.find_by_label("Select a stream to extract the audio from");
        });
        click("format-18", cx);
        assert_eq!(selection(&app, cx).extract, "18");
        cx.update(|window, _| {
            window.find_by_label("Extract - M4A (from 640x360) • 488.28 KB");
        });
        click("start-download", cx);
        let started = backend.started.borrow();
        assert_eq!(started[0].selected_format, "18");
        assert!(started[0].download_config.extract_audio);
        assert_eq!(started[0].selected_subtitles, None);
    }

    #[gpui_kit::test]
    fn extracting_needs_a_stream_with_both(cx: &mut TestAppContext) {
        let mut media = video();
        media.formats.retain(|format| format.format_id != "18");
        let (_, _, cx) = open_found(media, cx);
        click("mode-extract", cx);
        assert!(sections(cx).is_empty());
        cx.update(|window, _| {
            window.find("cannot-extract");
        });
    }

    #[gpui_kit::test]
    fn uploaded_and_automatic_subtitles_exclude_each_other(cx: &mut TestAppContext) {
        let (app, _, cx) = open_found(video(), cx);
        for id in ["subtitle-en", "subtitle-de", "subtitle-fr-orig"] {
            click(id, cx);
        }
        assert_eq!(selection(&app, cx).subtitles, ["en", "de"]);
        for id in ["subtitle-en", "subtitle-de", "subtitle-fr-orig"] {
            click(id, cx);
        }
        assert_eq!(selection(&app, cx).subtitles, ["fr-orig"]);
    }
}
