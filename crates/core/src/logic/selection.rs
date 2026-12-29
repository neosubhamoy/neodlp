//! Choosing what to download: which formats and subtitles are on offer, what is selected, and
//! what the bottom bar says and sends for it.

use super::format::{bitrate, duration, file_size};
use super::formats::{common_formats, common_subtitles, merged_best, sort_by_bitrate, StreamKind};
use super::media::{Format, Media, MediaKind, Subtitles};
use crate::downloader::manager::StartParams;
use crate::downloader::model::{DownloadConfig, FileType};
use crate::downloader::settings::DownloadSettings;
use crate::downloader::video::extracted_ext;

/// The format id that leaves the choice to yt-dlp.
pub const BEST: &str = "best";
const AUTO_CAPTION: &str = "-orig";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    pub code: String,
    pub name: String,
}

/// Everything on offer for a video, or for the selected videos of a playlist.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choices {
    /// What yt-dlp would choose.
    pub best: Option<Format>,
    pub audio: Vec<Format>,
    /// Without sound.
    pub video: Vec<Format>,
    pub combined: Vec<Format>,
    /// YouTube only: each AV1 stream paired with a fitting Opus one.
    pub presets: Vec<Format>,
    pub languages: Vec<Language>,
}

/// Formats of one kind.
pub struct Group<'a> {
    pub id: &'static str,
    pub title: &'static str,
    pub formats: &'a [Format],
}

impl Choices {
    pub fn new(media: &Media, playlist_items: &[u32]) -> Self {
        let (best, formats, subtitles, captions) = match media.kind {
            MediaKind::Video => (
                media.requested_downloads.first().cloned(),
                media.formats.clone(),
                media.subtitles.clone().unwrap_or_default(),
                media.automatic_captions.clone().unwrap_or_default(),
            ),
            MediaKind::Playlist => (
                merged_best(media, playlist_items),
                common_formats(media, playlist_items),
                common_subtitles(media, playlist_items, |m| m.subtitles.as_ref()),
                common_subtitles(media, playlist_items, |m| m.automatic_captions.as_ref()),
            ),
            MediaKind::Unsupported => return Self::default(),
        };
        Self {
            best,
            audio: sorted(&formats, |f| StreamKind::of(f) == Some(StreamKind::Audio)),
            video: sorted(&formats, |f| StreamKind::of(f) == Some(StreamKind::Video)),
            combined: sorted(&formats, |f| StreamKind::of(f) == Some(StreamKind::Combined)),
            presets: if media.is_youtube() { presets(&formats) } else { Vec::new() },
            languages: languages(&subtitles, &captions),
        }
    }

    /// All but the best one, as they are listed.
    pub fn groups(&self) -> Vec<Group<'_>> {
        let silent = self.video.iter().all(|format| format.acodec.as_deref() == Some("none"));
        [
            ("presets", "Quality Presets", &self.presets),
            ("audio", "Audio", &self.audio),
            ("video", if silent { "Video (no audio)" } else { "Video" }, &self.video),
            ("combined", "Video", &self.combined),
        ]
        .into_iter()
        .filter(|(_, _, formats)| !formats.is_empty())
        .map(|(id, title, formats)| Group { id, title, formats })
        .collect()
    }

    fn all(&self) -> impl Iterator<Item = &Format> {
        self.audio.iter().chain(&self.video).chain(&self.combined).chain(&self.presets)
    }

    pub fn find(&self, format_id: &str) -> Option<&Format> {
        if format_id == BEST {
            self.best.as_ref()
        } else {
            self.all().find(|format| format.format_id == format_id)
        }
    }
}

fn sorted(formats: &[Format], keep: impl Fn(&Format) -> bool) -> Vec<Format> {
    let mut kept: Vec<Format> = formats.iter().filter(|format| keep(format)).cloned().collect();
    sort_by_bitrate(&mut kept);
    kept
}

fn presets(formats: &[Format]) -> Vec<Format> {
    let starts_with = |codec: &Option<String>, name| codec.as_deref().is_some_and(|c| c.starts_with(name));
    let videos = sorted(formats, |f| starts_with(&f.vcodec, "av01"));
    let audios = sorted(formats, |f| starts_with(&f.acodec, "opus"));
    let (Some(best_audio), Some(smallest_audio)) = (audios.first(), audios.last()) else {
        return Vec::new();
    };
    let joined = |a: &Option<String>, b: &Option<String>| {
        Some(format!("{}+{}", a.as_deref().unwrap_or_default(), b.as_deref().unwrap_or_default()))
    };
    let sum = |a: Option<f64>, b: Option<f64>| Some(known(a)? + known(b)?);
    videos
        .into_iter()
        .map(|video| {
            let note = video.format_note.as_deref().unwrap_or_default();
            let small = note.starts_with("144p") || note.starts_with("240p");
            let audio = if small { smallest_audio } else { best_audio };
            Format {
                format: joined(&video.format, &audio.format),
                format_id: format!("{}+{}", video.format_id, audio.format_id),
                format_note: joined(&video.format_note, &audio.format_note),
                filesize_approx: sum(video.filesize_approx, audio.filesize_approx),
                tbr: sum(video.tbr, audio.tbr),
                acodec: audio.acodec.clone(),
                audio_ext: audio.audio_ext.clone(),
                ext: Some("webm".into()),
                ..video
            }
        })
        .collect()
}

/// yt-dlp sometimes reports 0 for what it doesn't know.
fn known(value: Option<f64>) -> Option<f64> {
    value.filter(|value| *value != 0.0)
}

/// Uploaded subtitles, then the automatic captions in the video's own language.
fn languages(subtitles: &Subtitles, captions: &Subtitles) -> Vec<Language> {
    fn list<'a>(from: &'a Subtitles, suffix: &'a str) -> impl Iterator<Item = Language> + 'a {
        from.iter().map(move |(code, files)| {
            let name = files.first().and_then(|file| file.name.as_deref()).filter(|name| !name.is_empty());
            Language { code: code.clone(), name: format!("{}{suffix}", name.unwrap_or(code)) }
        })
    }
    let mut all: Vec<Language> = list(subtitles, "").filter(|l| l.code != "live_chat").collect();
    for caption in list(captions, " [auto-generated]").filter(|l| l.code.ends_with(AUTO_CAPTION)) {
        if !all.iter().any(|known| known.code == caption.code) {
            all.push(caption);
        }
    }
    all
}

/// Uploaded subtitles and automatic captions can't be downloaded together.
pub fn can_choose_subtitle(code: &str, chosen: &[String]) -> bool {
    let automatic = code.ends_with(AUTO_CAPTION);
    chosen.iter().all(|other| other.ends_with(AUTO_CAPTION) == automatic)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DownloadMode {
    #[default]
    Selective,
    /// One video stream merged with one or more audio streams.
    Combine,
    /// Only the sound of a stream that has both.
    Extract,
}

/// What the user has picked on the downloader page.
#[derive(Debug, Clone)]
pub struct Selection {
    pub mode: DownloadMode,
    /// The format id chosen in selective mode.
    pub format: String,
    pub combine_video: String,
    pub combine_audios: Vec<String>,
    /// The format whose sound is extracted.
    pub extract: String,
    pub subtitles: Vec<String>,
    /// 1-based positions; never empty.
    pub playlist_items: Vec<u32>,
    pub config: DownloadConfig,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            mode: DownloadMode::default(),
            format: BEST.into(),
            combine_video: String::new(),
            combine_audios: Vec::new(),
            extract: String::new(),
            subtitles: Vec::new(),
            playlist_items: vec![1],
            config: DownloadConfig::default(),
        }
    }
}

// The configuration belongs to the streams it was made for, so changing those resets it.
impl Selection {
    pub fn choose_mode(&mut self, mode: DownloadMode) {
        self.mode = mode;
        self.config = DownloadConfig::default();
    }

    pub fn choose_format(&mut self, format_id: &str) {
        self.format = format_id.into();
        self.config = DownloadConfig::default();
    }

    pub fn choose_combine_video(&mut self, format_id: &str) {
        self.combine_video = format_id.into();
        self.config = DownloadConfig::default();
    }

    pub fn choose_combine_audios(&mut self, format_ids: Vec<String>) {
        self.combine_audios = format_ids;
        self.config = DownloadConfig::default();
    }

    pub fn choose_extract(&mut self, format_id: &str) {
        self.extract = format_id.into();
        self.config = DownloadConfig::default();
    }

    /// Other videos have other formats, so everything but the mode starts over. Deselecting the
    /// last video is ignored.
    pub fn choose_playlist_items(&mut self, positions: Vec<u32>) {
        if !positions.is_empty() {
            *self = Self { mode: self.mode, playlist_items: positions, ..Self::default() };
        }
    }

    /// Whether the streams to download are picked, which the trimmer and configuration need too.
    pub fn is_complete(&self) -> bool {
        match self.mode {
            DownloadMode::Selective => !self.format.is_empty(),
            DownloadMode::Combine => !self.combine_video.is_empty() && !self.combine_audios.is_empty(),
            DownloadMode::Extract => !self.extract.is_empty(),
        }
    }

    /// The output format forced for this download.
    fn forced_format(&self) -> Option<&str> {
        forced(self.config.output_format.as_deref().unwrap_or_default())
    }

    pub fn embeds_metadata(&self, file_type: FileType, settings: &DownloadSettings) -> bool {
        self.config.embed_metadata.unwrap_or_else(|| {
            self.by_kind(file_type, settings.embed_video_metadata, settings.embed_audio_metadata)
        })
    }

    pub fn embeds_thumbnail(&self, file_type: FileType, settings: &DownloadSettings) -> bool {
        self.config.embed_thumbnail.unwrap_or_else(|| {
            self.by_kind(file_type, settings.embed_video_thumbnail, settings.embed_audio_thumbnail)
        })
    }

    fn by_kind(&self, file_type: FileType, for_video: bool, for_audio: bool) -> bool {
        match file_type {
            _ if self.mode == DownloadMode::Combine => for_video,
            FileType::Video | FileType::VideoAudio => for_video,
            FileType::Audio => for_audio,
            FileType::Unknown => false,
        }
    }
}

fn forced(format: &str) -> Option<&str> {
    Some(format).filter(|format| !format.is_empty() && *format != "auto")
}

/// The bottom bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub title: String,
    /// e.g. `Auto - WEBM (1920x1080) HDR10 • ESUB • 12.00 MB`
    pub text: String,
    /// Of the format chosen in selective mode, and audio if that is extracted.
    pub file_type: FileType,
    pub can_start: bool,
    /// Estimates; 0 when unknown.
    pub total_tbr: f64,
    pub total_filesize: f64,
    several_audios: bool,
}

/// The parts of the text that differ between the modes.
struct Description {
    kind: String,
    resolution: String,
    dynamic_range: Option<String>,
    size: String,
    tbr: f64,
    filesize: f64,
}

const UNKNOWN_SIZE: &str = "unknown filesize";

impl Summary {
    pub fn new(
        media: &Media,
        choices: &Choices,
        selection: &Selection,
        settings: &DownloadSettings,
    ) -> Self {
        let extract = selection.mode == DownloadMode::Extract;
        let format = if extract {
            choices.combined.iter().find(|format| format.format_id == selection.extract)
        } else {
            choices.find(&selection.format)
        };
        let file_type = if extract {
            FileType::Audio
        } else {
            FileType::from_codecs(
                format.and_then(|f| f.vcodec.as_deref()),
                format.and_then(|f| f.acodec.as_deref()),
            )
        };
        let audios: Vec<&Format> =
            choices.all().filter(|f| selection.combine_audios.contains(&f.format_id)).collect();

        let (description, has_streams, missing) = match selection.mode {
            DownloadMode::Combine => {
                let video = choices.find(&selection.combine_video);
                (
                    describe_combined(video, &audios, selection, settings),
                    selection.is_complete(),
                    "Choose a video and audio streams to combine",
                )
            }
            DownloadMode::Selective => (
                describe_single(format, file_type, selection, settings),
                format.is_some(),
                "Select a stream to download",
            ),
            DownloadMode::Extract => (
                describe_extracted(format, selection, settings),
                format.is_some(),
                "Select a stream to extract the audio from",
            ),
        };
        let sponsorblock =
            settings.use_sponsorblock || forced(selection.config.sponsorblock.as_deref().unwrap_or("")).is_some();
        let text = if has_streams {
            let mut parts = vec![format!("{} ({})", description.kind, description.resolution)];
            parts.extend(description.dynamic_range);
            parts.extend((!extract && !selection.subtitles.is_empty()).then(|| "• ESUB".into()));
            parts.extend(sponsorblock.then(|| "• SPBLOCK".into()));
            parts.push(format!("• {}", description.size));
            parts.join(" ")
        } else {
            missing.into()
        };

        Self {
            title: title(media, &selection.playlist_items),
            text,
            file_type,
            can_start: selection.is_complete()
                && (selection.mode != DownloadMode::Combine || !audios.is_empty())
                && (!extract || format.is_some())
                && (!settings.use_custom_commands
                    || selection.config.custom_command.as_deref().is_some_and(|id| !id.is_empty())),
            total_tbr: description.tbr,
            total_filesize: description.filesize,
            several_audios: selection.mode == DownloadMode::Combine && audios.len() > 1,
        }
    }

    /// The request that starts what the bar describes.
    pub fn start_params(&self, media: &Media, selection: &Selection) -> StartParams {
        let is_playlist = media.kind == MediaKind::Playlist;
        let extract = selection.mode == DownloadMode::Extract;
        let selected_format = if extract {
            selection.extract.clone()
        } else if selection.mode == DownloadMode::Combine {
            format!("{}+{}", selection.combine_video, selection.combine_audios.join("+"))
        } else if selection.format == BEST && !is_playlist {
            media.requested_downloads.first().map_or(BEST.into(), |format| format.format_id.clone())
        } else {
            selection.format.clone()
        };
        let mut items = selection.playlist_items.clone();
        items.sort_unstable();
        // yt-dlp can't say up front how much several videos or audio streams come to.
        let estimate = (is_playlist && items.len() > 1) || self.several_audios;
        let estimated = |total: f64| Some(total).filter(|total| estimate && *total > 0.0);
        let url = if is_playlist { &media.original_url } else { &media.webpage_url };
        StartParams {
            url: url.clone().unwrap_or_default(),
            selected_format,
            download_config: DownloadConfig { extract_audio: extract, ..selection.config.clone() },
            // Audio files have no place for subtitles.
            selected_subtitles: Some(selection.subtitles.join(",")).filter(|codes| !extract && !codes.is_empty()),
            playlist_items: is_playlist
                .then(|| items.iter().map(u32::to_string).collect::<Vec<_>>().join(",")),
            // The bitrate is mostly the picture's.
            override_tbr: estimated(self.total_tbr).filter(|_| !extract),
            override_filesize: estimated(self.total_filesize).map(|total| total.round() as i64),
            metadata: None,
        }
    }
}

fn title(media: &Media, playlist_items: &[u32]) -> String {
    let title = match (media.kind, playlist_items) {
        (MediaKind::Video, _) => media.title.clone(),
        (MediaKind::Playlist, [one]) => media.entry(*one).and_then(|video| video.title.clone()),
        (MediaKind::Playlist, many) => Some(format!("{} Items", many.len())),
        (MediaKind::Unsupported, _) => None,
    };
    title.unwrap_or_else(|| "Unknown".into())
}

fn notable_range(format: Option<&Format>) -> Option<String> {
    let range = format?.dynamic_range.as_deref()?;
    (!["", "SDR", "auto"].contains(&range)).then(|| range.into())
}

fn describe_single(
    format: Option<&Format>,
    file_type: FileType,
    selection: &Selection,
    settings: &DownloadSettings,
) -> Description {
    let ext = format.and_then(|f| f.ext.as_deref()).filter(|ext| !ext.is_empty());
    let from_settings = match file_type {
        FileType::Video | FileType::VideoAudio => forced(&settings.video_format),
        FileType::Audio => forced(&settings.audio_format),
        FileType::Unknown => None,
    };
    let kind = match (ext, selection.forced_format().or(from_settings)) {
        (None, _) => "Auto - unknown".into(),
        (Some(_), Some(forced)) => format!("Forced - {}", forced.to_uppercase()),
        (Some(ext), None) => format!("Auto - {}", ext.to_uppercase()),
    };
    let resolution = format.and_then(|f| f.resolution.clone()).filter(|r| !r.is_empty());
    let filesize = format.and_then(|f| known(f.filesize_approx));
    Description {
        kind,
        tbr: resolution.as_ref().and(format).and_then(|f| f.tbr).unwrap_or(0.0),
        resolution: resolution.unwrap_or_else(|| "unknown".into()),
        dynamic_range: notable_range(format),
        size: filesize.map_or(UNKNOWN_SIZE.into(), file_size),
        filesize: filesize.unwrap_or(0.0),
    }
}

/// The size is that of the whole stream, which has to be loaded.
fn describe_extracted(
    format: Option<&Format>,
    selection: &Selection,
    settings: &DownloadSettings,
) -> Description {
    let single = describe_single(format, FileType::Audio, selection, settings);
    let original = extracted_ext(format.and_then(|f| f.acodec.as_deref())).unwrap_or("audio");
    let ext = selection.forced_format().or(forced(&settings.audio_format)).unwrap_or(original);
    let source = if single.resolution == "unknown" { "video" } else { &single.resolution };
    Description {
        kind: format!("Extract - {}", ext.to_uppercase()),
        resolution: format!("from {source}"),
        dynamic_range: None,
        ..single
    }
}

fn describe_combined(
    video: Option<&Format>,
    audios: &[&Format],
    selection: &Selection,
    settings: &DownloadSettings,
) -> Description {
    let ext = |format: &Format| format.ext.as_deref().unwrap_or("unknown").to_uppercase();
    let video_ext = video.filter(|f| f.ext.as_deref().is_some_and(|ext| !ext.is_empty())).map(ext);
    let kind = match (selection.forced_format().or(forced(&settings.video_format)), video_ext, audios) {
        (Some(forced), ..) => forced.to_uppercase(),
        (None, None, _) | (None, _, []) => "unknown".into(),
        (None, Some(video), [audio]) => format!("{video} + {}", ext(audio)),
        (None, Some(video), many) => format!("{video} + {} Audio", many.len()),
    };

    let video_tbr = video.and_then(|f| f.tbr).unwrap_or(0.0);
    let sum = |value: fn(&Format) -> Option<f64>| audios.iter().filter_map(|f| value(f)).fold(0.0, |a, b| a + b);
    let audio_tbr = sum(|f| f.tbr);
    let audio_bitrate = match audios {
        [] => None,
        [audio] => known(audio.tbr).map(bitrate),
        _ => Some(bitrate(audio_tbr)),
    };

    let video_size = video.and_then(|f| known(f.filesize_approx));
    let audio_size = sum(|f| f.filesize_approx);
    let filesize = video_size.unwrap_or(0.0) + audio_size;
    // With one audio stream both sizes must be known; with more, any estimate will do.
    let size_known = match audios {
        [] => video_size.is_some(),
        [audio] => video_size.is_some() && known(audio.filesize_approx).is_some(),
        _ => filesize > 0.0,
    };
    Description {
        kind: format!("Combined - {kind}"),
        resolution: format!(
            "{} + {}",
            video.and_then(|f| f.resolution.as_deref()).unwrap_or("unknown"),
            audio_bitrate.as_deref().unwrap_or("unknown")
        ),
        dynamic_range: notable_range(video),
        size: if size_known { file_size(filesize) } else { UNKNOWN_SIZE.into() },
        tbr: video_tbr + audio_tbr,
        filesize,
    }
}

/// The trimmer's state, in whole seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Trim {
    pub start: f64,
    pub end: f64,
    pub duration: f64,
}

impl Trim {
    /// `None` when there is nothing to trim: several videos, or an unknown length.
    pub fn new(media: &Media, selection: &Selection) -> Option<Self> {
        let video = match (media.kind, selection.playlist_items.as_slice()) {
            (MediaKind::Playlist, [one]) => media.entry(*one)?,
            (MediaKind::Playlist, _) => return None,
            _ => media,
        };
        let duration = video.duration.map(f64::floor).filter(|duration| *duration > 0.0)?;
        let (start, end) = match selection.config.trim_stamps.as_deref() {
            Some([start, end]) => (*start, *end),
            _ => (0.0, duration),
        };
        Some(Self { start, end, duration })
    }

    pub fn is_trimmed(&self) -> bool {
        self.start > 0.0 || self.end < self.duration
    }

    pub fn label(&self) -> String {
        if self.is_trimmed() {
            format!("Trimmed • {} - {}", duration(self.start), duration(self.end))
        } else {
            "Untrimmed • Full Duration".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn youtube(formats: Value) -> Media {
        Media::from_json(&json!({
            "_type": "video", "title": "Clip", "webpage_url": "https://youtube.com/watch?v=1",
            "webpage_url_domain": "youtube.com", "duration": 30.9,
            "formats": formats,
            "requested_downloads": [{"format_id": "401+251", "ext": "webm", "resolution": "2160p", "vcodec": "av01",
                "acodec": "opus", "tbr": 900, "filesize_approx": 2048, "dynamic_range": "HDR10"}],
        }))
    }

    fn streams() -> Value {
        json!([
            {"format_id": "sb", "ext": "mhtml", "vcodec": "none", "acodec": "none"},
            {"format_id": "249", "ext": "webm", "format": "low", "format_note": "low", "vcodec": "none", "acodec": "opus", "audio_ext": "webm", "tbr": 50, "filesize_approx": 100},
            {"format_id": "251", "ext": "webm", "format": "high", "format_note": "medium", "vcodec": "none", "acodec": "opus", "audio_ext": "webm", "tbr": 130, "filesize_approx": 300},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "resolution": "audio only", "tbr": 128, "filesize_approx": 200},
            {"format_id": "394", "ext": "mp4", "format": "394 - 144p", "format_note": "144p", "vcodec": "av01.0", "acodec": "none", "tbr": 70, "filesize_approx": 1000},
            {"format_id": "401", "ext": "mp4", "format": "401 - 2160p", "format_note": "2160p", "resolution": "3840x2160", "vcodec": "av01.0", "acodec": "none", "tbr": 800, "filesize_approx": 5000},
            {"format_id": "18", "ext": "mp4", "resolution": "640x360", "vcodec": "avc1", "acodec": "mp4a", "tbr": 400},
        ])
    }

    fn playlist() -> Media {
        let video = |title: &str, id: &str, size: i64| json!({
            "title": title, "duration": 60, "formats": [
                {"format_id": "a", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "resolution": "audio only", "tbr": 100, "filesize_approx": size}],
            "requested_downloads": [{"format_id": id, "ext": "mp4", "resolution": "720p", "vcodec": "x", "acodec": "y", "tbr": 500, "filesize_approx": size}],
        });
        Media::from_json(&json!({
            "_type": "playlist", "original_url": "https://e.com/list",
            "entries": [video("One", "v", 1024), video("Two", "v", 1024), video("Three", "w", 1024)],
        }))
    }

    fn ids(formats: &[Format]) -> Vec<&str> {
        formats.iter().map(|f| f.format_id.as_str()).collect()
    }

    fn combine(video: &str, audios: &[&str]) -> Selection {
        Selection {
            mode: DownloadMode::Combine,
            combine_video: video.into(),
            combine_audios: audios.iter().map(|a| a.to_string()).collect(),
            ..Selection::default()
        }
    }

    fn summary(media: &Media, selection: &Selection, settings: &DownloadSettings) -> Summary {
        Summary::new(media, &Choices::new(media, &selection.playlist_items), selection, settings)
    }

    fn text(media: &Media, selection: &Selection) -> String {
        summary(media, selection, &DownloadSettings::default()).text
    }

    // ---------- choices ----------

    #[test]
    fn formats_are_grouped_and_sorted_and_storyboards_left_out() {
        let c = Choices::new(&youtube(streams()), &[1]);
        assert_eq!(ids(&c.audio), ["251", "140", "249"]);
        assert_eq!(ids(&c.video), ["401", "394"]);
        assert_eq!(ids(&c.combined), ["18"]);
    }

    #[test]
    fn youtube_presets_pair_av1_with_opus() {
        let c = Choices::new(&youtube(streams()), &[1]);
        assert_eq!(ids(&c.presets), ["401+251", "394+249"], "144p and 240p take the smallest audio");
        let best = &c.presets[0];
        assert_eq!(best.format.as_deref(), Some("401 - 2160p+high"));
        assert_eq!(best.format_note.as_deref(), Some("2160p+medium"));
        assert_eq!((best.ext.as_deref(), best.acodec.as_deref()), (Some("webm"), Some("opus")));
        assert_eq!((best.tbr, best.filesize_approx), (Some(930.0), Some(5300.0)));
    }

    #[test]
    fn presets_need_youtube_and_opus() {
        let mut elsewhere = youtube(streams());
        elsewhere.webpage_url_domain = Some("example.com".into());
        assert!(Choices::new(&elsewhere, &[1]).presets.is_empty());
        // The old app crashed on this one.
        let silent = youtube(json!([{"format_id": "401", "vcodec": "av01", "acodec": "none", "filesize_approx": 5}]));
        assert!(Choices::new(&silent, &[1]).presets.is_empty());
    }

    #[test]
    fn a_preset_with_an_unknown_part_has_no_size() {
        let c = Choices::new(&youtube(json!([
            {"format_id": "v", "vcodec": "av01", "acodec": "none", "tbr": 1, "filesize_approx": 1},
            {"format_id": "a", "vcodec": "none", "acodec": "opus"},
        ])), &[1]);
        assert_eq!((c.presets[0].tbr, c.presets[0].filesize_approx), (None, None));
    }

    #[test]
    fn subtitle_languages_list_uploaded_ones_then_the_original_captions() {
        let mut m = youtube(streams());
        m.subtitles = serde_json::from_value(json!({
            "de": [{}], "en": [{"name": "English"}], "live_chat": [{"name": "x"}], "xx": []
        })).unwrap();
        m.automatic_captions = serde_json::from_value(json!({
            "en-orig": [{"name": "English (Original)"}], "fr": [{"name": "French"}], "hi-orig": [{}]
        })).unwrap();
        let languages = Choices::new(&m, &[1]).languages;
        let shown: Vec<_> = languages.iter().map(|l| (l.code.as_str(), l.name.as_str())).collect();
        assert_eq!(shown, [
            ("de", "de"), ("en", "English"), ("xx", "xx"),
            ("en-orig", "English (Original) [auto-generated]"), ("hi-orig", "hi-orig [auto-generated]"),
        ]);
    }

    #[test]
    fn playlist_choices_are_those_the_selected_videos_share() {
        let p = playlist();
        assert_eq!(Choices::new(&p, &[1, 2]).audio[0].filesize_approx, Some(2048.0));
        assert!(Choices::new(&p, &[]).audio.is_empty());
        assert!(Choices::new(&Media::default(), &[1]).audio.is_empty());
    }

    // ---------- selecting ----------

    #[test]
    fn a_new_selection_takes_the_best_format_of_the_first_video() {
        let s = Selection::default();
        assert_eq!((s.mode, s.format.as_str()), (DownloadMode::Selective, "best"));
        assert_eq!(s.playlist_items, [1]);
        assert!(s.combine_video.is_empty() && s.combine_audios.is_empty() && s.subtitles.is_empty());
    }

    fn configured() -> Selection {
        let mut s = combine("401", &["251"]);
        s.format = "18".into();
        s.subtitles = vec!["en".into()];
        s.config.output_format = Some("mkv".into());
        s
    }

    #[test]
    fn choosing_a_stream_or_mode_forgets_the_configuration_only() {
        type Change = fn(&mut Selection);
        let changes: [Change; 5] = [
            |s| s.choose_extract("18"),
            |s| s.choose_format("140"),
            |s| s.choose_combine_video("394"),
            |s| s.choose_combine_audios(vec!["140".into()]),
            |s| s.choose_mode(DownloadMode::Selective),
        ];
        for change in changes {
            let mut s = configured();
            change(&mut s);
            assert_eq!(s.config.output_format, None);
            assert_eq!(s.subtitles, ["en"]);
        }
    }

    #[test]
    fn choosing_playlist_videos_starts_over_but_keeps_the_mode() {
        let mut s = configured();
        s.choose_playlist_items(vec![3, 1]);
        assert_eq!(s.playlist_items, [3, 1]);
        assert_eq!((s.format.as_str(), s.combine_video.as_str()), ("best", ""));
        assert!(s.combine_audios.is_empty() && s.subtitles.is_empty());
        assert_eq!(s.config.output_format, None);
        assert_eq!(s.mode, DownloadMode::Combine);

        let mut s = configured();
        s.choose_playlist_items(vec![]);
        assert_eq!((s.playlist_items.as_slice(), s.format.as_str()), ([1].as_slice(), "18"), "one stays selected");
    }

    #[test]
    fn uploaded_and_automatic_subtitles_do_not_mix() {
        assert!(can_choose_subtitle("en", &[]) && can_choose_subtitle("en-orig", &[]));
        assert!(can_choose_subtitle("de", &["en".into()]));
        assert!(!can_choose_subtitle("en-orig", &["en".into()]));
        assert!(!can_choose_subtitle("en", &["en-orig".into()]));
    }

    // ---------- bottom bar ----------

    #[test]
    fn the_best_format_is_described() {
        let s = summary(&youtube(streams()), &Selection::default(), &DownloadSettings::default());
        assert_eq!(s.title, "Clip");
        assert_eq!(s.text, "Auto - WEBM (2160p) HDR10 • 2.00 KB");
        assert_eq!(s.file_type, FileType::VideoAudio);
        assert!(s.can_start);
    }

    #[test]
    fn subtitles_and_sponsorblock_are_flagged_without_stray_spaces() {
        let m = youtube(streams());
        let mut s = Selection { format: "140".into(), subtitles: vec!["en".into()], ..Selection::default() };
        s.config.sponsorblock = Some("mark".into());
        assert_eq!(text(&m, &s), "Auto - M4A (audio only) • ESUB • SPBLOCK • 200.00 B");
        s.config.sponsorblock = Some("auto".into());
        s.subtitles.clear();
        assert_eq!(text(&m, &s), "Auto - M4A (audio only) • 200.00 B");
        let settings = DownloadSettings { use_sponsorblock: true, ..Default::default() };
        assert_eq!(summary(&m, &s, &settings).text, "Auto - M4A (audio only) • SPBLOCK • 200.00 B");
    }

    #[test]
    fn a_forced_format_comes_from_the_configuration_then_the_settings() {
        let m = youtube(streams());
        let settings = DownloadSettings { video_format: "mkv".into(), audio_format: "mp3".into(), ..Default::default() };
        let mut s = Selection { format: "140".into(), ..Selection::default() };
        assert!(summary(&m, &s, &settings).text.starts_with("Forced - MP3 "));
        s.format = "401".into();
        assert!(summary(&m, &s, &settings).text.starts_with("Forced - MKV "));
        s.config.output_format = Some("mp4".into());
        assert!(summary(&m, &s, &settings).text.starts_with("Forced - MP4 "));
        s.config.output_format = Some("auto".into());
        assert!(summary(&m, &s, &settings).text.starts_with("Forced - MKV "));
        let combined = combine("401", &["251"]);
        assert!(summary(&m, &combined, &settings).text.starts_with("Combined - MKV "));
    }

    #[test]
    fn an_unknown_type_ignores_the_settings_but_not_the_configuration() {
        let mut p = playlist();
        p.kind = MediaKind::Playlist;
        let mut s = Selection { playlist_items: vec![1, 3], ..Selection::default() };
        let settings = DownloadSettings { video_format: "mkv".into(), audio_format: "mp3".into(), ..Default::default() };
        let mixed = summary(&p, &s, &settings);
        assert_eq!((mixed.file_type, mixed.text.as_str()), (FileType::Unknown, "Auto - AUTO (auto) • 2.00 KB"));
        s.config.output_format = Some("mp4".into());
        assert_eq!(summary(&p, &s, &settings).text, "Forced - MP4 (auto) • 2.00 KB");
    }

    #[test]
    fn combined_streams_are_described_with_their_audio() {
        let m = youtube(streams());
        assert_eq!(text(&m, &combine("401", &["251"])), "Combined - MP4 + WEBM (3840x2160 + 130.0 Kbps) • 5.18 KB");
        let two = summary(&m, &combine("401", &["251", "140"]), &DownloadSettings::default());
        assert_eq!(two.text, "Combined - MP4 + 2 Audio (3840x2160 + 258.0 Kbps) • 5.37 KB");
        assert_eq!((two.total_tbr, two.total_filesize), (1058.0, 5500.0));
    }

    fn extract(format: &str) -> Selection {
        Selection { mode: DownloadMode::Extract, extract: format.into(), ..Selection::default() }
    }

    #[test]
    fn the_sound_of_a_stream_with_both_is_extracted() {
        let m = youtube(streams());
        let settings = DownloadSettings::default();
        let mut s = extract("18");
        s.subtitles = vec!["en".into()];
        let bar = summary(&m, &s, &settings);
        assert_eq!(bar.text, "Extract - M4A (from 640x360) • unknown filesize");
        assert_eq!((bar.file_type, bar.can_start), (FileType::Audio, true));
        let params = bar.start_params(&m, &s);
        assert_eq!((params.selected_format.as_str(), params.selected_subtitles), ("18", None));
        assert!(params.download_config.extract_audio);

        let mp3 = DownloadSettings { audio_format: "mp3".into(), video_format: "mkv".into(), ..Default::default() };
        assert!(summary(&m, &s, &mp3).text.starts_with("Extract - MP3 "));
        s.config.output_format = Some("opus".into());
        assert!(summary(&m, &s, &mp3).text.starts_with("Extract - OPUS "));

        // The mode decides, not the configuration.
        let selective = Selection { extract: "18".into(), ..Selection::default() };
        assert!(!summary(&m, &selective, &settings).start_params(&m, &selective).download_config.extract_audio);
    }

    #[test]
    fn only_streams_with_both_can_be_extracted() {
        let m = youtube(streams());
        for format in ["", "251", "401", "401+251", "best", "gone"] {
            let bar = summary(&m, &extract(format), &DownloadSettings::default());
            assert_eq!((bar.text.as_str(), bar.can_start), ("Select a stream to extract the audio from", false), "{format}");
        }
    }

    #[test]
    fn combining_with_an_unknown_size_says_so() {
        let m = youtube(json!([
            {"format_id": "v", "ext": "mp4", "vcodec": "x", "acodec": "none", "filesize_approx": 5},
            {"format_id": "a", "ext": "m4a", "vcodec": "none", "acodec": "x"},
            {"format_id": "b", "ext": "m4a", "vcodec": "none", "acodec": "x"},
        ]));
        assert_eq!(text(&m, &combine("v", &["a"])), "Combined - MP4 + M4A (unknown + unknown) • unknown filesize");
        assert_eq!(text(&m, &combine("v", &["a", "b"])), "Combined - MP4 + 2 Audio (unknown + 0.0 Kbps) • 5.00 B");
    }

    #[test]
    fn incomplete_selections_say_what_is_missing_and_cannot_start() {
        let m = youtube(streams());
        for s in [combine("", &[]), combine("401", &[]), combine("", &["251"])] {
            let bar = summary(&m, &s, &DownloadSettings::default());
            assert_eq!((bar.text.as_str(), bar.can_start), ("Choose a video and audio streams to combine", false));
        }
        let gone = Selection { format: "nope".into(), ..Selection::default() };
        assert_eq!(text(&m, &gone), "Select a stream to download");
        let none = Selection { format: String::new(), ..Selection::default() };
        assert!(!summary(&m, &none, &DownloadSettings::default()).can_start);
    }

    #[test]
    fn custom_commands_must_be_chosen_when_enabled() {
        let settings = DownloadSettings { use_custom_commands: true, ..Default::default() };
        let mut s = Selection::default();
        assert!(!summary(&playlist(), &s, &settings).can_start);
        s.config.custom_command = Some("id".into());
        assert!(summary(&playlist(), &s, &settings).can_start);
    }

    #[test]
    fn a_playlist_title_names_the_video_or_counts_them() {
        let mut s = Selection { playlist_items: vec![2], ..Selection::default() };
        assert_eq!(summary(&playlist(), &s, &DownloadSettings::default()).title, "Two");
        s.playlist_items = vec![1, 2];
        assert_eq!(summary(&playlist(), &s, &DownloadSettings::default()).title, "2 Items");
        s.playlist_items = vec![9];
        assert_eq!(summary(&playlist(), &s, &DownloadSettings::default()).title, "Unknown");
    }

    // ---------- starting ----------

    fn start(media: &Media, selection: &Selection) -> StartParams {
        summary(media, selection, &DownloadSettings::default()).start_params(media, selection)
    }

    #[test]
    fn a_video_starts_with_the_format_ytdlp_chose() {
        let m = youtube(streams());
        let p = start(&m, &Selection::default());
        assert_eq!((p.url.as_str(), p.selected_format.as_str()), ("https://youtube.com/watch?v=1", "401+251"));
        assert_eq!((p.selected_subtitles, p.playlist_items, p.override_tbr, p.override_filesize), (None, None, None, None));
        let chosen = Selection { format: "18".into(), subtitles: vec!["en".into(), "de".into()], ..Selection::default() };
        let p = start(&m, &chosen);
        assert_eq!((p.selected_format.as_str(), p.selected_subtitles.as_deref()), ("18", Some("en,de")));
    }

    #[test]
    fn several_audio_streams_send_the_estimated_totals() {
        let m = youtube(streams());
        let p = start(&m, &combine("401", &["251"]));
        assert_eq!((p.selected_format.as_str(), p.override_tbr, p.override_filesize), ("401+251", None, None));
        let p = start(&m, &combine("401", &["251", "140"]));
        assert_eq!(p.selected_format, "401+251+140");
        assert_eq!((p.override_tbr, p.override_filesize), (Some(1058.0), Some(5500)));
        let p = start(&m, &combine("401", &["251", "gone"]));
        assert_eq!(p.override_tbr, None, "only one of them is on offer");
    }

    #[test]
    fn a_playlist_starts_with_its_items_in_numeric_order() {
        let p = playlist();
        let one = start(&p, &Selection { playlist_items: vec![2], ..Selection::default() });
        assert_eq!((one.url.as_str(), one.selected_format.as_str()), ("https://e.com/list", "best"));
        assert_eq!((one.playlist_items.as_deref(), one.override_filesize), (Some("2"), None));
        let many = start(&p, &Selection { playlist_items: vec![10, 2, 1], ..Selection::default() });
        assert_eq!(many.playlist_items.as_deref(), Some("1,2,10"));
        assert_eq!((many.override_tbr, many.override_filesize), (Some(1000.0), Some(2048)));
    }

    // ---------- trimming and configuration ----------

    #[test]
    fn trimming_works_on_whole_seconds_of_one_video() {
        let trim = Trim::new(&youtube(streams()), &Selection::default()).unwrap();
        assert_eq!((trim.start, trim.end, trim.duration, trim.is_trimmed()), (0.0, 30.0, 30.0, false));
        assert_eq!(trim.label(), "Untrimmed • Full Duration");
        let mut s = Selection { playlist_items: vec![2], ..Selection::default() };
        s.config.trim_stamps = Some(vec![5.0, 60.0]);
        let trim = Trim::new(&playlist(), &s).unwrap();
        assert_eq!(trim.label(), "Trimmed • 00:05 - 01:00");
        s.playlist_items = vec![1, 2];
        assert!(Trim::new(&playlist(), &s).is_none());
        assert!(Trim::new(&Media { duration: Some(0.4), ..youtube(streams()) }, &Selection::default()).is_none());
    }

    #[test]
    fn embedding_follows_the_settings_for_the_kind_of_file_until_overridden() {
        let settings = DownloadSettings { embed_video_metadata: true, embed_audio_thumbnail: true, ..Default::default() };
        let mut s = Selection::default();
        let embed = |s: &Selection, t| (s.embeds_metadata(t, &settings), s.embeds_thumbnail(t, &settings));
        assert_eq!(embed(&s, FileType::Video), (true, false));
        assert_eq!(embed(&s, FileType::Audio), (false, true));
        assert_eq!(embed(&s, FileType::Unknown), (false, false));
        s.mode = DownloadMode::Combine;
        assert_eq!(embed(&s, FileType::Unknown), (true, false), "combining always makes a video");
        s.config.embed_metadata = Some(false);
        s.config.embed_thumbnail = Some(true);
        assert_eq!(embed(&s, FileType::Video), (false, true));
    }
}
