use super::rows::{panel, section, setting_row, settings};
use crate::ui::theme::UiTheme;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div};

pub fn embedding(cx: &App) -> Div {
    let downloads = &settings(cx).downloads;
    let off = downloads.use_custom_commands;
    let gap = UiTheme::read(cx).space(3.);
    panel(
        [
            section(
                "Embed Metadata",
                "Wheather to embed metadata in video/audio files (info, chapters)",
                cx,
            )
            .child(
                setting_row(
                    "embed-video-metadata",
                    "Video",
                    downloads.embed_video_metadata,
                    off,
                    |s, on| s.downloads.embed_video_metadata = on,
                    cx,
                )
                .mb(gap),
            )
            .child(setting_row(
                "embed-audio-metadata",
                "Audio",
                downloads.embed_audio_metadata,
                off,
                |s, on| s.downloads.embed_audio_metadata = on,
                cx,
            )),
            section(
                "Embed Thumbnail",
                "Wheather to embed thumbnail in video/audio files (as cover art)",
                cx,
            )
            .child(
                setting_row(
                    "embed-video-thumbnail",
                    "Video",
                    downloads.embed_video_thumbnail,
                    off,
                    |s, on| s.downloads.embed_video_thumbnail = on,
                    cx,
                )
                .mb(gap),
            )
            .child(setting_row(
                "embed-audio-thumbnail",
                "Audio",
                downloads.embed_audio_thumbnail,
                off,
                |s, on| s.downloads.embed_audio_thumbnail = on,
                cx,
            )),
        ],
        cx,
    )
}
