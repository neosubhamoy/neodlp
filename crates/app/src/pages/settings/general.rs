use super::rows::{Set, panel, section, select, settings, status, switch, watch};
use crate::settings::save;
use crate::state::AppState;
use crate::ui::select::{Select, SelectState};
use crate::ui::slider::Slider;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, Subscription, Window};

const PREVIEW_FORMATS: [(&str, &str); 7] = [
    ("best", "Best Video + Best Audio"),
    ("2160", "Up to 2160p (4K)"),
    ("1440", "Up to 1440p"),
    ("1080", "Up to 1080p"),
    ("720", "Up to 720p"),
    ("480", "Up to 480p"),
    ("360", "Up to 360p"),
];

pub struct General {
    preview_format: Entity<SelectState>,
    _subscriptions: Vec<Subscription>,
}

impl General {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (preview_format, shown) = select(
            &PREVIEW_FORMATS,
            |s| &s.preview_format,
            |s, format| s.preview_format = format,
            window,
            cx,
        );
        let mut subscriptions = watch(cx);
        subscriptions.extend(shown);
        Self {
            preview_format,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for General {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        general(&self.preview_format, cx)
    }
}

fn general(preview_format: &Entity<SelectState>, cx: &App) -> Div {
    let values = settings(cx);
    let downloads = &values.downloads;
    let (parallel, retries) = (downloads.max_parallel_downloads, downloads.max_retries);
    let flatpak = AppState::get(cx).environment.flatpak;
    // Under Flatpak there is neither.
    let telemetry = (!flatpak).then(|| {
        section(
            "Telemetry and Sponsored Content",
            "Show sponsored content at a few places in the app and count active users, which helps \
             to keep NeoDLP free. Only the numbers of views, clicks and users are stored, nothing \
             about you",
            cx,
        )
        .child(switch(
            "telemetry-and-sponsored-content",
            "Telemetry and Sponsored Content",
            values.telemetry_and_sponsored_content,
            false,
            |s, on| s.telemetry_and_sponsored_content = on,
            cx,
        ))
    });
    panel(
        [
            section(
                "Max Parallel Downloads",
                "Set maximum number of allowed parallel downloads",
                cx,
            )
            .child(slider(
                "max-parallel-downloads",
                "Max Parallel Downloads",
                parallel,
                5,
                |s, count| s.downloads.max_parallel_downloads = count,
                cx,
            ))
            .child(status(
                format!("(Current: {parallel}) (Default: 2, Maximum: 5)"),
                cx,
            )),
            section(
                "Prefer Video Over Playlist",
                "Prefer only the video, if the URL refers to a video and a playlist",
                cx,
            )
            .child(switch(
                "prefer-video-over-playlist",
                "Prefer Video Over Playlist",
                downloads.prefer_video_over_playlist,
                false,
                |s, on| s.downloads.prefer_video_over_playlist = on,
                cx,
            )),
            section(
                "Strict Downloadablity Check",
                "Only show streams that are actualy downloadable, also check formats before \
                 downloading (high quality results, takes longer time to search)",
                cx,
            )
            .child(switch(
                "strict-downloadablity-check",
                "Strict Downloadablity Check",
                downloads.strict_downloadablity_check,
                false,
                |s, on| s.downloads.strict_downloadablity_check = on,
                cx,
            )),
            section(
                "Max Retries",
                "Set maximum number of retries for a download before giving up",
                cx,
            )
            .child(slider(
                "max-retries",
                "Max Retries",
                retries,
                100,
                |s, count| s.downloads.max_retries = count,
                cx,
            ))
            .child(status(
                format!("(Current: {retries}) (Default: 5, Maximum: 100)"),
                cx,
            )),
            section(
                "Preview Quality",
                "Choose which format is played when you play a video before downloading it. The best \
                 one available up to that size is used, always with the best audio (lower ones \
                 load faster)",
                cx,
            )
            .child(
                Select::new(preview_format)
                    .aria_label("Preview Quality")
                    .w(UiTheme::read(cx).space(57.5)),
            ),
            section(
                "Open Queue on Start",
                "Go to the queue page when you start a download, if disabled you stay on the page \
                 where you started it",
                cx,
            )
            .child(switch(
                "open-queue-on-start",
                "Open Queue on Start",
                values.open_queue_on_start,
                false,
                |s, on| s.open_queue_on_start = on,
                cx,
            )),
        ]
        .into_iter()
        .chain(telemetry)
        .chain([
            section(
                "Autostart",
                if flatpak {
                    "Start NeoDLP in the background when you log in to your computer (not \
                     available on flatpak)"
                } else {
                    "Start NeoDLP in the background when you log in to your computer, if disabled \
                     you have to start it yourself"
                },
                cx,
            )
            .child(switch(
                "autostart",
                "Autostart",
                values.autostart && !flatpak,
                flatpak,
                |s, on| s.autostart = on,
                cx,
            )),
            section(
                "Quit on Close",
                "Wheather to quit the app when the main window is closed, if disabled the app will \
                 keep running in the background and you can open the main window again from the \
                 system tray",
                cx,
            )
            .child(switch(
                "quit-on-close",
                "Quit on Close",
                values.quit_on_close,
                false,
                |s, on| s.quit_on_close = on,
                cx,
            )),
            section(
                "Aria2",
                "Use aria2c as external downloader (recommended only if you are experiancing too \
                 slow download speeds with native downloader, you need to install aria2 via \
                 homebrew if you are on macos to use this feature)",
                cx,
            )
            .child(switch(
                "aria2",
                "Aria2",
                downloads.use_aria2,
                downloads.use_custom_commands,
                |s, on| s.downloads.use_aria2 = on,
                cx,
            )),
        ]),
        cx,
    )
}

fn slider(
    id: &'static str,
    name: &'static str,
    value: u32,
    max: u32,
    set: Set<u32>,
    cx: &App,
) -> Slider {
    Slider::new(id)
        .aria_label(name)
        .w_full()
        .mt(-UiTheme::read(cx).space(1.5))
        .mb(UiTheme::read(cx).space(1.))
        .range(1., f64::from(max))
        .step(1.)
        .value(f64::from(value))
        .on_change(move |values, _, cx| {
            let value = values[0].round() as u32;
            save(move |settings| set(settings, value), cx)
        })
}
