use super::rows::{Set, panel, section, settings, status, switch};
use crate::settings::save;
use crate::ui::slider::Slider;
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div};

pub fn general(cx: &App) -> Div {
    let values = settings(cx);
    let downloads = &values.downloads;
    let (parallel, retries) = (downloads.max_parallel_downloads, downloads.max_retries);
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
        ],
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
