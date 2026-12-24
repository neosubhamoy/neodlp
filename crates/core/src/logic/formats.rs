//! Sorting formats, and finding the ones that several playlist videos share.

use super::media::{Format, Media, Subtitles};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Audio,
    Video,
    /// Video with sound.
    Combined,
}

impl StreamKind {
    /// `None` for anything without sound or picture, such as storyboards.
    pub fn of(format: &Format) -> Option<Self> {
        fn present(value: &Option<String>) -> bool {
            let value = value.as_deref().unwrap_or("").to_lowercase();
            !["none", "n/a", "-", ""].contains(&value.as_str())
        }
        let video = present(&format.video_ext) || present(&format.vcodec);
        let audio = present(&format.audio_ext) || present(&format.acodec);
        match (video, audio) {
            (true, true) => Some(Self::Combined),
            (true, false) => Some(Self::Video),
            (false, true) => Some(Self::Audio),
            (false, false) => None,
        }
    }
}

/// Highest first; formats without a bitrate go last, in their original order.
pub fn sort_by_bitrate(formats: &mut [Format]) {
    formats.sort_by(|a, b| match (a.tbr, b.tbr) {
        (Some(a), Some(b)) => b.total_cmp(&a),
        (a, b) => b.is_some().cmp(&a.is_some()),
    });
}

/// The playlist videos at the given 1-based positions, in that order.
fn selected<'a>(playlist: &'a Media, positions: &'a [u32]) -> impl Iterator<Item = &'a Media> {
    positions.iter().filter_map(|position| playlist.entry(*position))
}

/// `None` unless every format has the value.
fn total(formats: &[&Format], value: fn(&Format) -> Option<f64>) -> Option<f64> {
    formats.iter().map(|format| value(format)).sum()
}

fn with_totals(base: Format, formats: &[&Format]) -> Format {
    Format {
        filesize_approx: total(formats, |f| f.filesize_approx),
        tbr: total(formats, |f| f.tbr),
        ..base
    }
}

/// The formats that all the selected videos have, with sizes and bitrates added up.
pub fn common_formats(playlist: &Media, positions: &[u32]) -> Vec<Format> {
    let videos: Vec<_> = selected(playlist, positions).filter(|video| !video.formats.is_empty()).collect();
    let [first, others @ ..] = videos.as_slice() else { return Vec::new() };
    if others.is_empty() {
        return first.formats.clone();
    }
    let mut common: Vec<Format> = Vec::new();
    for format in &first.formats {
        if common.iter().any(|known| known.format_id == format.format_id) {
            continue;
        }
        let same: Option<Vec<&Format>> = videos
            .iter()
            .map(|video| video.formats.iter().find(|other| other.format_id == format.format_id))
            .collect();
        if let Some(same) = same {
            common.push(with_totals(format.clone(), &same));
        }
    }
    common
}

/// What yt-dlp would choose for the selected videos, as one format.
pub fn merged_best(playlist: &Media, positions: &[u32]) -> Option<Format> {
    let best: Vec<&Format> =
        selected(playlist, positions).filter_map(|video| video.requested_downloads.first()).collect();
    let [first, others @ ..] = best.as_slice() else { return None };
    let first = (*first).clone();
    if others.is_empty() {
        return Some(first);
    }
    if others.iter().all(|other| other.format_id == first.format_id) {
        return Some(with_totals(first, &best));
    }
    let auto = || Some("auto".to_string());
    let mixed = Format {
        format_id: "best".into(),
        format: Some("Best Quality (Auto)".into()),
        format_note: auto(),
        ext: auto(),
        resolution: auto(),
        dynamic_range: auto(),
        vcodec: auto(),
        acodec: auto(),
        video_ext: auto(),
        audio_ext: auto(),
        ..Format::default()
    };
    Some(with_totals(mixed, &best))
}

/// The languages that all the selected videos have. Videos without any information don't count.
pub fn common_subtitles(
    playlist: &Media,
    positions: &[u32],
    subtitles: fn(&Media) -> Option<&Subtitles>,
) -> Subtitles {
    let videos: Vec<_> = selected(playlist, positions).filter_map(subtitles).collect();
    let [first, others @ ..] = videos.as_slice() else { return Subtitles::new() };
    let mut common = (*first).clone();
    common.retain(|language, _| others.iter().all(|video| video.contains_key(language)));
    common
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::media::Media;
    use serde_json::{json, Value};

    fn format(value: Value) -> Format {
        serde_json::from_value(value).unwrap()
    }

    fn ids(formats: &[Format]) -> Vec<&str> {
        formats.iter().map(|f| f.format_id.as_str()).collect()
    }

    fn playlist(entries: Value) -> Media {
        Media::from_json(&json!({"_type": "playlist", "entries": entries}))
    }

    #[test]
    fn streams_are_classified_by_codec_or_extension() {
        let kind = |v| StreamKind::of(&format(v));
        assert_eq!(kind(json!({"vcodec": "avc1", "acodec": "mp4a"})), Some(StreamKind::Combined));
        assert_eq!(kind(json!({"vcodec": "avc1", "acodec": "none"})), Some(StreamKind::Video));
        assert_eq!(kind(json!({"vcodec": "none", "acodec": "opus"})), Some(StreamKind::Audio));
        assert_eq!(kind(json!({"vcodec": "NONE", "audio_ext": "m4a"})), Some(StreamKind::Audio));
        assert_eq!(kind(json!({"video_ext": "mp4", "audio_ext": "none"})), Some(StreamKind::Video));
        assert_eq!(kind(json!({"ext": "mhtml", "vcodec": "n/a", "acodec": "-"})), None);
    }

    #[test]
    fn sorting_puts_the_highest_bitrate_first_and_unknown_ones_last() {
        let mut formats = vec![
            format(json!({"format_id": "x"})),
            format(json!({"format_id": "a", "tbr": 100})),
            format(json!({"format_id": "y"})),
            format(json!({"format_id": "c", "tbr": 500})),
        ];
        sort_by_bitrate(&mut formats);
        assert_eq!(ids(&formats), ["c", "a", "x", "y"]);
    }

    #[test]
    fn common_formats_are_shared_by_every_selected_video_with_summed_sizes() {
        let p = playlist(json!([
            {"formats": [{"format_id": "1", "filesize_approx": 10, "tbr": 1}, {"format_id": "2", "filesize_approx": 5, "tbr": 2}]},
            {"formats": [{"format_id": "2", "filesize_approx": 7}, {"format_id": "3"}]},
            {"formats": [{"format_id": "9"}]},
        ]));
        let common = common_formats(&p, &[1, 2]);
        assert_eq!(ids(&common), ["2"]);
        assert_eq!(common[0].filesize_approx, Some(12.0));
        assert_eq!(common[0].tbr, None, "one video doesn't know it");
        assert_eq!(ids(&common_formats(&p, &[1])), ["1", "2"], "a single video keeps all its formats");
        assert!(common_formats(&p, &[1, 3]).is_empty());
        assert!(common_formats(&p, &[]).is_empty());
        assert_eq!(ids(&common_formats(&p, &[1, 99])), ["1", "2"], "missing videos are ignored");
    }

    #[test]
    fn the_best_format_of_several_videos_is_merged() {
        let p = playlist(json!([
            {"requested_downloads": [{"format_id": "a+b", "ext": "webm", "filesize_approx": 10, "tbr": 1, "fps": 30}]},
            {"requested_downloads": [{"format_id": "a+b", "ext": "webm", "filesize_approx": 20, "tbr": 2}]},
            {"requested_downloads": [{"format_id": "z", "ext": "mp4", "filesize_approx": 5}]},
            {"title": "nothing requested"},
        ]));
        let same = merged_best(&p, &[1, 2]).unwrap();
        assert_eq!((same.format_id.as_str(), same.ext.as_deref()), ("a+b", Some("webm")));
        assert_eq!((same.filesize_approx, same.tbr), (Some(30.0), Some(3.0)));

        let mixed = merged_best(&p, &[1, 3]).unwrap();
        assert_eq!(mixed.format_id, "best");
        assert_eq!(mixed.format.as_deref(), Some("Best Quality (Auto)"));
        for auto in [&mixed.format_note, &mixed.ext, &mixed.resolution, &mixed.dynamic_range, &mixed.vcodec,
            &mixed.acodec, &mixed.video_ext, &mixed.audio_ext] {
            assert_eq!(auto.as_deref(), Some("auto"));
        }
        assert_eq!((mixed.fps, mixed.filesize_approx, mixed.tbr), (None, Some(15.0), None));

        assert_eq!(merged_best(&p, &[3]).unwrap().format_id, "z");
        assert_eq!(merged_best(&p, &[3, 4]).unwrap().format_id, "z");
        assert!(merged_best(&p, &[4]).is_none());
        assert!(merged_best(&p, &[]).is_none());
    }

    #[test]
    fn common_subtitles_keep_the_first_videos_data() {
        let p = playlist(json!([
            {"subtitles": {"en": [{"name": "English"}], "de": [{"name": "German"}]},
             "automatic_captions": {"en-orig": [{"name": "English"}]}},
            {"subtitles": {"en": [{"name": "Other"}], "fr": []}, "automatic_captions": {"fr-orig": []}},
            {"subtitles": {}},
        ]));
        let common = common_subtitles(&p, &[1, 2], |m| m.subtitles.as_ref());
        assert_eq!(common.keys().collect::<Vec<_>>(), ["en"]);
        assert_eq!(common["en"][0].name.as_deref(), Some("English"));
        assert_eq!(common_subtitles(&p, &[1], |m| m.subtitles.as_ref()).len(), 2);
        assert!(common_subtitles(&p, &[1, 2], |m| m.automatic_captions.as_ref()).is_empty());
        assert!(common_subtitles(&p, &[1, 3], |m| m.subtitles.as_ref()).is_empty(), "the third video has none");
        assert_eq!(
            common_subtitles(&p, &[1, 3], |m| m.automatic_captions.as_ref()).len(),
            1,
            "the third video says nothing about captions, so it doesn't count"
        );
        assert!(common_subtitles(&p, &[], |m| m.subtitles.as_ref()).is_empty());
    }
}
