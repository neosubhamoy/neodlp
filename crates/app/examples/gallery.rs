//! Every component in every colour scheme, to compare with the design:
//! `cargo run -p neodlp-app --example gallery -- [scheme] [light|dark] [dialog|confirm|update|changelog|toasts]`.
//! The last one is open from the start.

use futures::FutureExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui_icons::{LucideIcon, lucide};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, SharedString, Window, WindowBounds, WindowOptions};
use gpui_kit::{div, px, size};
use image::{Rgba, RgbaImage};
use neodlp_app::assets::Assets;
use neodlp_app::backend::{Backend, Loaded, Reply};
use neodlp_app::frame::update::UpdateDialog;
use neodlp_app::state::{AppState, Environment};
use neodlp_app::theme::{SCHEMES, show};
use neodlp_app::ui::alert::{Alert, AlertVariant};
use neodlp_app::ui::alert_dialog::{alert_dialog_action, alert_dialog_cancel, alert_dialog_with};
use neodlp_app::ui::badge::{Badge, BadgeVariant};
use neodlp_app::ui::button::{Button, ButtonSize, ButtonVariant};
use neodlp_app::ui::card::{card, card_content, card_description, card_header, card_title};
use neodlp_app::ui::checkbox::Checkbox;
use neodlp_app::ui::dialog::{
    DialogHandle, dialog_close, dialog_description, dialog_footer, dialog_header, dialog_popup,
    dialog_title, dialog_with,
};
use neodlp_app::ui::field::Field;
use neodlp_app::ui::input::{Input, InputState, TextareaState};
use neodlp_app::ui::label::label;
use neodlp_app::ui::progress::Progress;
use neodlp_app::ui::radio_group::{RadioGroup, RadioItem};
use neodlp_app::ui::select::{Select, SelectItem, SelectState};
use neodlp_app::ui::separator::Separator;
use neodlp_app::ui::skeleton::Skeleton;
use neodlp_app::ui::slider::Slider;
use neodlp_app::ui::spinner::Spinner;
use neodlp_app::ui::switch::Switch;
use neodlp_app::ui::tabs::{Tab, Tabs};
use neodlp_app::ui::textarea::Textarea;
use neodlp_app::ui::theme::UiTheme;
use neodlp_app::ui::toast::{Notice, ToastState};
use neodlp_app::ui::toggle_group::{ToggleGroup, ToggleGroupItem};
use neodlp_app::ui::tooltip::{AnchoredTooltip as _, text_tooltip};
use neodlp_app::widgets::choice_card::ChoiceCard;
use neodlp_app::widgets::number_input::NumberInput;
use neodlp_app::widgets::pagination_bar::pagination_bar;
use neodlp_app::widgets::sliding_button::SlidingButton;
use neodlp_core::announcements::Announcement;
use neodlp_core::detect::Detected;
use neodlp_core::downloader::manager::{Paths, StartParams};
use neodlp_core::integrations::Integration;
use neodlp_core::kv::KvPairs;
use neodlp_core::links::Browser;
use neodlp_core::logic::media::{Format, Media};
use neodlp_core::logic::paginate::Page;
use neodlp_core::preview::player::{Player, PreviewError};
use neodlp_core::settings::{ColorScheme, Settings, Theme};
use neodlp_core::sponsored::{Event, Placement, Slot};
use neodlp_core::tools::ytdlp::{Platform, UpdateOutcome};
use neodlp_core::updater::Release;
use neodlp_core::updater::install::Next;
use neodlp_core::websocket::WsStatus;
use serde_json::json;
use std::rc::Rc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |arg: &str| args.iter().any(|a| a == arg);
    let scheme = SCHEMES.into_iter().find(|scheme| has(&name(*scheme)));
    let scheme = scheme.unwrap_or_default();
    let dark = has("dark");
    let open = args.last().cloned().unwrap_or_default();

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx| {
            neodlp_app::theme::init(cx);
            let environment = Environment {
                platform: Platform::current(),
                flatpak: false,
                appimage: false,
                version: "0.0.0",
            };
            AppState::install(Rc::new(Pictures), environment, cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1360.), px(1000.)), cx)),
                ..Default::default()
            };
            let opening = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Gallery::new(scheme, dark, &open, window, cx))
            });
            opening.detach();
        });
}

fn name(scheme: ColorScheme) -> String {
    format!("{scheme:?}").to_lowercase()
}

/// Only has thumbnails: one that loads, one that fails and one that never arrives.
struct Pictures;

impl Backend for Pictures {
    fn thumbnail(&self, url: &str) -> Reply<Result<RgbaImage, String>> {
        match url {
            "wide" => std::future::ready(Ok(picture(640, 360))).boxed(),
            "tall" => std::future::ready(Ok(picture(360, 640))).boxed(),
            "missing" => std::future::ready(Err("404".into())).boxed(),
            _ => std::future::pending().boxed(),
        }
    }
    fn launch(&self) -> Reply<()> {
        unimplemented!()
    }
    fn load(&self) -> Reply<Result<Loaded, String>> {
        unimplemented!()
    }
    fn announcements(&self) -> Reply<Result<Vec<Announcement>, String>> {
        Box::pin(std::future::ready(Ok(Vec::new())))
    }
    fn sponsored(&self) -> Reply<Result<Vec<Placement>, String>> {
        Box::pin(std::future::ready(Ok(Vec::new())))
    }
    fn is_connected(&self) -> Reply<bool> {
        Box::pin(std::future::ready(true))
    }
    fn report_activity(&self, _: Option<&str>) -> Reply<Result<String, String>> {
        Box::pin(std::future::ready(Err("The gallery isn't counted".into())))
    }
    fn report_sponsored(&self, _: &str, _: Slot, _: Event) {}
    fn fetch_metadata(&self, _: &str) -> Reply<Result<Media, String>> {
        unimplemented!()
    }
    fn find_app_update(&self, _: &'static str) -> Reply<Result<Option<Release>, String>> {
        unimplemented!()
    }
    fn install_app_update(&self, _: UnboundedSender<f64>) -> Reply<Result<Next, String>> {
        unimplemented!()
    }
    fn cancel_metadata_fetch(&self) {
        unimplemented!()
    }
    fn preview(&self, _: &Media, _: bool) -> Reply<Result<Box<dyn Player>, PreviewError>> {
        unimplemented!()
    }
    fn start_download(&self, _: StartParams) -> Reply<Result<String, String>> {
        unimplemented!()
    }
    fn set_download_dir(&self, _: &str) {
        unimplemented!()
    }
    fn ytdlp_version(&self) -> Reply<Result<String, String>> {
        unimplemented!()
    }
    fn update_ytdlp(&self, _: String) -> Reply<Result<UpdateOutcome, String>> {
        unimplemented!()
    }
    fn register(&self) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn update_kv(&self, _: Box<dyn FnOnce(&mut KvPairs) + Send>) -> Reply<Result<KvPairs, String>> {
        unimplemented!()
    }
    fn update_settings(
        &self,
        _: Box<dyn FnOnce(&mut Settings) + Send>,
    ) -> Reply<Result<Settings, String>> {
        unimplemented!()
    }
    fn reset_settings(&self) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn sync_pot(&self) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn start_extension_server(&self) -> Reply<Result<WsStatus, String>> {
        unimplemented!()
    }
    fn stop_extension_server(&self) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn start_integration(&self, _: Integration) -> Reply<Result<WsStatus, String>> {
        unimplemented!()
    }
    fn stop_integration(&self, _: Integration) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn set_integration_port(&self, _: Integration, _: u16) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn renew_token(&self, _: Integration) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn set_extension_port(&self, _: u16) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn download_paths(&self, _: &str) -> Paths {
        Paths::default()
    }
    fn clean_temporary(&self) -> Reply<Result<usize, String>> {
        unimplemented!()
    }
    fn open_in(&self, _: Browser, _: &str) -> Reply<Result<(), String>> {
        unimplemented!()
    }
    fn pause_download(&self, _: &str) -> Reply<Result<(), String>> {
        std::future::ready(Ok(())).boxed()
    }
    fn resume_download(&self, _: &str) -> Reply<Result<(), String>> {
        std::future::ready(Ok(())).boxed()
    }
    fn cancel_download(&self, _: &str) -> Reply<Result<(), String>> {
        std::future::ready(Ok(())).boxed()
    }
    fn remove_download(&self, _: &str, _: bool) -> Reply<Result<(), String>> {
        std::future::ready(Ok(())).boxed()
    }
    fn file_exists(&self, _: &std::path::Path) -> Reply<bool> {
        std::future::ready(false).boxed()
    }
    fn detect(&self, _: &str) -> Reply<Result<Detected, String>> {
        unimplemented!()
    }
    fn detected(&self, _: &str) -> Option<Detected> {
        None
    }
    fn answer_extension(&self, _: u64, _: String) {
        unimplemented!()
    }
    fn shutdown(&self) -> Reply<()> {
        unimplemented!()
    }
    fn shutdown_blocking(&self) {
        unimplemented!()
    }
}

/// Orange on the left, blue on the right, so that swapped colours are noticed.
fn picture(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let across = (x * 255 / width) as u8;
        Rgba([255 - across, 140 - (y * 80 / height) as u8, across, 255])
    })
}

struct Gallery {
    scheme: ColorScheme,
    dark: bool,
    checked: bool,
    choice: SharedString,
    trim: Vec<f64>,
    single: f64,
    page: usize,
    input: Entity<InputState>,
    japanese: Entity<InputState>,
    invalid: Entity<InputState>,
    textarea: Entity<TextareaState>,
    select: Entity<SelectState>,
    number: Entity<NumberInput>,
    toasts: Entity<ToastState>,
    dialog: DialogHandle,
    confirm: DialogHandle,
    update: Entity<UpdateDialog>,
}

const CHANGELOG: &str = "### Changelog\n\n- **A new app**, written in Rust, that needs less memory\n- Videos can be \
    played before they are downloaded, with `mpv`\n- Updates only for systems that can run them, see \
    [the website](https://neodlp.neosubhamoy.com)\n\n### Notes\n\n> **Caution**\n>\n> Complete or cancel all \
    paused downloads before updating.\n\n1. One\n2. Two\n\n| Program | Version |\n| :-- | :-- |\n| yt-dlp | 2026.12 |";

impl Gallery {
    fn new(
        scheme: ColorScheme,
        dark: bool,
        open: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = |value: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Enter a URL"));
            input.update(cx, |input, cx| input.set_value(value, window, cx));
            input
        };
        if ["update", "changelog"].contains(&open) {
            AppState::get(cx).tools.update(cx, |tools, _| {
                tools.app_update = Some(Release {
                    version: "1.0.0".into(),
                    notes: CHANGELOG.into(),
                });
                tools.reading_changelog = open == "changelog";
                tools.installing = (open == "update").then_some(42.5);
            });
        }
        let gallery = Self {
            scheme,
            dark,
            checked: true,
            choice: "selective".into(),
            trim: vec![90., 754.],
            single: 2.,
            page: 5,
            input: text("", window, cx),
            japanese: text("音楽のサンプル – 한국어 中文", window, cx),
            invalid: text("not a link", window, cx),
            textarea: cx.new(|cx| TextareaState::new(window, cx).placeholder("One per line")),
            select: cx.new(|cx| {
                let items = ["Auto", "MP4", "WEBM", "MKV"].map(|item| SelectItem::new(item, item));
                SelectState::new(items, window, cx)
            }),
            number: cx.new(|cx| {
                let mut number = NumberInput::new("Trim start", 754., window, cx);
                number.set_range(1., 754., cx);
                number
            }),
            toasts: cx.new(ToastState::new),
            dialog: DialogHandle::new(open == "dialog"),
            confirm: DialogHandle::new(open == "confirm"),
            update: cx.new(|cx| UpdateDialog::new(window, cx)),
        };
        gallery.select.update(cx, |select, cx| {
            select.set_value(Some("MP4".into()), window, cx);
        });
        if open == "toasts" {
            gallery.toast_all(cx);
        }
        gallery.apply(cx);
        gallery
    }

    fn apply(&self, cx: &mut App) {
        let theme = if self.dark { Theme::Dark } else { Theme::Light };
        show(theme, self.scheme, cx);
    }

    fn toast_all(&self, cx: &mut App) {
        self.toasts.update(cx, |toasts, cx| {
            let text = "Opening the file with default app.";
            for (id, notice) in [
                ("error", Notice::error("Download Failed")),
                ("success", Notice::success("Download Completed")),
                ("info", Notice::info("Opening file")),
            ] {
                toasts.push(id, notice.description(text).persistent(), cx);
            }
        });
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let schemes = SCHEMES.map(|scheme| {
            Button::new(SharedString::from(name(scheme)))
                .size(ButtonSize::Sm)
                .variant(if scheme == self.scheme {
                    ButtonVariant::Default
                } else {
                    ButtonVariant::Outline
                })
                .label(name(scheme))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.scheme = scheme;
                    this.apply(cx);
                }))
        });
        row().children(schemes).child(
            Button::new("mode")
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .label("Light / dark")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.dark = !this.dark;
                    this.apply(cx);
                })),
        )
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let variants = [
            ButtonVariant::Default,
            ButtonVariant::Outline,
            ButtonVariant::Secondary,
            ButtonVariant::Ghost,
            ButtonVariant::Destructive,
            ButtonVariant::Link,
        ];
        let sizes = [
            ButtonSize::Xs,
            ButtonSize::Sm,
            ButtonSize::Default,
            ButtonSize::Lg,
        ];
        let dialog = self.dialog.clone();
        let confirm = self.confirm.clone();
        let arrow = lucide(LucideIcon::ArrowRight)
            .size(px(16.))
            .text_color(UiTheme::read(cx).colors.primary_foreground);
        section("Buttons and badges")
            .child(row().children(variants.map(|variant| {
                Button::new(SharedString::from(format!("{variant:?}")))
                    .variant(variant)
                    .icon(LucideIcon::Play)
                    .label(format!("{variant:?}"))
            })))
            .child(
                row()
                    .children(sizes.map(|size| {
                        Button::new(SharedString::from(format!("{size:?}")))
                            .size(size)
                            .label(format!("{size:?}"))
                    }))
                    .child(
                        Button::new("icon")
                            .size(ButtonSize::Icon)
                            .variant(ButtonVariant::Outline)
                            .icon(LucideIcon::Settings)
                            .anchored_tooltip(|_, cx| text_tooltip("A tooltip".into(), cx)),
                    )
                    .child(Button::new("disabled").disabled(true).label("Disabled")),
            )
            .child(
                row().children(
                    [
                        BadgeVariant::Default,
                        BadgeVariant::Secondary,
                        BadgeVariant::Destructive,
                        BadgeVariant::Outline,
                    ]
                    .map(|variant| Badge::new(format!("{variant:?}")).variant(variant)),
                ),
            )
            .child(
                row()
                    .child(
                        Button::new("open-dialog")
                            .variant(ButtonVariant::Outline)
                            .label("Dialog")
                            .on_click(move |_, window, cx| dialog.open(window, cx)),
                    )
                    .child(
                        Button::new("open-confirm")
                            .variant(ButtonVariant::Outline)
                            .label("Alert dialog")
                            .on_click(move |_, window, cx| confirm.open(window, cx)),
                    )
                    .child(
                        Button::new("open-toasts")
                            .variant(ButtonVariant::Outline)
                            .label("Toasts")
                            .on_click(cx.listener(|this, _, _, cx| this.toast_all(cx))),
                    ),
            )
            .child(
                row().child(
                    SlidingButton::new("sliding", row().child(arrow).child("Get Now"), |_, _| {})
                        .child("Get Chrome Extension")
                        .child(div().text_xs().child("from Chrome Web Store")),
                ),
            )
    }

    fn fields(&self) -> Div {
        section("Fields")
            .child(Input::new(&self.input).aria_label("URL"))
            .child(Input::new(&self.japanese).aria_label("Title"))
            .child(
                Field::from_control("invalid", Input::new(&self.invalid))
                    .label("Proxy")
                    .error("Enter a valid URL"),
            )
            .child(Input::new(&self.input).aria_label("Off").disabled(true))
            .child(Textarea::new(&self.textarea).aria_label("Commands"))
            .child(self.number.clone())
            .child(Select::new(&self.select).aria_label("Format"))
    }

    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let choose = |value: &SharedString, this: &mut Self, cx: &mut Context<Self>| {
            this.choice = value.clone();
            cx.notify();
        };
        let toggle = cx.listener(|this, checked: &bool, _, cx| {
            this.checked = *checked;
            cx.notify();
        });
        let toggle = Rc::new(toggle);
        let (switch, check) = (toggle.clone(), toggle);
        section("Controls")
            .child(
                row()
                    .child(
                        Switch::new("switch")
                            .checked(self.checked)
                            .on_change(move |value, window, cx| switch(value, window, cx)),
                    )
                    .child(label("Switch", cx))
                    .child(Switch::new("switch-off"))
                    .child(Switch::new("switch-disabled").checked(true).disabled(true))
                    .child(
                        Checkbox::new("check")
                            .checked(self.checked)
                            .on_change(move |value, window, cx| check(value, window, cx)),
                    )
                    .child(label("Checkbox", cx))
                    .child(Checkbox::new("check-off")),
            )
            .child(
                RadioGroup::new("radio")
                    .value(self.choice.clone())
                    .item(RadioItem::new("radio-a", "selective").label("Selective"))
                    .item(RadioItem::new("radio-b", "combine").label("Combine"))
                    .on_change(cx.listener(move |this, value, _, cx| choose(value, this, cx))),
            )
            .child(
                row().child(
                    Tabs::new("tabs")
                        .selected(self.choice.clone())
                        .item(Tab::new("tab-a", "selective", "Selective"))
                        .item(Tab::new("tab-b", "combine", "Combine"))
                        .on_change(cx.listener(move |this, value, _, cx| choose(value, this, cx))),
                ),
            )
            .child(
                row().child(
                    ToggleGroup::new("toggles")
                        .value([self.choice.clone()])
                        .item(ToggleGroupItem::new("toggle-a", "selective").child("Selective"))
                        .item(ToggleGroupItem::new("toggle-b", "combine").child("Combine"))
                        .on_change(cx.listener(move |this, values: &[SharedString], _, cx| {
                            if let Some(value) = values.first() {
                                choose(value, this, cx);
                            }
                        })),
                ),
            )
            .child(
                Slider::new("trim")
                    .range(0., 754.)
                    .min_gap(1.)
                    .values(self.trim.clone())
                    .on_change(cx.listener(|this, values: &[f64], _, cx| {
                        this.trim = values.to_vec();
                        cx.notify();
                    })),
            )
            .child(
                Slider::new("single")
                    .range(1., 5.)
                    .value(self.single)
                    .on_change(cx.listener(|this, values: &[f64], _, cx| {
                        this.single = values[0];
                        cx.notify();
                    })),
            )
            .child(Progress::new("progress").value(40.))
            .child(Progress::new("indeterminate").indeterminate())
            .child(
                row()
                    .child(Spinner::new("spinner"))
                    .child(Skeleton::new("skeleton").w(px(200.)))
                    .child(Separator::new("separator").w(px(80.))),
            )
    }

    fn surfaces(&self, cx: &mut Context<Self>) -> Div {
        section("Surfaces")
            .child(
                Alert::new("alert")
                    .icon(LucideIcon::CircleAlert)
                    .title("Heads up")
                    .description("Custom commands replace the other options."),
            )
            .child(
                Alert::new("alert-destructive")
                    .variant(AlertVariant::Destructive)
                    .title("Something went wrong")
                    .description("The server could not be started."),
            )
            .child(
                card(cx)
                    .child(
                        card_header(cx)
                            .child(card_title(cx).child("Update Available"))
                            .child(card_description(cx).child("Version 1.0.0 is ready.")),
                    )
                    .child(
                        card_content(cx)
                            .child(Input::new(&self.input).aria_label("URL"))
                            .child(Button::new("update").label("Update")),
                    ),
            )
    }

    fn cards(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let format = |format: &str, video: &str, audio: &str| -> Format {
            serde_json::from_value(json!({
                "format": format, "ext": "mp4", "vcodec": video, "acodec": audio,
                "filesize_approx": 190_000_000.0, "tbr": 2500.0,
            }))
            .unwrap_or_default()
        };
        let video = |title: &str, thumbnail: &str| Media {
            title: Some(title.into()),
            channel: Some("Sample Channel".into()),
            thumbnail: Some(thumbnail.into()),
            duration_string: Some("12:34".into()),
            ..Default::default()
        };
        let both = format("18 - 360p", "avc1.4", "mp4a.40");
        let picture = format("137 - 1080p", "avc1.4", "none");
        let sound = format("140 - medium", "none", "mp4a.40");
        let select = {
            let this = cx.entity();
            move |page, _: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    this.page = page;
                    cx.notify();
                })
            }
        };
        section("Formats, videos and pages")
            .child(ChoiceCard::format("both", &both, cx))
            .child(ChoiceCard::format("picture", &picture, cx).selected(true))
            .child(ChoiceCard::format("sound", &sound, cx).disabled(true))
            .child(
                ChoiceCard::video("wide", &video("Sample video", "wide"), window, cx)
                    .selected(true),
            )
            .child(ChoiceCard::video(
                "tall",
                &video(
                    "音楽のサンプル – a long title that has to be cut off",
                    "tall",
                ),
                window,
                cx,
            ))
            .child(ChoiceCard::video(
                "missing",
                &video("No thumbnail", "missing"),
                window,
                cx,
            ))
            .child(ChoiceCard::video(
                "loading",
                &video("Loading", "loading"),
                window,
                cx,
            ))
            .child(pagination_bar(&Page::new(9, self.page, 1), select, cx))
    }

    fn dialogs(&self, window: &mut Window, cx: &mut App) -> Div {
        let dialog = dialog_with(
            "dialog",
            &self.dialog,
            |_, cx| {
                dialog_popup("dialog-popup", "Trimmer", cx)
                    .child(
                        dialog_header(cx)
                            .child(dialog_title("dialog-title", cx).child("Trimmer"))
                            .child(
                                dialog_description("dialog-description", cx)
                                    .child("Partially download selected media segment"),
                            ),
                    )
                    .child(Slider::new("dialog-slider").value(50.))
                    .child(
                        dialog_footer(cx)
                            .child(
                                Button::new("cancel")
                                    .variant(ButtonVariant::Outline)
                                    .label("Cancel"),
                            )
                            .child(Button::new("save").label("Save")),
                    )
                    .child(dialog_close("dialog-close", cx))
            },
            window,
            cx,
        );
        let confirm = alert_dialog_with(
            "confirm",
            &self.confirm,
            |_, cx| {
                dialog_popup("confirm-popup", "Remove from library?", cx)
                    .max_w(px(512.))
                    .child(
                        dialog_header(cx)
                            .child(
                                dialog_title("confirm-title", cx)
                                    .text_lg()
                                    .child("Remove from library?"),
                            )
                            .child(
                                dialog_description("confirm-description", cx)
                                    .child("This removes the download from the library."),
                            ),
                    )
                    .child(
                        dialog_footer(cx)
                            .child(alert_dialog_cancel("no").child("Cancel"))
                            .child(alert_dialog_action("yes").child("Remove")),
                    )
            },
            window,
            cx,
        );
        div().child(dialog).child(confirm)
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = UiTheme::read(cx).clone();
        let column = || div().flex_1().min_w_0().flex().flex_col().gap(px(24.));
        div()
            .size_full()
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .font_family(theme.fonts.body.clone())
            .text_sm()
            .child(
                div()
                    .id("page")
                    .size_full()
                    .overflow_y_scroll()
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(self.header(cx))
                    .child(
                        div()
                            .flex()
                            .gap(px(32.))
                            .child(column().child(self.buttons(cx)).child(self.surfaces(cx)))
                            .child(column().child(self.fields()).child(self.controls(cx)))
                            .child(column().child(self.cards(window, cx))),
                    ),
            )
            .child(self.dialogs(window, cx))
            .child(self.update.clone())
            .child(self.toasts.clone())
    }
}

fn section(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(div().text_lg().child(title))
}

fn row() -> Div {
    div().flex().flex_wrap().items_center().gap(px(8.))
}
