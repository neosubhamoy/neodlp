use super::*;
use std::sync::{Arc, Mutex};

/// An app with one download in each status, which knows two addresses.
#[derive(Default)]
pub struct FakeApp {
    pub calls: Arc<Mutex<Vec<String>>>,
    pub started: Arc<Mutex<Vec<StartParams>>>,
    pub settings: DownloadSettings,
}

fn stream(id: &str, vcodec: &str, acodec: &str, width: u32, height: u32) -> Value {
    json!({
        "format_id": id, "format": format!("{id} - {height}p"), "ext": "mp4", "vcodec": vcodec, "acodec": acodec,
        "width": width, "height": height, "resolution": format!("{width}x{height}"), "tbr": 100, "filesize_approx": 5000,
    })
}

fn video_json() -> Value {
    json!({
        "_type": "video", "id": "v", "title": "A video", "webpage_url": "https://a.b/video", "webpage_url_domain": "a.b",
        "duration": 60.4,
        "formats": [
            {"format_id": "sb0", "vcodec": "none", "acodec": "none", "ext": "mhtml"},
            stream("a1", "none", "opus", 0, 0), stream("a2", "none", "mp4a", 0, 0),
            stream("c360", "avc1", "mp4a", 640, 360),
            stream("v720", "avc1", "none", 1280, 720), stream("v1080", "avc1", "none", 1920, 1080),
            stream("v1080b", "av01", "none", 1920, 1080),
        ],
        "requested_downloads": [{"format_id": "v1080b+a2", "ext": "mp4", "vcodec": "av01", "acodec": "mp4a", "resolution": "1920x1080"}],
        "subtitles": {"en": [{"name": "English"}]},
        "automatic_captions": {"en-orig": [{"name": "English"}]},
    })
}

fn playlist_json() -> Value {
    let entry = |id: &str| {
        json!({
            "_type": "video", "id": id, "title": id, "playlist_title": "A list",
            "formats": [stream("a", "none", "opus", 0, 0), stream("v", "avc1", "none", 1280, 720)],
            "requested_downloads": [{"format_id": "v+a", "ext": "mp4", "vcodec": "avc1", "acodec": "opus", "resolution": "1280x720"}],
        })
    };
    json!({"_type": "playlist", "original_url": "https://a.b/list", "entries": [entry("one"), null, entry("three")]})
}

fn found(id: &str, json: Value) -> Detected {
    Detected {
        id: id.into(),
        media: Media::from_json(&json),
        json: Arc::new(json),
    }
}

fn stored(status: &str) -> DownloadState {
    let mut download = DownloadState {
        title: format!("{status} one"),
        url: "https://a.b/c".into(),
        ..Default::default()
    };
    download.record.download_id = status.into();
    download.record.download_status = status.into();
    download.record.progress = Some(40.0);
    download.record.speed = Some(9.0);
    download
}

fn all() -> Vec<DownloadState> {
    [
        "queued",
        "starting",
        "downloading",
        "paused",
        "errored",
        "completed",
    ]
    .map(stored)
    .into()
}

impl FakeApp {
    fn did<T: Send + 'static>(&self, what: String, answer: T) -> Answer<T> {
        self.calls.lock().unwrap().push(what);
        Box::pin(async move { Ok(answer) })
    }
}

impl Operations for FakeApp {
    fn lookup(&self, url: &str) -> Answer<Detected> {
        self.calls.lock().unwrap().push(format!("lookup {url}"));
        let answer = match url {
            "https://a.b/video" => Ok(found("video", video_json())),
            "https://a.b/list" => Ok(found("list", playlist_json())),
            _ => Err("Nothing".into()),
        };
        Box::pin(async move { answer })
    }
    fn found(&self, id: &str) -> Option<Detected> {
        (id == "video").then(|| found("video", video_json()))
    }
    fn settings(&self) -> Answer<DownloadSettings> {
        let settings = self.settings.clone();
        Box::pin(async move { Ok(settings) })
    }
    fn downloads(&self) -> Answer<Vec<DownloadState>> {
        Box::pin(async { Ok(all()) })
    }
    fn download(&self, id: &str) -> Answer<Option<DownloadState>> {
        let found = all()
            .into_iter()
            .find(|download| download.record.download_id == id);
        Box::pin(async move { Ok(found) })
    }
    fn start(&self, params: StartParams) -> Answer<String> {
        self.started.lock().unwrap().push(params);
        Box::pin(async { Ok("starting".into()) })
    }
    fn pause(&self, id: &str) -> Answer<()> {
        self.did(format!("pause {id}"), ())
    }
    fn resume(&self, id: &str) -> Answer<()> {
        self.did(format!("resume {id}"), ())
    }
    fn cancel(&self, id: &str) -> Answer<()> {
        self.did(format!("cancel {id}"), ())
    }
    fn remove(&self, id: &str, delete_files: bool) -> Answer<()> {
        self.did(format!("remove {id} {delete_files}"), ())
    }
}

async fn started(request: Value) -> Result<StartParams> {
    let app = FakeApp::default();
    let params = app.started.clone();
    Service::new(app).start(request).await?;
    let mut params = params.lock().unwrap();
    Ok(params.remove(0))
}

async fn format_of(url: &str, quality: &str) -> String {
    started(json!({ "url": url, "quality": quality }))
        .await
        .unwrap()
        .selected_format
}

#[tokio::test]
async fn a_quality_becomes_the_formats_a_user_would_choose() {
    let video = "https://a.b/video";
    for (quality, format) in [
        ("best", "v1080b+a2"),
        ("audio", "a2"),
        ("1080p", "v1080b+a2"),
        ("1440", "v1080b+a2"),
        ("720p", "v720+a2"),
        ("480p", "c360"),
    ] {
        assert_eq!(format_of(video, quality).await, format, "{quality}");
    }
    for quality in ["240p", "0", "high", ""] {
        assert_eq!(
            started(json!({ "url": video, "quality": quality }))
                .await
                .unwrap_err()
                .status,
            400,
            "{quality}"
        );
    }
}

#[tokio::test]
async fn a_known_video_is_not_looked_up_again() {
    let app = FakeApp::default();
    let (calls, params) = (app.calls.clone(), app.started.clone());
    let service = Service::new(app);
    let answer = service
        .start(json!({ "lookup_id": "video" }))
        .await
        .unwrap();
    assert_eq!(
        (&answer["id"], &answer["status"]),
        (&json!("starting"), &json!("starting"))
    );
    assert!(calls.lock().unwrap().is_empty());
    let params = params.lock().unwrap();
    assert_eq!(params[0].url, "https://a.b/video");
    assert!(params[0].metadata.is_some(), "so that starting it is quick");
    assert_eq!(
        service
            .start(json!({ "lookup_id": "old" }))
            .await
            .unwrap_err()
            .code,
        "lookup_expired"
    );
}

#[tokio::test]
async fn formats_can_be_named_and_joined() {
    let with = |id: &str| started(json!({ "lookup_id": "video", "format_id": id }));
    assert_eq!(with("v720").await.unwrap().selected_format, "v720");
    assert_eq!(
        with("v720+a1+a2").await.unwrap().selected_format,
        "v720+a1+a2"
    );
    for id in [
        "x",
        "v720+x",
        "a1+a2",
        "c360+a1",
        "v720+v1080",
        "",
        "+",
        "best[height<9]",
    ] {
        assert_eq!(with(id).await.unwrap_err().status, 400, "{id}");
    }
}

#[tokio::test]
async fn options_reach_the_download() {
    let params = started(json!({
        "url": "https://a.b/video", "output_format": "mkv", "subtitles": ["en"], "embed_metadata": true,
        "trim": { "start": 5, "end": 61, "precise": true },
    }))
    .await
    .unwrap();
    assert_eq!(params.selected_subtitles.as_deref(), Some("en"));
    let config = params.download_config;
    assert_eq!(
        (config.output_format.as_deref(), config.embed_metadata),
        (Some("mkv"), Some(true))
    );
    assert_eq!(
        (config.embed_thumbnail, config.trim_stamps),
        (None, Some(vec![5.0, 61.0]))
    );
    assert!(config.precise_cuts);
}

#[tokio::test]
async fn whatever_makes_no_sense_is_refused() {
    let mut requests = vec![
        json!({}),
        json!([]),
        json!({ "url": "https://a.b/video", "lookup_id": "video" }),
    ];
    for extra in [
        json!({ "qualty": "best" }),
        json!({ "quality": "best", "format_id": "v720" }),
        json!({ "subtitles": ["de"] }),
        json!({ "subtitles": ["en", "en-orig"] }),
        json!({ "output_format": "exe" }),
        json!({ "output_format": "mp3" }),
        json!({ "quality": "audio", "output_format": "mp4" }),
        json!({ "playlist_items": [1] }),
        json!({ "trim": { "start": 5, "end": 5 } }),
        json!({ "trim": { "start": 0, "end": 99 } }),
        json!({ "trim": { "start": -1, "end": 9 } }),
    ] {
        let mut request = json!({ "lookup_id": "video" });
        request
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        requests.push(request);
    }
    for url in ["file:///etc/passwd", "--exec=x", "a.b", ""] {
        requests.push(json!({ "url": url }));
    }
    for request in requests {
        assert_eq!(
            started(request.clone()).await.unwrap_err().code,
            "invalid_request",
            "{request}"
        );
    }
}

#[tokio::test]
async fn a_playlist_is_downloaded_whole_or_in_part() {
    let list = "https://a.b/list";
    let params = started(json!({ "url": list })).await.unwrap();
    assert_eq!(
        (params.url.as_str(), params.playlist_items.as_deref()),
        (list, Some("1,3"))
    );
    assert_eq!(params.selected_format, "best");
    let params = started(json!({ "url": list, "playlist_items": [3], "quality": "720p" }))
        .await
        .unwrap();
    assert_eq!(
        (
            params.selected_format.as_str(),
            params.playlist_items.as_deref()
        ),
        ("v+a", Some("3"))
    );
    for items in [json!([2]), json!([4]), json!([0])] {
        assert_eq!(
            started(json!({ "url": list, "playlist_items": items }))
                .await
                .unwrap_err()
                .status,
            400
        );
    }
}

/// They can run any program, so nobody but the user may choose them.
#[tokio::test]
async fn nothing_starts_while_custom_commands_are_on() {
    let settings = DownloadSettings {
        use_custom_commands: true,
        ..Default::default()
    };
    let service = Service::new(FakeApp {
        settings,
        ..Default::default()
    });
    assert_eq!(
        service
            .start(json!({ "lookup_id": "video" }))
            .await
            .unwrap_err()
            .code,
        "custom_commands"
    );
}

#[tokio::test]
async fn a_lookup_tells_what_there_is() {
    let service = Service::new(FakeApp::default());
    let video = service
        .lookup(json!({ "url": "https://a.b/video" }))
        .await
        .unwrap();
    assert_eq!(
        (&video["kind"], &video["lookup_id"]),
        (&json!("video"), &json!("video"))
    );
    assert_eq!(
        video["formats"].as_array().unwrap().len(),
        6,
        "all but the storyboard"
    );
    assert_eq!(video["best"]["id"], "v1080b+a2");
    assert_eq!(
        video["subtitles"][0],
        json!({ "code": "en", "name": "English" })
    );
    let list = service
        .lookup(json!({ "url": "https://a.b/list" }))
        .await
        .unwrap();
    assert_eq!(
        (&list["kind"], &list["title"]),
        (&json!("playlist"), &json!("A list"))
    );
    assert_eq!(
        (
            list["items"][1]["position"].as_u64(),
            list["items"][1]["title"].as_str()
        ),
        (Some(3), Some("three"))
    );
    assert_eq!(
        service
            .lookup(json!({ "url": "https://a.b/none" }))
            .await
            .unwrap_err()
            .status,
        422
    );
}

#[tokio::test]
async fn a_download_only_changes_when_its_status_allows_it() {
    let app = FakeApp::default();
    let calls = app.calls.clone();
    let service = Service::new(app);
    let mut allowed = Vec::new();
    for status in [
        "queued",
        "starting",
        "downloading",
        "paused",
        "errored",
        "completed",
    ] {
        for (name, result) in [
            ("pause", service.pause(status).await),
            ("resume", service.resume(status).await),
            ("cancel", service.cancel(status).await),
            ("remove", service.remove(status, true).await),
        ] {
            match result {
                Ok(_) => allowed.push(format!("{name} {status}")),
                Err(refusal) => assert_eq!(refusal.code, "wrong_state"),
            }
        }
    }
    let expected = [
        "pause queued",
        "cancel queued",
        "pause starting",
        "cancel starting",
        "pause downloading",
        "cancel downloading",
        "resume paused",
        "cancel paused",
        "resume errored",
        "cancel errored",
        "remove completed",
    ];
    assert_eq!(allowed, expected);
    assert_eq!(
        calls.lock().unwrap().last().unwrap(),
        "remove completed true"
    );
    assert_eq!(
        calls.lock().unwrap().len(),
        expected.len(),
        "nothing happens after a refusal"
    );
    assert_eq!(service.cancel("other").await.unwrap_err().status, 404);
}

#[tokio::test]
async fn the_list_can_be_filtered() {
    let service = Service::new(FakeApp::default());
    let list = service
        .list(json!({ "limit": 2, "offset": 1 }))
        .await
        .unwrap();
    assert_eq!(
        (
            list["total"].as_u64(),
            list["downloads"].as_array().unwrap().len()
        ),
        (Some(6), 2)
    );
    let list = service
        .list(json!({ "status": "completed" }))
        .await
        .unwrap();
    let download = &list["downloads"][0];
    assert_eq!(
        (
            list["total"].as_u64(),
            download["progress_percent"].as_f64()
        ),
        (Some(1), Some(100.0))
    );
    assert!(download["speed_bytes_per_second"].is_null(), "it is over");
    assert_eq!(
        service
            .list(json!({ "status": "done" }))
            .await
            .unwrap_err()
            .status,
        400
    );
    assert_eq!(service.status().await.unwrap()["downloads"]["running"], 2);
}

#[test]
fn a_finished_download_tells_its_title_and_real_size() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), "12345").unwrap();
    let mut download = stored("completed");
    download.record.filepath = Some(file.path().display().to_string());
    download.record.filesize = Some(9);
    let json = download_json(&download);
    assert_eq!(
        (&json["title"], &json["file_bytes"]),
        (&json!("completed one"), &json!(5))
    );
    download.record.filepath = Some("/none".into());
    assert!(
        download_json(&download)["file_bytes"].is_null(),
        "it was deleted or moved"
    );
}
