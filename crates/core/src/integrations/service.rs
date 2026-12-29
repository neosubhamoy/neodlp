//! What other programs can do with NeoDLP. The HTTP API and the MCP server are two ways to ask for
//! the same things, so everything they have in common is here.

use crate::app_version;
use crate::detect::Detected;
use crate::downloader::manager::StartParams;
use crate::downloader::model::{DownloadConfig, FileType};
use crate::downloader::repo::DownloadState;
use crate::downloader::settings::DownloadSettings;
use crate::downloader::state::Status;
use crate::logic::format;
use crate::logic::formats::{common_formats, StreamKind};
use crate::logic::library;
use crate::logic::media::{Format, Media, MediaKind};
use crate::logic::selection::{
    can_choose_subtitle, Choices, DownloadMode, Selection, Summary, BEST,
};
use crate::logic::validate;
use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

const VIDEO_OUTPUT: [&str; 3] = ["mp4", "webm", "mkv"];
const AUDIO_OUTPUT: [&str; 3] = ["m4a", "opus", "mp3"];
const LISTED: usize = 50;
const MOST_LISTED: usize = 500;

type Answer<T> = BoxFuture<'static, Result<T, String>>;

/// The parts of the app that are used. Tests replace them.
pub trait Operations: Send + Sync + 'static {
    fn lookup(&self, url: &str) -> Answer<Detected>;
    /// One that `lookup` has found not long ago.
    fn found(&self, id: &str) -> Option<Detected>;
    fn settings(&self) -> Answer<DownloadSettings>;
    /// Newest first.
    fn downloads(&self) -> Answer<Vec<DownloadState>>;
    fn download(&self, id: &str) -> Answer<Option<DownloadState>>;
    fn start(&self, params: StartParams) -> Answer<String>;
    fn pause(&self, id: &str) -> Answer<()>;
    fn resume(&self, id: &str) -> Answer<()>;
    fn cancel(&self, id: &str) -> Answer<()>;
    fn remove(&self, id: &str, delete_files: bool) -> Answer<()>;
}

/// Why something wasn't done. `code` is for programs and never changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl Refusal {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new(400, "invalid_request", message)
    }

    fn internal(message: String) -> Self {
        Self::new(500, "internal", message)
    }

    pub fn to_json(&self) -> Value {
        json!({ "error": { "code": self.code, "message": self.message } })
    }
}

type Result<T, E = Refusal> = std::result::Result<T, E>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LookupRequest {
    url: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ListRequest {
    status: Option<String>,
    limit: Option<usize>,
    offset: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trim {
    start: f64,
    end: f64,
    #[serde(default)]
    precise: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct StartRequest {
    url: Option<String>,
    lookup_id: Option<String>,
    quality: Option<String>,
    format_id: Option<String>,
    subtitles: Vec<String>,
    playlist_items: Vec<u32>,
    output_format: Option<String>,
    embed_metadata: Option<bool>,
    embed_thumbnail: Option<bool>,
    trim: Option<Trim>,
}

/// Unknown and misspelled fields are refused, so that they aren't silently without effect.
fn parse<T: DeserializeOwned>(request: Value) -> Result<T> {
    serde_json::from_value(request).map_err(|e| Refusal::invalid(e.to_string()))
}

/// Anything else, such as an option for yt-dlp, has no business here.
fn web_address(url: &str) -> Result<String> {
    let web = |url: &String| url.starts_with("https://") || url.starts_with("http://");
    validate::search_url(url)
        .ok()
        .filter(web)
        .ok_or_else(|| Refusal::invalid("url must be the http or https address of a page"))
}

pub struct Service {
    operations: Box<dyn Operations>,
}

impl Service {
    pub fn new(operations: impl Operations) -> Self {
        Self {
            operations: Box::new(operations),
        }
    }

    pub async fn status(&self) -> Result<Value> {
        let downloads = self
            .operations
            .downloads()
            .await
            .map_err(Refusal::internal)?;
        let count = |statuses: &[Status]| {
            let is = |d: &&DownloadState| {
                statuses
                    .iter()
                    .any(|s| s.as_str() == d.record.download_status)
            };
            downloads.iter().filter(is).count()
        };
        Ok(json!({
            "name": "NeoDLP",
            "version": app_version(),
            "downloads": {
                "running": count(&[Status::Starting, Status::Downloading]),
                "queued": count(&[Status::Queued]),
                "paused": count(&[Status::Paused]),
                "completed": count(&[Status::Completed]),
                "errored": count(&[Status::Errored]),
            },
        }))
    }

    pub async fn lookup(&self, request: Value) -> Result<Value> {
        let request: LookupRequest = parse(request)?;
        let found = self.find(&request.url).await?;
        Ok(describe(&found))
    }

    async fn find(&self, url: &str) -> Result<Detected> {
        let url = web_address(url)?;
        self.operations
            .lookup(&url)
            .await
            .map_err(|e| Refusal::new(422, "nothing_found", e))
    }

    pub async fn list(&self, request: Value) -> Result<Value> {
        let request: ListRequest = parse(request)?;
        let known = [
            Status::Queued,
            Status::Starting,
            Status::Downloading,
            Status::Paused,
            Status::Errored,
            Status::Completed,
        ];
        if let Some(status) = &request.status {
            if !known.iter().any(|known| known.as_str() == status) {
                let known = known.map(Status::as_str).join(", ");
                return Err(Refusal::invalid(format!("status must be one of {known}")));
            }
        }
        let mut downloads = self
            .operations
            .downloads()
            .await
            .map_err(Refusal::internal)?;
        if let Some(status) = &request.status {
            downloads.retain(|download| download.record.download_status == *status);
        }
        let total = downloads.len();
        let limit = request.limit.unwrap_or(LISTED).min(MOST_LISTED);
        let shown: Vec<_> = downloads
            .iter()
            .skip(request.offset)
            .take(limit)
            .map(download_json)
            .collect();
        Ok(json!({ "downloads": shown, "total": total }))
    }

    async fn state(&self, id: &str) -> Result<DownloadState> {
        let found = self
            .operations
            .download(id)
            .await
            .map_err(Refusal::internal)?;
        found.ok_or_else(|| {
            Refusal::new(
                404,
                "not_found",
                format!("There is no download with the id {id}"),
            )
        })
    }

    pub async fn get(&self, id: &str) -> Result<Value> {
        self.state(id)
            .await
            .map(|download| download_json(&download))
    }

    pub async fn start(&self, request: Value) -> Result<Value> {
        let request: StartRequest = parse(request)?;
        let found = match (&request.url, &request.lookup_id) {
            (Some(url), None) => self.find(url).await?,
            (None, Some(id)) => self.operations.found(id).ok_or_else(|| {
                Refusal::new(
                    410,
                    "lookup_expired",
                    "That lookup is no longer known. Look the address up again",
                )
            })?,
            _ => return Err(Refusal::invalid("Give either url or lookup_id")),
        };
        let settings = self
            .operations
            .settings()
            .await
            .map_err(Refusal::internal)?;
        let params = start_params(&found, &request, &settings)?;
        let id = self
            .operations
            .start(params)
            .await
            .map_err(|e| Refusal::new(502, "start_failed", e))?;
        self.get(&id).await
    }

    pub async fn pause(&self, id: &str) -> Result<Value> {
        let status = self.state(id).await?.record.download_status;
        let running = [Status::Queued, Status::Starting, Status::Downloading].map(Status::as_str);
        if !running.contains(&status.as_str()) {
            return Err(wrong_state(&status, "paused"));
        }
        self.operations.pause(id).await.map_err(Refusal::internal)?;
        Ok(json!({ "id": id, "requested": "pause" }))
    }

    pub async fn resume(&self, id: &str) -> Result<Value> {
        let status = self.state(id).await?.record.download_status;
        if ![Status::Paused, Status::Errored]
            .map(Status::as_str)
            .contains(&status.as_str())
        {
            return Err(wrong_state(&status, "resumed"));
        }
        self.operations
            .resume(id)
            .await
            .map_err(|e| Refusal::new(502, "start_failed", e))?;
        Ok(json!({ "id": id, "requested": "resume" }))
    }

    pub async fn cancel(&self, id: &str) -> Result<Value> {
        let status = self.state(id).await?.record.download_status;
        // The manager would take it off the list.
        if status == Status::Completed.as_str() {
            return Err(wrong_state(&status, "canceled"));
        }
        self.operations
            .cancel(id)
            .await
            .map_err(Refusal::internal)?;
        Ok(json!({ "id": id, "requested": "cancel" }))
    }

    pub async fn remove(&self, id: &str, delete_files: bool) -> Result<Value> {
        let status = self.state(id).await?.record.download_status;
        if status != Status::Completed.as_str() {
            return Err(wrong_state(&status, "removed. Cancel it instead"));
        }
        self.operations
            .remove(id, delete_files)
            .await
            .map_err(Refusal::internal)?;
        Ok(json!({ "id": id, "removed": true, "files_deleted": delete_files }))
    }
}

fn wrong_state(status: &str, what: &str) -> Refusal {
    Refusal::new(
        409,
        "wrong_state",
        format!("A download that is {status} can't be {what}"),
    )
}

/// The short side, as in "1080p", also for upright videos.
fn size(format: &Format) -> f64 {
    let height = format.height.unwrap_or(0.0);
    format.width.map_or(height, |width| width.min(height))
}

fn format_json(format: &Format) -> Value {
    let kind = match StreamKind::of(format) {
        Some(StreamKind::Audio) => "audio",
        Some(StreamKind::Video) => "video_only",
        Some(StreamKind::Combined) => "video",
        None => "unknown",
    };
    json!({
        "id": format.format_id,
        "title": format.title(),
        "kind": kind,
        "resolution": format.resolution,
        "extension": format.ext,
        "video_codec": format.vcodec.as_deref().filter(|codec| *codec != "none"),
        "audio_codec": format.acodec.as_deref().filter(|codec| *codec != "none"),
        "estimated_bytes": format.filesize_approx.filter(|size| *size > 0.0).map(|size| size.round() as i64),
    })
}

fn media_json(media: &Media) -> Value {
    json!({
        "title": media.title,
        "url": media.webpage_url.as_ref().or(media.original_url.as_ref()),
        "site": media.webpage_url_domain,
        "channel": media.channel.as_ref().or(media.uploader.as_ref()),
        "duration_seconds": media.duration,
        "thumbnail": media.thumbnail,
    })
}

fn describe(found: &Detected) -> Value {
    let media = &found.media;
    let mut answer = media_json(media);
    answer["lookup_id"] = found.id.clone().into();
    if media.kind == MediaKind::Playlist {
        answer["kind"] = "playlist".into();
        // The videos of a playlist know more about it than it does itself.
        let first = media.entries.iter().flatten().next();
        if media.title.is_none() {
            answer["title"] = json!(first.and_then(|video| video.playlist_title.clone()));
        }
        let entries = (1..).zip(&media.entries);
        answer["items"] = entries
            .filter_map(|(position, video)| {
                let mut item = media_json(video.as_ref()?);
                item["position"] = position.into();
                Some(item)
            })
            .collect();
        return answer;
    }
    let choices = Choices::new(media, &[]);
    let formats: Vec<_> = choices
        .groups()
        .iter()
        .flat_map(|group| group.formats)
        .map(format_json)
        .collect();
    let subtitles: Vec<_> = choices
        .languages
        .iter()
        .map(|language| json!({ "code": language.code, "name": language.name }))
        .collect();
    answer["kind"] = "video".into();
    answer["best"] = json!(choices.best.as_ref().map(format_json));
    answer["formats"] = formats.into();
    answer["subtitles"] = subtitles.into();
    answer
}

/// Turns what was asked for into what a user would have clicked.
fn start_params(
    found: &Detected,
    request: &StartRequest,
    settings: &DownloadSettings,
) -> Result<StartParams> {
    let media = &found.media;
    let is_playlist = media.kind == MediaKind::Playlist;
    let mut selection = Selection::default();
    if is_playlist {
        let available = |position: &u32| media.entry(*position).is_some();
        let mut items = request.playlist_items.clone();
        if let Some(missing) = items.iter().find(|item| !available(item)) {
            return Err(Refusal::invalid(format!(
                "The playlist has no available item {missing}"
            )));
        }
        if items.is_empty() {
            items = (1..=media.entries.len() as u32).filter(available).collect();
        }
        items.sort_unstable();
        items.dedup();
        selection.choose_playlist_items(items);
    } else if !request.playlist_items.is_empty() {
        return Err(Refusal::invalid("playlist_items is only for playlists"));
    }
    let choices = Choices::new(media, &selection.playlist_items);

    match (&request.format_id, &request.quality) {
        (Some(_), Some(_)) => return Err(Refusal::invalid("Give either quality or format_id")),
        (Some(id), None) => choose_format(id, &choices, &mut selection)?,
        (None, quality) => {
            let formats = if is_playlist {
                common_formats(media, &selection.playlist_items)
            } else {
                media.formats.clone()
            };
            choose_quality(quality.as_deref().unwrap_or(BEST), &formats, &mut selection)?;
        }
    }

    for code in &request.subtitles {
        if !choices
            .languages
            .iter()
            .any(|language| language.code == *code)
        {
            return Err(Refusal::invalid(format!(
                "There are no subtitles with the code {code}"
            )));
        }
        if !can_choose_subtitle(code, &selection.subtitles) {
            return Err(Refusal::invalid(
                "Uploaded and automatic subtitles can't be downloaded together",
            ));
        }
        if !selection.subtitles.contains(code) {
            selection.subtitles.push(code.clone());
        }
    }

    let trim_stamps = match &request.trim {
        None => None,
        Some(_) if is_playlist => return Err(Refusal::invalid("trim is only for single videos")),
        Some(Trim { start, end, .. }) => {
            let length = media.duration.unwrap_or(f64::INFINITY);
            if !(0.0 <= *start && start < end && *end <= length.ceil()) {
                return Err(Refusal::invalid(
                    "trim needs a start before its end, both in seconds within the video",
                ));
            }
            Some(vec![*start, *end])
        }
    };
    selection.config = DownloadConfig {
        output_format: request.output_format.clone(),
        embed_metadata: request.embed_metadata,
        embed_thumbnail: request.embed_thumbnail,
        trim_stamps,
        precise_cuts: request.trim.as_ref().is_some_and(|trim| trim.precise),
        ..DownloadConfig::default()
    };

    if settings.use_custom_commands {
        let text = "Custom commands are turned on in NeoDLP's settings, so downloads can only be started in the app";
        return Err(Refusal::new(409, "custom_commands", text));
    }
    let summary = Summary::new(media, &choices, &selection, settings);
    // The best format of some playlists isn't known before they are downloaded.
    if !summary.can_start || (!is_playlist && !has_format(&choices, &selection)) {
        return Err(Refusal::invalid("The video has no such format"));
    }
    if let Some(format) = &request.output_format {
        let only_audio =
            selection.mode == DownloadMode::Selective && summary.file_type == FileType::Audio;
        let (kind, possible) = if only_audio {
            ("audio", AUDIO_OUTPUT)
        } else {
            ("video", VIDEO_OUTPUT)
        };
        if !possible.contains(&format.as_str()) {
            let possible = possible.join(", ");
            return Err(Refusal::invalid(format!(
                "output_format for {kind} must be one of {possible}"
            )));
        }
    }
    let mut params = summary.start_params(media, &selection);
    params.metadata = (!is_playlist).then(|| found.json.clone());
    Ok(params)
}

fn has_format(choices: &Choices, selection: &Selection) -> bool {
    selection.mode == DownloadMode::Combine || choices.find(&selection.format).is_some()
}

/// One from the list, or a video and one or more audio streams joined with `+`.
fn choose_format(id: &str, choices: &Choices, selection: &mut Selection) -> Result<()> {
    if choices.find(id).is_some() {
        selection.choose_format(id);
        return Ok(());
    }
    let mut parts = id.split('+').map(|id| choices.find(id).ok_or(id));
    let unknown = |id: &str| Refusal::invalid(format!("The video has no format {id}"));
    let video = parts.next().unwrap_or(Err(id)).map_err(unknown)?;
    let audios = parts.collect::<Result<Vec<_>, _>>().map_err(unknown)?;
    let is_audio = |format: &&Format| StreamKind::of(format) == Some(StreamKind::Audio);
    if StreamKind::of(video) != Some(StreamKind::Video)
        || audios.is_empty()
        || !audios.iter().all(is_audio)
    {
        return Err(Refusal::invalid(
            "Only a video without sound can be joined with audio formats",
        ));
    }
    selection.choose_mode(DownloadMode::Combine);
    selection.choose_combine_video(&video.format_id);
    selection.choose_combine_audios(audios.iter().map(|audio| audio.format_id.clone()).collect());
    Ok(())
}

/// `formats` is in yt-dlp's order: the last one is the best.
fn choose_quality(quality: &str, formats: &[Format], selection: &mut Selection) -> Result<()> {
    let of = |kind: StreamKind| {
        formats
            .iter()
            .filter(move |f| StreamKind::of(f) == Some(kind) && f.has_drm != Value::Bool(true))
    };
    let audio = of(StreamKind::Audio).next_back();
    let limit = match quality {
        BEST => {
            selection.choose_format(BEST);
            return Ok(());
        }
        "audio" => {
            let audio =
                audio.ok_or_else(|| Refusal::invalid("There is no format with only audio"))?;
            selection.choose_format(&audio.format_id);
            return Ok(());
        }
        size => size
            .strip_suffix('p')
            .unwrap_or(size)
            .parse::<u32>()
            .ok()
            .filter(|size| *size > 0),
    };
    let limit = limit
        .ok_or_else(|| Refusal::invalid("quality must be best, audio or a height such as 1080p"))?;
    let best = |kind| {
        let fitting =
            of(kind).filter(|format| size(format) > 0.0 && size(format) <= f64::from(limit));
        // The last one of the largest.
        fitting.max_by(|a, b| size(a).total_cmp(&size(b)))
    };
    let (silent, complete) = (best(StreamKind::Video), best(StreamKind::Combined));
    match (silent, audio, complete) {
        (Some(video), Some(audio), complete)
            if complete.is_none_or(|complete| size(complete) <= size(video)) =>
        {
            selection.choose_mode(DownloadMode::Combine);
            selection.choose_combine_video(&video.format_id);
            selection.choose_combine_audios(vec![audio.format_id.clone()]);
        }
        (_, _, Some(complete)) => selection.choose_format(&complete.format_id),
        (Some(video), None, None) => selection.choose_format(&video.format_id),
        _ => {
            return Err(Refusal::invalid(format!(
                "There is no video of {limit}p or less"
            )))
        }
    }
    Ok(())
}

fn download_json(download: &DownloadState) -> Value {
    let record = &download.record;
    let active = [Status::Starting, Status::Downloading]
        .map(Status::as_str)
        .contains(&record.download_status.as_str());
    let completed = record.download_status == Status::Completed.as_str();
    // Not the size in the record: yt-dlp only estimates it. A playlist has a folder.
    let path = record.filepath.as_ref().filter(|_| completed);
    let file = path
        .and_then(|path| std::fs::metadata(path).ok())
        .filter(|file| file.is_file());
    let playlist = record.playlist_id.as_ref().map(|_| {
        json!({
            "title": download.playlist_title,
            "url": download.playlist_url,
            "items": record.playlist_indices,
        })
    });
    json!({
        "id": record.download_id,
        "status": record.download_status,
        "title": library::title(download),
        "url": download.url,
        "site": download.host,
        "channel": download.channel,
        "duration": download.duration_string.as_deref().filter(|text| !text.is_empty()).map(format::duration_string),
        "thumbnail": download.thumbnail,
        "format_id": record.format_id,
        "kind": record.filetype,
        "resolution": record.resolution,
        "extension": record.ext,
        "playlist": playlist,
        "progress_percent": if completed { Some(100.0) } else { record.progress },
        "downloaded_bytes": record.downloaded,
        "total_bytes": record.total,
        "speed_bytes_per_second": record.speed.filter(|_| active),
        "eta_seconds": record.eta.filter(|_| active),
        "file_path": record.filepath,
        "file_bytes": file.map(|file| file.len()),
        "error": record.error_message,
        "created_at": download.created_at,
        "completed_at": record.completed_at,
    })
}

#[cfg(test)]
#[path = "service_tests.rs"]
pub mod tests;
