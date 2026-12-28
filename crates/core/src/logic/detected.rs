//! What the browser extension shows about a video: the same choices as the Selective tab.

use super::format::duration_string;
use super::media::Media;
use super::selection::{Choices, BEST};
use serde_json::{json, Value};

/// Small on purpose: browsers refuse messages of more than 1 MB from a program.
pub fn offer(id: &str, media: &Media) -> Value {
    let choices = Choices::new(media, &[]);
    let line = |id: &str, format: &super::media::Format| {
        json!({
            "id": id,
            "title": format.title(),
            // There is little room for what isn't known.
            "size": format.size_and_bitrate().split("unknown").map(str::trim).collect::<Vec<_>>().join(""),
            "codecs": format.container_and_codecs(),
        })
    };
    let best = choices.best.iter().map(|best| json!({"title": "Suggested", "formats": [line(BEST, best)]}));
    let others = choices.groups().into_iter().map(|group| {
        let formats: Vec<_> = group.formats.iter().map(|format| line(&format.format_id, format)).collect();
        json!({"title": group.title, "formats": formats})
    });
    json!({
        "id": id,
        "title": media.title,
        "duration": media.duration_string.as_deref().filter(|text| !text.is_empty()).map(duration_string),
        "groups": best.chain(others).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lists_what_the_selective_tab_shows() {
        let format = |id: &str, vcodec: &str, acodec: &str, tbr: f64| {
            json!({"format_id": id, "format": format!("{id} - x"), "ext": "webm", "vcodec": vcodec, "acodec": acodec,
                   "tbr": tbr, "filesize_approx": 1024.0})
        };
        let media = Media::from_json(&json!({
            "_type": "video", "title": "日本", "duration_string": "42", "webpage_url_domain": "youtube.com",
            "requested_downloads": [format("399+251", "av01.0", "opus", 10.0)],
            "formats": [format("251", "none", "opus", 100.0), format("399", "av01.0", "none", 900.0),
                        format("18", "avc1", "mp4a", 500.0)],
            "automatic_captions": {"en": []},
        }));
        let offer = offer("ID", &media);
        assert_eq!((&offer["id"], &offer["title"], &offer["duration"]), (&json!("ID"), &json!("日本"), &json!("00:42")));
        let groups: Vec<_> = offer["groups"].as_array().unwrap().iter()
            .map(|group| (group["title"].as_str().unwrap(), group["formats"][0]["id"].as_str().unwrap()))
            .collect();
        assert_eq!(groups, [
            ("Suggested", "best"), ("Quality Presets", "399+251"), ("Audio", "251"),
            ("Video (no audio)", "399"), ("Video", "18"),
        ]);
        assert_eq!(offer["groups"][2]["formats"][0], json!({
            "id": "251", "title": "251 - x", "size": "1.00 KB 100.0 Kbps", "codecs": "WEBM (OPUS)",
        }));
        assert_eq!(offer["groups"][0]["formats"][0]["size"], "1.00 KB 10.0 Kbps");
    }

    #[test]
    fn an_unknown_size_is_left_out() {
        let size = |format: Value| {
            let media = Media::from_json(&json!({"_type": "video", "requested_downloads": [format]}));
            offer("", &media)["groups"][0]["formats"][0]["size"].clone()
        };
        assert_eq!(size(json!({"format_id": "0"})), "");
        assert_eq!(size(json!({"format_id": "0", "tbr": 100.0})), "100.0 Kbps");
        assert_eq!(size(json!({"format_id": "0", "filesize_approx": 1024.0})), "1.00 KB");
    }
}
