use super::rows::{choices, panel, section, settings, switch};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div};

pub fn formats(cx: &App) -> Div {
    let downloads = &settings(cx).downloads;
    let off = downloads.use_custom_commands;
    panel(
        [
            section(
                "Video Format",
                "Choose in which format the final video file will be saved",
                cx,
            )
            .child(choices(
                "video-format",
                "Video Format",
                &[
                    ("auto", "Auto (Default)"),
                    ("mp4", "MP4"),
                    ("webm", "WEBM"),
                    ("mkv", "MKV"),
                ],
                &downloads.video_format,
                off,
                |s, format| s.downloads.video_format = format,
                cx,
            )),
            section(
                "Audio Format",
                "Choose in which format the final audio file will be saved",
                cx,
            )
            .child(choices(
                "audio-format",
                "Audio Format",
                &[
                    ("auto", "Auto (Default)"),
                    ("m4a", "M4A"),
                    ("opus", "OPUS"),
                    ("mp3", "MP3"),
                ],
                &downloads.audio_format,
                off,
                |s, format| s.downloads.audio_format = format,
                cx,
            )),
            section(
                "Always Re-Encode Video",
                "Instead of remuxing (simple container change) always re-encode the video to the \
                 target format with best compatible codecs (better compatibility, takes longer \
                 processing time)",
                cx,
            )
            .child(switch(
                "always-reencode-video",
                "Always Re-Encode Video",
                downloads.always_reencode_video,
                off,
                |s, on| s.downloads.always_reencode_video = on,
                cx,
            )),
        ],
        cx,
    )
}
