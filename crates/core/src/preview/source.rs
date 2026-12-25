//! Which streams to play for a preview: the best ones, on any site.

use crate::logic::media::{Format, Media};
use url::Url;

/// Streams that expire this soon aren't worth starting, in seconds.
const MIN_LIFETIME: i64 = 5 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Has everything, unless there is `audio`. It can also be sound only.
    pub url: String,
    pub audio: Option<String>,
    pub headers: Vec<(String, String)>,
    pub cookies: Vec<Cookie>,
}

impl Source {
    /// `None` if nothing can be played, or not for much longer. `now` is in seconds since 1970.
    ///
    /// yt-dlp lists the best format last, and has already looked at what the user prefers.
    /// Streams larger than `max_side` are only used if there are no others. As in "1080p", it is the
    /// short side.
    pub fn find(media: &Media, now: i64, max_side: Option<f64>) -> Option<Self> {
        let mut playable: Vec<_> = media.formats.iter().filter(|format| is_playable(format, now)).collect();
        if let Some(max) = max_side {
            let sizes = || playable.iter().filter(|format| has_pictures(format)).map(|format| short_side(format));
            let smallest = sizes().fold(f64::INFINITY, f64::min);
            let max = max.max(smallest);
            playable.retain(|format| !has_pictures(format) || short_side(format) <= max);
        }
        let of = |kind| playable.iter().copied().filter(move |format| Kind::of(format) == Some(kind));

        let audio = of(Kind::Audio).filter(|format| is_none(&format.vcodec)).last().or_else(|| of(Kind::Audio).last());
        let (silent, both) = (best(of(Kind::Silent)), best(of(Kind::Both)));
        let separate = match (silent, both) {
            (Some(silent), Some(both)) => audio.is_some() && short_side(silent) >= short_side(both),
            _ => both.is_none(),
        };
        match silent.filter(|_| separate) {
            Some(silent) => Some(Self::new(silent, audio)),
            None => both.or(audio).map(|format| Self::new(format, None)),
        }
    }

    /// Whether there is anything to play, even if yt-dlp has to be asked again.
    pub fn exists(media: &Media) -> bool {
        Self::find(media, 0, None).is_some()
    }

    fn new(format: &Format, audio: Option<&Format>) -> Self {
        Self {
            url: format.url.clone().unwrap_or_default(),
            audio: audio.and_then(|format| format.url.clone()),
            headers: format.http_headers.iter().map(|(name, value)| (name.clone(), value.clone())).collect(),
            cookies: format.cookies.as_deref().map(parse_cookies).unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Both,
    /// Only pictures.
    Silent,
    Audio,
}

impl Kind {
    /// Many sites don't say what is in a file. Then it is most likely both.
    fn of(format: &Format) -> Option<Self> {
        let only_sound = ["m4a", "mp3", "opus", "ogg", "oga", "flac", "wav", "aac", "weba"];
        let unknown = format.vcodec.is_none() && format.ext.as_deref().is_some_and(|ext| only_sound.contains(&ext));
        match (is_none(&format.vcodec) || unknown, is_none(&format.acodec)) {
            (false, false) => Some(Self::Both),
            (false, true) => Some(Self::Silent),
            (true, false) => Some(Self::Audio),
            (true, true) => None,
        }
    }
}

fn has_pictures(format: &Format) -> bool {
    matches!(Kind::of(format), Some(Kind::Both | Kind::Silent))
}

fn is_none(codec: &Option<String>) -> bool {
    codec.as_deref() == Some("none")
}

fn is_hdr(format: &Format) -> bool {
    format.dynamic_range.as_deref().is_some_and(|range| range != "SDR")
}

/// The last one. HDR would have wrong colors, so the same without it is better.
fn best<'a>(formats: impl Iterator<Item = &'a Format> + Clone) -> Option<&'a Format> {
    let last = formats.clone().last()?;
    let same = |format: &&Format| !is_hdr(format) && short_side(format) == short_side(last);
    Some(formats.filter(same).last().unwrap_or(last))
}

/// Upright videos are measured by their width.
fn short_side(format: &Format) -> f64 {
    let height = format.height.unwrap_or_default();
    format.width.map_or(height, |width| width.min(height))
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
    let time = query.or_else(in_path)?.parse().ok()?;
    // Other sites may mean something else by it.
    (time > 1_000_000_000).then_some(time)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// With a dot in front if it is for the sites below it as well.
    pub domain: String,
    pub path: String,
    pub secure: bool,
}

/// yt-dlp puts all cookies into one line: `a=1; Domain=.x.com; Path=/; b="2;3"; Domain=…`.
/// Those that don't say where they belong are left out, as they could go to the wrong site.
fn parse_cookies(line: &str) -> Vec<Cookie> {
    let mut quoted = false;
    let parts = line.split(|c| {
        quoted ^= c == '"';
        c == ';' && !quoted
    });
    let mut cookies: Vec<Cookie> = Vec::new();
    for part in parts.map(str::trim).filter(|part| !part.is_empty()) {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        let value = value.strip_prefix('"').and_then(|value| value.strip_suffix('"')).unwrap_or(value).to_owned();
        match (name.to_lowercase().as_str(), cookies.last_mut()) {
            ("domain", Some(cookie)) => cookie.domain = value,
            ("path", Some(cookie)) => cookie.path = value,
            ("secure", Some(cookie)) => cookie.secure = true,
            // They have just been used by yt-dlp.
            ("expires" | "version", Some(_)) => {}
            _ => cookies.push(Cookie { name: name.into(), value, path: "/".into(), ..Default::default() }),
        }
    }
    // Control characters would end the line or the column in the formats they are passed on in.
    let clean = |cookie: &Cookie| {
        let texts = [&cookie.name, &cookie.value, &cookie.domain, &cookie.path];
        !texts.iter().any(|text| text.contains(char::is_control))
    };
    cookies.retain(|cookie| !cookie.domain.is_empty() && clean(cookie));
    cookies
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const NOW: i64 = 1_800_000_000;

    fn format(id: &str, height: u32, vcodec: &str, acodec: &str) -> Value {
        json!({
            "format_id": id, "url": format!("https://v.example/{id}?expire={}", NOW + 20_000),
            "protocol": "https", "width": height * 16 / 9, "height": height, "ext": "mp4",
            "vcodec": vcodec, "acodec": acodec, "dynamic_range": "SDR",
            "http_headers": {"User-Agent": "Test"},
        })
    }

    fn audio(id: &str) -> Value {
        json!({
            "format_id": id, "url": format!("https://a.example/{id}"), "protocol": "https", "ext": "m4a",
            "vcodec": "none", "acodec": "opus",
        })
    }

    fn with(mut format: Value, key: &str, value: impl Into<Value>) -> Value {
        format[key] = value.into();
        format
    }

    fn media(formats: Vec<Value>) -> Media {
        Media::from_json(&json!({"_type": "video", "formats": formats}))
    }

    fn find(formats: Vec<Value>) -> Option<Source> {
        Source::find(&media(formats), NOW, None)
    }

    /// The ids of what is played.
    fn chosen(formats: Vec<Value>) -> (String, Option<String>) {
        let id = |url: &str| Url::parse(url).unwrap().path().trim_start_matches('/').to_owned();
        let source = find(formats).expect("nothing can be played");
        (id(&source.url), source.audio.as_deref().map(id))
    }

    #[test]
    fn the_best_video_and_the_best_sound_are_played() {
        let formats = vec![
            audio("low"),
            audio("high"),
            format("18", 360, "avc1", "mp4a"),
            format("137", 1080, "avc1", "none"),
            format("315", 2160, "vp9", "none"),
            format("401", 2160, "av01", "none"),
        ];
        assert_eq!(chosen(formats), ("401".into(), Some("high".into())));
    }

    #[test]
    fn larger_streams_than_wanted_are_left_out() {
        let formats = vec![
            audio("a"),
            format("both", 360, "avc1", "mp4a"),
            format("720", 720, "avc1", "none"),
            format("1080", 1080, "avc1", "none"),
            with(format("upright", 1920, "avc1", "none"), "width", 1080),
            format("2160", 2160, "av01", "none"),
        ];
        let chosen = |max: f64| {
            let source = Source::find(&media(formats.clone()), NOW, Some(max)).unwrap();
            let id = |url: &str| Url::parse(url).unwrap().path().trim_start_matches('/').to_owned();
            (id(&source.url), source.audio.is_some())
        };
        assert_eq!(chosen(4320.), ("2160".into(), true));
        assert_eq!(chosen(1440.), ("upright".into(), true));
        assert_eq!(chosen(1079.), ("720".into(), true));
        assert_eq!(chosen(480.), ("both".into(), false));
        assert_eq!(chosen(100.), ("both".into(), false), "the smallest there is");
        // Sound has no size.
        let song = Source::find(&media(vec![audio("song")]), NOW, Some(360.));
        assert!(song.unwrap().url.contains("song"));
    }

    #[test]
    fn one_stream_with_both_is_used_where_it_is_better() {
        let both = || format("both", 1080, "avc1", "mp4a");
        assert_eq!(chosen(vec![audio("a"), format("v", 720, "avc1", "none"), both()]).0, "both");
        assert_eq!(chosen(vec![audio("a"), both(), format("v", 1080, "avc1", "none")]).0, "v");
        // There is no other sound.
        assert_eq!(chosen(vec![both(), format("v", 2160, "avc1", "none")]), ("both".into(), None));
        assert_eq!(chosen(vec![format("v", 144, "avc1", "none")]), ("v".into(), None));
    }

    #[test]
    fn hdr_is_only_played_if_there_is_nothing_else_of_that_size() {
        let hdr = || with(format("hdr", 2160, "av01", "none"), "dynamic_range", "HDR10");
        assert_eq!(chosen(vec![format("sdr", 2160, "vp9", "none"), hdr()]).0, "sdr");
        assert_eq!(chosen(vec![format("sdr", 1080, "vp9", "none"), hdr()]).0, "hdr");
    }

    /// Their long side is the height.
    #[test]
    fn upright_videos_are_measured_by_their_short_side() {
        let upright = with(format("upright", 640, "avc1", "mp4a"), "width", 360);
        let formats = vec![audio("a"), upright, format("wide", 480, "avc1", "none")];
        assert_eq!(chosen(formats).0, "wide");
    }

    /// As on archive.org and on many sites with a plain file.
    #[test]
    fn files_that_say_nothing_about_their_content_are_played() {
        let unknown = |id: &str, ext: &str| {
            json!({"format_id": id, "url": format!("https://v.example/{id}"), "protocol": "https", "ext": ext})
        };
        assert_eq!(chosen(vec![unknown("a", "ogv"), unknown("b", "mp4")]), ("b".into(), None));
        assert_eq!(chosen(vec![unknown("song", "mp3")]), ("song".into(), None));
        // YouTube has one of these among its real streams.
        let formats = vec![audio("known"), unknown("odd", "m4a"), format("v", 720, "avc1", "none")];
        assert_eq!(chosen(formats), ("v".into(), Some("known".into())));
    }

    #[test]
    fn sound_alone_is_played() {
        let hls = with(audio("song"), "protocol", "m3u8_native");
        assert_eq!(chosen(vec![hls]), ("song".into(), None));
    }

    #[test]
    fn what_cannot_be_played_is_left_out() {
        let find = |key: &str, value: Value| find(vec![with(format("x", 360, "avc1", "mp4a"), key, value)]);
        assert!(find("ext", "mp4".into()).is_some());
        assert_eq!(find("url", Value::Null), None);
        assert_eq!(find("url", "file:///etc/passwd".into()), None);
        assert_eq!(find("protocol", "mhtml".into()), None);
        assert_eq!(find("has_drm", true.into()), None);
        assert!(!Source::exists(&media(vec![format("x", 360, "none", "none")])));
        assert!(!Source::exists(&media(vec![])));
    }

    #[test]
    fn expired_streams_are_not_played() {
        let until = |url: String| find(vec![with(format("x", 360, "avc1", "mp4a"), "url", url)]).is_some();
        assert!(until(format!("https://v.example/x?a=1&expire={}", NOW + 3600)));
        assert!(!until(format!("https://v.example/x?a=1&expire={}", NOW + 60)));
        assert!(!until(format!("https://v.example/api/expire/{}/x/index.m3u8", NOW - 1)));
        assert!(until("https://v.example/expire/never".into()));
        assert!(until("https://v.example/x?expire=3600".into()), "not a time");
        let expired = with(format("x", 360, "avc1", "mp4a"), "url", format!("https://v.example/x?expire={}", NOW - 1));
        assert!(Source::exists(&media(vec![expired])), "new ones can be fetched");
    }

    #[test]
    fn headers_and_cookies_are_kept() {
        let cookies = r#"a=1; Domain=.x.com; Path=/; Secure; Expires=1800730080; b="2;3"; Domain=y.com; Path=/v; lost=1; Path=/"#;
        let source = find(vec![with(format("18", 360, "avc1", "mp4a"), "cookies", cookies)]).unwrap();
        assert_eq!(source.headers, [("User-Agent".into(), "Test".into())]);
        let cookie = |name: &str, value: &str, domain: &str, path: &str, secure| Cookie {
            name: name.into(),
            value: value.into(),
            domain: domain.into(),
            path: path.into(),
            secure,
        };
        let expected = [cookie("a", "1", ".x.com", "/", true), cookie("b", "2;3", "y.com", "/v", false)];
        assert_eq!(source.cookies, expected);
        assert_eq!(parse_cookies("a=1\n2; Domain=x.com; b=1\t2; Domain=x.com"), []);
    }
}
