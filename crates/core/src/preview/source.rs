//! Which streams to play for a preview.

use crate::logic::media::{Format, Media};
use std::cmp::Reverse;
use url::Url;

/// Enough for a player of this size.
const MAX_HEIGHT: f64 = 480.;
/// Streams that expire this soon aren't worth starting, in seconds.
const MIN_LIFETIME: i64 = 5 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Has the sound as well, unless there is `audio`.
    pub video: String,
    pub audio: Option<String>,
    pub headers: Vec<(String, String)>,
}

impl Source {
    /// `None` if nothing can be played, or not for much longer. `now` is in seconds since 1970.
    pub fn find(media: &Media, now: i64) -> Option<Self> {
        let formats: Vec<_> = media.formats.iter().filter(|format| is_playable(format, now)).collect();
        let videos = || formats.iter().copied().filter(|format| has(&format.vcodec));
        let sound = |format: &&Format| has(&format.acodec);

        if let Some(both) = videos().filter(sound).filter(|format| short_side(format) <= MAX_HEIGHT).max_by_key(rank) {
            return Some(Self::new(both, None));
        }
        let audio = formats
            .iter()
            .copied()
            .filter(sound)
            .filter(|format| !has(&format.vcodec))
            .max_by_key(|format| (whole(format.language_preference), whole(format.tbr)));
        let video = videos()
            .filter(|format| short_side(format) <= MAX_HEIGHT)
            .max_by_key(rank)
            .or_else(|| videos().min_by_key(|format| (whole(Some(short_side(format))), Reverse(rank(format)))))?;
        Some(Self::new(video, audio.filter(|_| !has(&video.acodec))))
    }

    fn new(video: &Format, audio: Option<&Format>) -> Self {
        Self {
            video: video.url.clone().unwrap_or_default(),
            audio: audio.and_then(|format| format.url.clone()),
            headers: video.http_headers.iter().map(|(name, value)| (name.clone(), value.clone())).collect(),
        }
    }
}

fn has(codec: &Option<String>) -> bool {
    codec.as_deref().is_some_and(|codec| codec != "none")
}

/// For sorting.
fn whole(number: Option<f64>) -> i64 {
    number.unwrap_or(0.) as i64
}

fn short_side(format: &Format) -> f64 {
    let height = format.height.unwrap_or(f64::MAX);
    format.width.map_or(height, |width| width.min(height))
}

/// Higher is better among the videos that are small enough.
fn rank(format: &&Format) -> (i64, bool, u8) {
    let codec = format.vcodec.as_deref().unwrap_or_default();
    // The easiest to decode. Previews don't use the graphics card for that.
    let codec = match codec.get(..4) {
        Some("avc1") => 2,
        Some("vp09") => 1,
        _ if codec.starts_with("vp9") => 1,
        _ => 0,
    };
    (whole(Some(short_side(format))), format.protocol.as_deref() == Some("https"), codec)
}

fn is_playable(format: &Format, now: i64) -> bool {
    let protocol = matches!(format.protocol.as_deref(), Some("http" | "https" | "m3u8" | "m3u8_native"));
    let drm = format.has_drm.as_bool().unwrap_or(false);
    let Some(url) = format.url.as_deref().and_then(|url| Url::parse(url).ok()) else { return false };
    protocol
        && !drm
        && matches!(url.scheme(), "http" | "https")
        && expiry(&url).is_none_or(|expiry| expiry > now + MIN_LIFETIME)
}

/// YouTube's addresses say how long they work: `?expire=<time>`, or `/expire/<time>/` in playlists.
fn expiry(url: &Url) -> Option<i64> {
    let query = url.query_pairs().find(|(name, _)| name == "expire").map(|(_, value)| value.into_owned());
    let in_path = || {
        let mut parts = url.path_segments()?.skip_while(|part| *part != "expire");
        parts.nth(1).map(ToOwned::to_owned)
    };
    query.or_else(in_path)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const NOW: i64 = 1_800_000_000;

    fn format(id: &str, height: u32, vcodec: &str, acodec: &str) -> Value {
        json!({
            "format_id": id, "url": format!("https://v.example/{id}?expire={}", NOW + 20_000),
            "protocol": "https", "width": height * 16 / 9, "height": height,
            "vcodec": vcodec, "acodec": acodec, "tbr": 100,
            "http_headers": {"User-Agent": "Test"},
        })
    }

    fn audio(id: &str, tbr: u32, language_preference: i32) -> Value {
        json!({
            "format_id": id, "url": format!("https://a.example/{id}"), "protocol": "https",
            "vcodec": "none", "acodec": "opus", "tbr": tbr, "language_preference": language_preference,
        })
    }

    fn find(formats: Vec<Value>) -> Option<Source> {
        Source::find(&Media::from_json(&json!({"_type": "video", "formats": formats})), NOW)
    }

    /// The ids of what is played.
    fn chosen(formats: Vec<Value>) -> (String, Option<String>) {
        let id = |url: &str| Url::parse(url).unwrap().path().trim_start_matches('/').to_owned();
        let source = find(formats).expect("nothing can be played");
        (id(&source.video), source.audio.as_deref().map(id))
    }

    #[test]
    fn one_stream_with_both_is_preferred() {
        let formats = vec![
            audio("140", 128, 0),
            format("135", 480, "avc1", "none"),
            format("18", 360, "avc1", "mp4a"),
            format("22", 720, "avc1", "mp4a"),
        ];
        assert_eq!(chosen(formats), ("18".into(), None));
    }

    #[test]
    fn video_and_sound_can_be_separate() {
        let formats = vec![
            audio("140", 128, 0),
            format("134", 360, "avc1", "none"),
            format("397", 480, "av01", "none"),
            format("135", 480, "avc1", "none"),
            format("136", 720, "avc1", "none"),
        ];
        assert_eq!(chosen(formats), ("135".into(), Some("140".into())), "the easiest to decode");
    }

    #[test]
    fn the_original_language_beats_the_better_sound() {
        let video = format("135", 480, "avc1", "none");
        let formats = vec![video, audio("dubbed", 256, -1), audio("low", 48, 10), audio("original", 128, 10)];
        assert_eq!(chosen(formats).1.as_deref(), Some("original"));
    }

    #[test]
    fn a_silent_or_a_large_video_is_better_than_none() {
        assert_eq!(chosen(vec![format("160", 144, "avc1", "none")]), ("160".into(), None));
        let large = vec![format("313", 2160, "vp9", "none"), format("136", 720, "avc1", "none")];
        assert_eq!(chosen(large), ("136".into(), None));
    }

    /// Their long side is the height.
    #[test]
    fn upright_videos_are_measured_by_their_short_side() {
        let mut upright = format("18", 640, "avc1", "mp4a");
        upright["width"] = 360.into();
        assert_eq!(chosen(vec![format("tiny", 144, "avc1", "mp4a"), upright]).0, "18");
    }

    #[test]
    fn plain_files_start_faster_than_playlists_of_segments() {
        let mut hls = format("93", 360, "avc1", "mp4a");
        hls["protocol"] = "m3u8_native".into();
        assert_eq!(chosen(vec![format("18", 360, "avc1", "mp4a"), hls.clone()]).0, "18");
        assert_eq!(chosen(vec![hls]).0, "93");
    }

    #[test]
    fn what_cannot_be_played_is_left_out() {
        let with = |key: &str, value: Value| {
            let mut format = format("x", 360, "avc1", "mp4a");
            format[key] = value;
            find(vec![format])
        };
        assert!(with("ext", "mp4".into()).is_some());
        assert_eq!(with("url", Value::Null), None);
        assert_eq!(with("url", "file:///etc/passwd".into()), None);
        assert_eq!(with("protocol", "mhtml".into()), None);
        assert_eq!(with("has_drm", true.into()), None);
        assert_eq!(with("vcodec", "none".into()), None);
        assert_eq!(find(vec![]), None);
    }

    #[test]
    fn expired_streams_are_not_played() {
        let until = |url: String| {
            let mut format = format("x", 360, "avc1", "mp4a");
            format["url"] = url.into();
            find(vec![format]).is_some()
        };
        assert!(until(format!("https://v.example/x?a=1&expire={}", NOW + 3600)));
        assert!(!until(format!("https://v.example/x?a=1&expire={}", NOW + 60)));
        assert!(!until(format!("https://v.example/api/expire/{}/x/index.m3u8", NOW - 1)));
        assert!(until("https://v.example/expire/never".into()));
    }

    #[test]
    fn the_headers_yt_dlp_asks_for_are_kept() {
        let source = find(vec![format("18", 360, "avc1", "mp4a")]).unwrap();
        assert_eq!(source.headers, [("User-Agent".into(), "Test".into())]);
    }
}
