//! Cards to pick a format or the videos of a playlist from.

use crate::images::ImageSize;
use crate::ui::theme::{
    UiTheme, apply_style,
    primitives::{control_shadow, disabled as disabled_style, focus, text},
};
use crate::widgets::thumbnail::Thumbnail;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::base::{Radio, Toggle};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, ElementId, SharedString, StyleRefinement, Window, div, px};
use neodlp_core::logic::format;
use neodlp_core::logic::formats::StreamKind;
use neodlp_core::logic::media::{Format, Media};
use std::rc::Rc;

type ClickHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Bordered in the primary colour while selected.
#[derive(IntoElement)]
pub struct ChoiceCard {
    id: ElementId,
    label: SharedString,
    /// Whether others can be selected at the same time.
    multiple: bool,
    selected: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl ChoiceCard {
    fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            multiple: false,
            selected: false,
            disabled: false,
            on_click: None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn format(id: impl Into<ElementId>, format: &Format, cx: &App) -> Self {
        Self::new(id, title(format)).child(format_details(format, cx))
    }

    pub fn video(id: impl Into<ElementId>, video: &Media, window: &Window, cx: &App) -> Self {
        let id = id.into();
        let thumbnail = ElementId::from((id.clone(), "thumbnail"));
        let theme = UiTheme::read(cx);
        Self::new(id, video.title.clone().unwrap_or_default())
            .p(theme.space(2.))
            .child(video_details(thumbnail, video, window, cx))
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The owner decides what a click changes.
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for ChoiceCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for ChoiceCard {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ChoiceCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let click = self.on_click.filter(|_| !self.disabled);
        if self.multiple {
            let card = Toggle::new(self.id)
                .pressed(self.selected)
                .disabled(self.disabled)
                .accessibility_label(self.label)
                .when_some(click, |card, click| {
                    card.on_change(move |_, _, window, cx| click(window, cx))
                });
            apply_style(
                decorate(card, self.selected, self.disabled, &theme),
                &self.style,
            )
            .children(self.children)
            .into_any_element()
        } else {
            let card = Radio::new(self.id)
                .checked(self.selected)
                .disabled(self.disabled)
                .accessibility_label(self.label)
                .when_some(click, |card, click| {
                    card.on_change(move |_, _, window, cx| click(window, cx))
                });
            apply_style(
                decorate(card, self.selected, self.disabled, &theme),
                &self.style,
            )
            .children(self.children)
            .into_any_element()
        }
    }
}

fn decorate<T: Styled + InteractiveElement>(
    card: T,
    selected: bool,
    disabled: bool,
    theme: &UiTheme,
) -> T {
    let colors = theme.colors;
    let (border, fill) = if selected {
        // Opaque, so that the shadow doesn't show through.
        (
            colors.primary,
            colors.background.blend(colors.primary.opacity(0.1)),
        )
    } else {
        (colors.border, colors.background)
    };
    let ring = theme.clone();
    let hover = colors.background.blend(colors.muted.opacity(0.7));
    let mut card = control_shadow(text::sm(card, theme), theme)
        .relative()
        .w_full()
        .flex()
        .items_start()
        .justify_start()
        .px(theme.space(3.))
        .py(theme.space(2.))
        .rounded(theme.radius.lg)
        .border_2()
        .border_color(border)
        .bg(fill)
        .text_color(colors.foreground)
        .focus_visible(move |style| focus::ring(style, &ring));
    if !disabled {
        card = card.hover(move |style| style.bg(hover));
    }
    disabled_style::interactive(card, disabled)
}

const UNKNOWN: &str = "unknown";

fn title(format: &Format) -> String {
    format.format.clone().unwrap_or_default()
}

fn size_and_bitrate(format: &Format) -> String {
    // yt-dlp reports 0 for what it doesn't know.
    let known = |value: Option<f64>, text: fn(f64) -> String| match value {
        Some(value) if value > 0. => text(value),
        _ => UNKNOWN.into(),
    };
    format!(
        "{} {}",
        known(format.filesize_approx, format::file_size),
        known(format.tbr, format::bitrate)
    )
}

fn container_and_codecs(format: &Format) -> String {
    let container = match format.ext.as_deref() {
        Some(ext) if !ext.is_empty() => ext.to_uppercase(),
        _ => UNKNOWN.into(),
    };
    let codecs: Vec<_> = [&format.vcodec, &format.acodec]
        .into_iter()
        .flatten()
        .filter(|codec| !codec.is_empty() && *codec != "none")
        .map(|codec| format::codec(codec))
        .collect();
    if codecs.is_empty() {
        container
    } else {
        format!("{container} ({})", codecs.join(" "))
    }
}

fn format_details(format: &Format, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let line = |content: String| {
        text::xs(div(), theme)
            .text_color(theme.colors.muted_foreground)
            .child(content)
    };
    let icons: &[LucideIcon] = match StreamKind::of(format) {
        Some(StreamKind::Combined) => &[LucideIcon::Video, LucideIcon::Music],
        Some(StreamKind::Video) => &[LucideIcon::Video],
        Some(StreamKind::Audio) => &[LucideIcon::Music],
        None => &[LucideIcon::File],
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(theme.space(1.))
        .child(title(format))
        .child(line(size_and_bitrate(format)))
        .child(line(container_and_codecs(format)))
        .child(
            div()
                .absolute()
                // Beyond the text, 8 px from the edges of the card.
                .right(-theme.space(1.))
                .bottom_0()
                .flex()
                .gap(theme.space(2.))
                .children(icons.iter().map(|icon| {
                    lucide(*icon)
                        .size(theme.space(3.))
                        .text_color(theme.colors.foreground)
                })),
        )
}

pub fn creator(video: &Media) -> &str {
    [&video.creator, &video.channel, &video.uploader]
        .into_iter()
        .flatten()
        .find(|name| !name.is_empty())
        .map_or(UNKNOWN, |name| name.as_str())
}

fn video_details(thumbnail: ElementId, video: &Media, window: &Window, cx: &App) -> Div {
    let theme = UiTheme::read(cx);
    let wide = window.viewport_size().width >= px(1280.);
    let duration = match video.duration_string.as_deref() {
        Some(duration) if !duration.is_empty() => format::duration_string(duration),
        _ => UNKNOWN.into(),
    };
    let small = || text::xs(div(), theme).text_color(theme.colors.muted_foreground);
    div()
        .w_full()
        .min_w_0()
        .flex()
        .gap(theme.space(2.))
        .child(
            div()
                .flex_none()
                .w(theme.space(if wide { 40. } else { 28. }))
                .child(Thumbnail::new(
                    thumbnail,
                    video.thumbnail.clone(),
                    ImageSize::Small,
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .mb(theme.space(1.))
                        .child(video.title.clone().unwrap_or_default()),
                )
                .child(
                    small()
                        .w_full()
                        .truncate()
                        .mb(theme.space(2.))
                        .child(creator(video).to_owned()),
                )
                .child(
                    small()
                        .flex()
                        .items_center()
                        .gap(theme.space(2.))
                        .child(
                            lucide(LucideIcon::Clock)
                                .size(theme.space(4.))
                                .text_color(theme.colors.muted_foreground),
                        )
                        .child(duration),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{Context, TestAppContext};

    fn format(value: serde_json::Value) -> Format {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_format_describes_itself() {
        let full = format(serde_json::json!({
            "format": "137 - 1080p", "ext": "mp4", "vcodec": "avc1.640028", "acodec": "mp4a.40.2",
            "filesize_approx": 190_000_000.0, "tbr": 2500.0,
        }));
        assert_eq!(title(&full), "137 - 1080p");
        assert_eq!(size_and_bitrate(&full), "181.20 MB 2.5 Mbps");
        assert_eq!(container_and_codecs(&full), "MP4 (AVC1 MP4A)");
    }

    #[test]
    fn missing_details_say_so() {
        let bare = format(serde_json::json!({ "vcodec": "none", "acodec": "opus", "tbr": 0 }));
        assert_eq!(size_and_bitrate(&bare), "unknown unknown");
        assert_eq!(container_and_codecs(&bare), "unknown (OPUS)");
        assert_eq!(container_and_codecs(&Format::default()), "unknown");
    }

    #[test]
    fn a_video_names_who_made_it() {
        let mut video = Media {
            uploader: Some("Uploader".into()),
            channel: Some("Channel".into()),
            ..Default::default()
        };
        assert_eq!(creator(&video), "Channel");
        video.channel = Some(String::new());
        assert_eq!(creator(&video), "Uploader");
        assert_eq!(creator(&Media::default()), "unknown");
    }

    #[derive(Default)]
    struct Host {
        clicks: Vec<&'static str>,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let host = cx.entity();
            let clicked = |id: &'static str| {
                let host = host.clone();
                move |_: &mut Window, cx: &mut App| {
                    host.update(cx, |host, _| host.clicks.push(id));
                }
            };
            let video = Media::default();
            div()
                .child(
                    ChoiceCard::format("radio", &Format::default(), cx).on_click(clicked("radio")),
                )
                .child(
                    ChoiceCard::video("video", &video, window, cx)
                        .multiple(true)
                        .selected(true)
                        .on_click(clicked("video")),
                )
                .child(
                    ChoiceCard::format("off", &Format::default(), cx)
                        .disabled(true)
                        .on_click(clicked("off")),
                )
        }
    }

    #[gpui_kit::test]
    fn cards_report_clicks_unless_disabled(cx: &mut TestAppContext) {
        use crate::backend::Loaded;
        use crate::state::{AppState, Environment};
        use crate::testing::FakeBackend;
        cx.update(|cx| {
            crate::theme::init(cx);
            AppState::install(FakeBackend::new(Loaded::default()), Environment::test(), cx);
        });
        let (host, cx) = cx.add_window_view(|_, _| Host::default());
        cx.update(|window, cx| {
            window.render_frame(cx);
            for id in ["radio", "video", "off"] {
                window.click(id, cx);
            }
        });
        assert_eq!(
            host.read_with(cx, |host, _| host.clicks.clone()),
            ["radio", "video"]
        );
    }
}
