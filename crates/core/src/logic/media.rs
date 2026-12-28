//! What yt-dlp reports about a URL, as far as the UI uses it.

use super::format::{bitrate, codec, file_size};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use indexmap::IndexMap;

const UNKNOWN: &str = "unknown";

/// A field of an unexpected type counts as missing, so it can't hide the rest of the result.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}

/// Like [`lenient`] for each item, leaving out the ones that can't be read.
fn lenient_list<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    let Value::Array(items) = Value::deserialize(d)? else { return Ok(Vec::new()) };
    Ok(items.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Video,
    Playlist,
    #[default]
    #[serde(other)]
    Unsupported,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Format {
    pub format_id: String,
    #[serde(deserialize_with = "lenient")]
    pub format: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub format_note: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub ext: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub resolution: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub filesize_approx: Option<f64>,
    #[serde(deserialize_with = "lenient")]
    pub dynamic_range: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub vcodec: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub acodec: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub video_ext: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub audio_ext: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub tbr: Option<f64>,
    #[serde(deserialize_with = "lenient")]
    pub fps: Option<f64>,
    /// Where the stream itself is, for a limited time.
    #[serde(deserialize_with = "lenient")]
    pub url: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub protocol: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub http_headers: IndexMap<String, String>,
    #[serde(deserialize_with = "lenient")]
    pub width: Option<f64>,
    #[serde(deserialize_with = "lenient")]
    pub height: Option<f64>,
    /// Like in `Set-Cookie`, all in one line.
    #[serde(deserialize_with = "lenient")]
    pub cookies: Option<String>,
    /// `true`, or "maybe".
    #[serde(deserialize_with = "lenient")]
    pub has_drm: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Subtitle {
    #[serde(deserialize_with = "lenient")]
    pub name: Option<String>,
}

/// Language code to the files available for it, in the order yt-dlp lists them.
pub type Subtitles = IndexMap<String, Vec<Subtitle>>;

/// A video, or a playlist whose videos are `entries`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Media {
    #[serde(rename = "_type", deserialize_with = "lenient")]
    pub kind: MediaKind,
    #[serde(deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub title: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub original_url: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub webpage_url: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub webpage_url_domain: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub thumbnail: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub channel: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub uploader: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub creator: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub extractor: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub duration: Option<f64>,
    #[serde(deserialize_with = "lenient")]
    pub duration_string: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub release_date: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub upload_date: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub view_count: Option<i64>,
    #[serde(deserialize_with = "lenient")]
    pub like_count: Option<i64>,
    #[serde(deserialize_with = "lenient")]
    pub resolution: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub dynamic_range: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub tbr: Option<f64>,
    #[serde(deserialize_with = "lenient")]
    pub fps: Option<f64>,
    #[serde(deserialize_with = "lenient_list")]
    pub formats: Vec<Format>,
    /// What yt-dlp would download if left to choose.
    #[serde(deserialize_with = "lenient_list")]
    pub requested_downloads: Vec<Format>,
    /// `None` when yt-dlp says nothing about subtitles, as opposed to there being none.
    #[serde(deserialize_with = "lenient")]
    pub subtitles: Option<Subtitles>,
    #[serde(deserialize_with = "lenient")]
    pub automatic_captions: Option<Subtitles>,
    /// An unavailable video is `None`, so that the others keep their position.
    #[serde(deserialize_with = "lenient")]
    pub entries: Vec<Option<Media>>,
    #[serde(deserialize_with = "lenient")]
    pub playlist_title: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub playlist_creator: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub playlist_channel: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub playlist_uploader: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub playlist_index: Option<u32>,
    #[serde(deserialize_with = "lenient")]
    pub n_entries: Option<i64>,
}

impl Format {
    pub fn title(&self) -> String {
        self.format.clone().unwrap_or_default()
    }

    pub fn size_and_bitrate(&self) -> String {
        // yt-dlp reports 0 for what it doesn't know.
        let known = |value: Option<f64>, text: fn(f64) -> String| match value {
            Some(value) if value > 0.0 => text(value),
            _ => UNKNOWN.into(),
        };
        format!("{} {}", known(self.filesize_approx, file_size), known(self.tbr, bitrate))
    }

    pub fn container_and_codecs(&self) -> String {
        let container = match self.ext.as_deref() {
            Some(ext) if !ext.is_empty() => ext.to_uppercase(),
            _ => UNKNOWN.into(),
        };
        let codecs: Vec<_> = [&self.vcodec, &self.acodec]
            .into_iter()
            .flatten()
            .filter(|name| !name.is_empty() && *name != "none")
            .map(|name| codec(name))
            .collect();
        if codecs.is_empty() { container } else { format!("{container} ({})", codecs.join(" ")) }
    }
}

impl Media {
    pub fn from_json(json: &Value) -> Self {
        Self::deserialize(json).unwrap_or_default()
    }

    /// The playlist video at a 1-based position.
    pub fn entry(&self, position: u32) -> Option<&Media> {
        self.entries.get(position.checked_sub(1)? as usize)?.as_ref()
    }

    pub fn is_youtube(&self) -> bool {
        self.webpage_url_domain.as_deref() == Some("youtube.com")
    }

    /// Whether a search for this URL found anything to download.
    pub fn has_results(&self) -> bool {
        match self.kind {
            MediaKind::Video => !self.formats.is_empty(),
            MediaKind::Playlist => self.entries.iter().any(Option::is_some),
            MediaKind::Unsupported => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn subtitles_stay_in_the_order_of_ytdlp() {
        let json = serde_json::from_str(
            r#"{"subtitles": {"en": [], "de": [], "ja": [], "ar": []}}"#,
        );
        let subtitles = Media::from_json(&json.unwrap()).subtitles.unwrap();
        assert_eq!(subtitles.keys().collect::<Vec<_>>(), ["en", "de", "ja", "ar"]);
    }

    #[test]
    fn a_video_is_read_from_ytdlp_json() {
        let m = Media::from_json(&json!({
            "_type": "video", "id": "abc", "title": "日本語", "webpage_url": "https://youtube.com/watch?v=abc",
            "webpage_url_domain": "youtube.com", "duration": 30.352, "view_count": 12,
            "formats": [{"format_id": "251", "ext": "webm", "acodec": "opus", "tbr": 128, "filesize_approx": 1000}],
            "requested_downloads": [{"format_id": "248+251", "ext": "webm"}],
            "subtitles": {"en": [{"ext": "vtt", "url": "u", "name": "English"}]},
        }));
        assert_eq!(m.kind, MediaKind::Video);
        assert_eq!(m.title.as_deref(), Some("日本語"));
        assert_eq!(m.duration, Some(30.352));
        assert_eq!(m.formats[0].tbr, Some(128.0));
        assert_eq!(m.requested_downloads[0].format_id, "248+251");
        assert!(m.is_youtube());
        assert!(m.has_results());
        assert_eq!(m.subtitles.unwrap()["en"][0].name.as_deref(), Some("English"));
    }

    #[test]
    fn one_odd_field_does_not_lose_the_rest() {
        let m = Media::from_json(&json!({
            "_type": "video", "title": 5, "duration": "long", "subtitles": null,
            "formats": [{"format_id": "1", "tbr": "fast", "fps": 29.97}, null, {"format_id": "2"}],
        }));
        assert_eq!(m.title, None);
        assert_eq!(m.duration, None);
        assert_eq!(m.formats.len(), 2);
        assert_eq!((m.formats[0].tbr, m.formats[0].fps), (None, Some(29.97)));
    }

    #[test]
    fn unavailable_playlist_entries_keep_their_place() {
        let m = Media::from_json(&json!({
            "_type": "playlist", "original_url": "p", "entries": [{"title": "a"}, null, {"title": "c"}]
        }));
        assert_eq!(m.kind, MediaKind::Playlist);
        assert_eq!(m.entry(1).unwrap().title.as_deref(), Some("a"));
        assert!(m.entry(2).is_none());
        assert_eq!(m.entry(3).unwrap().title.as_deref(), Some("c"));
        assert!(m.entry(0).is_none() && m.entry(4).is_none());
    }

    #[test]
    fn results_need_something_to_download() {
        assert!(!Media::from_json(&json!({"_type": "video", "formats": []})).has_results());
        assert!(!Media::from_json(&json!({"_type": "playlist", "entries": []})).has_results());
        assert!(!Media::from_json(&json!({"_type": "playlist", "entries": [null]})).has_results());
        assert!(!Media::from_json(&json!({"_type": "url", "formats": [{"format_id": "1"}]})).has_results());
        assert!(!Media::from_json(&json!(null)).has_results());
    }

    #[test]
    fn a_format_describes_itself() {
        let full = serde_json::from_value::<Format>(json!({
            "format": "137 - 1080p", "ext": "mp4", "vcodec": "avc1.640028", "acodec": "mp4a.40.2",
            "filesize_approx": 190_000_000.0, "tbr": 2500.0,
        })).unwrap();
        assert_eq!(full.title(), "137 - 1080p");
        assert_eq!(full.size_and_bitrate(), "181.20 MB 2.5 Mbps");
        assert_eq!(full.container_and_codecs(), "MP4 (AVC1 MP4A)");
    }

    #[test]
    fn missing_details_say_so() {
        let bare = serde_json::from_value::<Format>(json!({ "vcodec": "none", "acodec": "opus", "tbr": 0 })).unwrap();
        assert_eq!(bare.size_and_bitrate(), "unknown unknown");
        assert_eq!(bare.container_and_codecs(), "unknown (OPUS)");
        assert_eq!(Format::default().container_and_codecs(), "unknown");
    }
}
