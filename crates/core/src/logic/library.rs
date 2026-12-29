//! How the library describes a download.

use super::events::Download;
use super::format;
use crate::downloader::args::PRECISE;
use crate::downloader::video::is_extracted;
use crate::downloader::repo::DownloadState;
use serde::{Deserialize, Serialize};

const UNKNOWN: &str = "unknown";
const ONGOING: [&str; 3] = ["starting", "downloading", "queued"];

/// What a download is a file of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Several videos of a playlist.
    Playlist,
    Video,
    Audio,
    Unknown,
}

impl Kind {
    pub fn of(download: &DownloadState) -> Self {
        if is_several(download) {
            return Self::Playlist;
        }
        Self::of_file(download)
    }

    /// The same without regard to how many there are.
    pub fn of_file(download: &DownloadState) -> Self {
        match download.record.filetype.as_deref() {
            Some("video" | "video+audio") => Self::Video,
            Some("audio") => Self::Audio,
            _ => Self::Unknown,
        }
    }
}

/// Which of the completed downloads are shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Video,
    Audio,
}

impl Filter {
    /// A playlist counts as what its files are.
    pub fn keeps(self, download: &DownloadState) -> bool {
        match self {
            Self::All => true,
            Self::Video => Kind::of_file(download) == Kind::Video,
            Self::Audio => Kind::of_file(download) == Kind::Audio,
        }
    }
}

/// Whether every word of `query` is in the title, the playlist, the channel or the website.
pub fn matches(download: &DownloadState, query: &str) -> bool {
    let playlist = [&download.playlist_title, &download.playlist_channel, &download.channel];
    let mut text = format!("{}\n{}", download.title, download.host);
    for part in playlist.into_iter().flatten() {
        text.push('\n');
        text.push_str(part);
    }
    let text = text.to_lowercase();
    query.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// How the completed downloads are shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    List,
    Cards,
}

/// How far a download is.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// There is nothing to show.
    None,
    /// Working, but nobody knows how long.
    Indeterminate,
    Known {
        percent: f64,
        /// Which video of the playlist, e.g. `(2/3)`.
        item: Option<String>,
        /// How much of how much, e.g. `(1.00 MB / 2.00 MB)`.
        size: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    Playlist,
    Trimmed,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub kind: BadgeKind,
    pub text: String,
    /// Shown when the pointer rests on it.
    pub details: Option<String>,
}

fn known(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.is_empty())
}

/// Whether several videos of a playlist were selected, which end up in a folder of their own.
pub fn is_several(download: &DownloadState) -> bool {
    let row = &download.record;
    row.playlist_id.is_some() && row.playlist_indices.as_deref().is_some_and(|i| i.contains(','))
}

pub fn is_completed(download: &DownloadState) -> bool {
    download.record.download_status == "completed"
}

/// Whether it is running or waiting to.
pub fn is_ongoing(download: &DownloadState) -> bool {
    ONGOING.contains(&download.record.download_status.as_str())
}

pub fn title(download: &DownloadState) -> &str {
    let playlist = download.playlist_title.as_deref().filter(|_| is_several(download));
    playlist.unwrap_or(&download.title)
}

/// `"title"`, or `playlist "title"`.
pub fn display_name(download: &DownloadState) -> String {
    let several = is_several(download) && download.playlist_title.is_some();
    format!("{}\"{}\"", if several { "playlist " } else { "" }, title(download))
}

/// Who made it and where it is from.
pub fn origin(download: &DownloadState) -> [&str; 2] {
    let channel = if is_several(download) { &download.playlist_channel } else { &download.channel };
    let host = if download.host.is_empty() { UNKNOWN } else { &download.host };
    [known(channel).unwrap_or(UNKNOWN), host]
}

/// The file's type, or how many videos there are; nothing while that isn't known yet.
pub fn file_label(download: &DownloadState) -> Option<String> {
    let row = &download.record;
    if is_several(download) {
        let count = row.playlist_indices.as_deref().unwrap_or_default().split(',').count();
        return Some(format!("Playlist ({count})"));
    }
    let ext = known(&row.ext)?.to_uppercase();
    Some(match known(&row.resolution) {
        Some(resolution) => format!("{ext} ({resolution})"),
        None => ext,
    })
}

/// How long it is, or how many videos the playlist has.
pub fn length(download: &DownloadState) -> String {
    if is_several(download) {
        return download.playlist_n_entries.map_or(UNKNOWN.into(), |count| count.to_string());
    }
    known(&download.duration_string).map_or(UNKNOWN.into(), format::duration_string)
}

pub fn file_size(download: &DownloadState) -> String {
    let size = download.record.filesize.filter(|size| *size > 0);
    size.map_or(UNKNOWN.into(), |size| format::file_size(size as f64))
}

pub fn bitrate(download: &DownloadState) -> String {
    let total = download.record.vbr.unwrap_or(0.0) + download.record.abr.unwrap_or(0.0);
    if total > 0.0 { format::bitrate(total) } else { UNKNOWN.into() }
}

/// What is known about a finished download, in short.
pub fn facts(download: &DownloadState) -> Vec<String> {
    let [channel, _] = origin(download);
    // A playlist's label has the number of videos already.
    let length = (!is_several(download)).then(|| length(download));
    [Some(channel.into()), file_label(download), length, Some(file_size(download))]
        .into_iter()
        .flatten()
        .filter(|fact| fact != UNKNOWN)
        .collect()
}

/// The properties of a finished download.
pub fn badges(download: &DownloadState) -> Vec<Badge> {
    let row = &download.record;
    let several = is_several(download);
    let badge = |kind, text: String, details| Badge { kind, text, details };
    let plain = |text: &str| badge(BadgeKind::Plain, text.into(), None);
    let detailed = |text: &str, details| badge(BadgeKind::Plain, text.into(), Some(details));
    let mut badges = Vec::new();

    if let (Some(_), Some(index), false) = (&row.playlist_id, known(&row.playlist_indices), several) {
        let count = download.playlist_n_entries.map_or(UNKNOWN.into(), |count| count.to_string());
        badges.push(badge(
            BadgeKind::Playlist,
            format!("Playlist ({index} of {count})"),
            Some(format!(
                "{} by {}",
                known(&download.playlist_title).unwrap_or("UNKNOWN PLAYLIST"),
                known(&download.playlist_channel).unwrap_or("UNKNOWN CHANNEL")
            )),
        ));
    }
    if let Some(stamps) = known(&row.trim_stamps) {
        let times: Vec<_> = stamps.split(',').filter_map(|time| time.trim().parse().ok()).collect();
        let details = match times[..] {
            [start, end] => {
                Some(format!("TRIMMED ({} - {})", format::duration(start), format::duration(end)))
            }
            _ => None,
        };
        badges.push(badge(BadgeKind::Trimmed, "TRIMMED".into(), details));
    }
    // The recorded codecs are those of the original.
    let encoded_again = known(&row.trim_stamps).is_some_and(|stamps| stamps.ends_with(PRECISE));
    if !several && !encoded_again {
        // The picture's codec is only recorded, it isn't in the file.
        let video = Some(&row.vcodec).filter(|_| !is_extracted(row));
        let codecs = video.into_iter().chain([&row.acodec]).filter_map(known);
        badges.extend(codecs.map(|codec| plain(&format::codec(codec))));
    }
    if row.format_id.split('+').count() > 2 {
        badges.push(plain("MULTIAUDIO"));
    }
    if let Some(range) = known(&row.dynamic_range).filter(|range| *range != "SDR" && !several) {
        badges.push(plain(range));
    }
    if let Some(subtitles) = known(&row.subtitle_id) {
        badges.push(detailed("ESUB", format!("EMBEDDED SUBTITLE ({subtitles})")));
    }
    if let Some(categories) = known(&row.sponsorblock_mark) {
        badges.push(detailed("SPBLOCK(M)", format!("SPONSORBLOCK MARKED ({categories})")));
    }
    if let Some(categories) = known(&row.sponsorblock_remove) {
        badges.push(detailed("SPBLOCK(R)", format!("SPONSORBLOCK REMOVED ({categories})")));
    }
    badges
}

/// yt-dlp has everything and ffmpeg is at work.
fn is_processing(download: &DownloadState) -> bool {
    let row = &download.record;
    row.download_status == "downloading" && row.status.as_deref() == Some("finished")
}

pub fn progress(download: &DownloadState) -> Progress {
    let row = &download.record;
    if row.download_status == "starting" || is_processing(download) {
        return Progress::Indeterminate;
    }
    let shows = ["downloading", "paused", "errored"].contains(&row.download_status.as_str())
        && row.status.as_deref() != Some("finished");
    match row.progress.filter(|percent| shows && *percent > 0.0) {
        Some(percent) => Progress::Known {
            percent,
            item: known(&row.item).filter(|_| is_several(download)).map(|item| format!("({item})")),
            size: match (row.downloaded.unwrap_or(0), row.total.unwrap_or(0)) {
                (0, _) | (_, 0) => None,
                (downloaded, total) => Some(format!(
                    "({} / {})",
                    format::file_size(downloaded as f64),
                    format::file_size(total as f64)
                )),
            },
        },
        None => Progress::None,
    }
}

/// What an unfinished download is doing, followed by what is known about that.
pub fn status(download: &Download, debug: bool) -> Vec<String> {
    let row = &download.record;
    let errored = row.download_status == "errored";
    let downloading = row.download_status == "downloading";
    let processing = is_processing(download);

    let mut name = row.download_status.clone();
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let mut parts = vec![if processing { "Processing".into() } else { name }];
    if debug || errored {
        parts.push(format!("ID: {}", row.download_id.to_uppercase()));
    }
    if let Some(speed) = row.speed.filter(|speed| downloading && !processing && *speed > 0.0) {
        parts.push(format!("Speed: {}", format::speed(speed)));
    }
    if let Some(frame) = download.frame.filter(|frame| processing && *frame > 0) {
        parts.push(format!("Frame: {frame}"));
        if let Some(fps) = download.fps.filter(|fps| *fps > 0.0) {
            parts.push(format!("FPS: {}", fps.round()));
        }
    }
    if let Some(eta) = row.eta.filter(|eta| downloading && *eta > 0) {
        parts.push(format!("ETA: {}", format::duration(eta as f64)));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video() -> DownloadState {
        let mut video = DownloadState {
            title: "A video".into(),
            host: "youtube.com".into(),
            channel: Some("A channel".into()),
            duration_string: Some("42".into()),
            ..Default::default()
        };
        let row = &mut video.record;
        row.download_id = "01abc".into();
        row.download_status = "completed".into();
        row.format_id = "401+251".into();
        row.filetype = Some("video+audio".into());
        row.ext = Some("mp4".into());
        row.resolution = Some("1920x1080".into());
        row.vcodec = Some("av01.0.08M.08".into());
        row.acodec = Some("opus".into());
        row.filesize = Some(1_572_864);
        row.vbr = Some(2500.0);
        row.abr = Some(128.0);
        video
    }

    #[test]
    fn extracted_audio_has_no_video_codec() {
        let mut audio = video();
        audio.record.filetype = Some("audio".into());
        audio.record.ext = Some("opus".into());
        audio.record.resolution = Some("audio only".into());
        assert_eq!(file_label(&audio).as_deref(), Some("OPUS (audio only)"));
        let texts: Vec<_> = badges(&audio).into_iter().map(|badge| badge.text).collect();
        assert_eq!(texts, ["OPUS"]);
    }

    fn playlist(indices: &str) -> DownloadState {
        let mut playlist = video();
        playlist.record.playlist_id = Some("p".into());
        playlist.record.playlist_indices = Some(indices.into());
        playlist.playlist_title = Some("A playlist".into());
        playlist.playlist_channel = Some("Its channel".into());
        playlist.playlist_n_entries = Some(24);
        playlist
    }

    #[test]
    fn a_search_looks_at_names_and_ignores_case() {
        for query in ["", "  ", "VIDEO", "channel vid", "youtube", "a  channel"] {
            assert!(matches(&video(), query), "{query}");
        }
        for query in ["playlist", "video movie", "mp4"] {
            assert!(!matches(&video(), query), "{query}");
        }
        assert!(matches(&playlist("1,2"), "a playlist its"));
        let german = DownloadState { title: "ÄRGER".into(), ..video() };
        assert!(matches(&german, "ärger"));
    }

    fn running(status: &str) -> Download {
        let mut download = Download::from(video());
        let row = &mut download.state.record;
        row.download_status = status.into();
        row.status = Some("downloading".into());
        row.progress = Some(42.5);
        row.downloaded = Some(1_048_576);
        row.total = Some(2_097_152);
        row.speed = Some(2048.0);
        row.eta = Some(75);
        download
    }

    #[test]
    fn a_video_is_described_by_itself() {
        let video = video();
        assert_eq!(Kind::of(&video), Kind::Video);
        assert_eq!(display_name(&video), "\"A video\"");
        assert_eq!(origin(&video), ["A channel", "youtube.com"]);
        assert_eq!(file_label(&video).as_deref(), Some("MP4 (1920x1080)"));
        assert_eq!(length(&video), "00:42");
        assert_eq!(file_size(&video), "1.50 MB");
        assert_eq!(bitrate(&video), "2.6 Mbps");
    }

    #[test]
    fn several_videos_are_described_by_their_playlist() {
        let several = playlist("1,2,5");
        assert_eq!((Kind::of(&several), Kind::of_file(&several)), (Kind::Playlist, Kind::Video));
        assert_eq!((title(&several), length(&several).as_str()), ("A playlist", "24"));
        assert_eq!(display_name(&several), "playlist \"A playlist\"");
        assert_eq!(origin(&several)[0], "Its channel");
        assert_eq!(file_label(&several).as_deref(), Some("Playlist (3)"));

        let one = playlist("7");
        assert_eq!((Kind::of(&one), title(&one)), (Kind::Video, "A video"));
    }

    #[test]
    fn the_facts_leave_out_what_is_unknown() {
        assert_eq!(facts(&video()), ["A channel", "MP4 (1920x1080)", "00:42", "1.50 MB"]);
        assert_eq!(facts(&playlist("1,2,5")), ["Its channel", "Playlist (3)", "1.50 MB"]);
        assert!(facts(&DownloadState::default()).is_empty());
    }

    #[test]
    fn what_is_missing_is_unknown() {
        let nothing = DownloadState::default();
        assert_eq!(Kind::of(&nothing), Kind::Unknown);
        assert_eq!(origin(&nothing), ["unknown", "unknown"]);
        assert_eq!(file_label(&nothing), None);
        for text in [length(&nothing), file_size(&nothing), bitrate(&nothing)] {
            assert_eq!(text, "unknown");
        }
        assert!(badges(&nothing).is_empty());
    }

    #[test]
    fn badges_list_everything_special() {
        let texts = |of: &DownloadState| -> Vec<String> {
            badges(of).into_iter().map(|badge| badge.text).collect()
        };
        assert_eq!(texts(&video()), ["AV01", "OPUS"]);

        let mut all = playlist("7");
        let row = &mut all.record;
        row.format_id = "401+251+140".into();
        row.dynamic_range = Some("HDR10".into());
        row.trim_stamps = Some("10,95.5".into());
        row.subtitle_id = Some("en,de".into());
        row.sponsorblock_mark = Some("all".into());
        row.sponsorblock_remove = Some("default".into());
        assert_eq!(
            texts(&all),
            [
                "Playlist (7 of 24)", "TRIMMED", "AV01", "OPUS", "MULTIAUDIO", "HDR10", "ESUB",
                "SPBLOCK(M)", "SPBLOCK(R)"
            ]
        );
        let details: Vec<_> = badges(&all).into_iter().filter_map(|badge| badge.details).collect();
        assert_eq!(
            details,
            [
                "A playlist by Its channel",
                "TRIMMED (00:10 - 01:35.5)",
                "EMBEDDED SUBTITLE (en,de)",
                "SPONSORBLOCK MARKED (all)",
                "SPONSORBLOCK REMOVED (default)"
            ]
        );
        // Precise cuts encode the video again, usually with other codecs.
        all.record.trim_stamps = Some("10,95.5,precise".into());
        assert_eq!(texts(&all)[1..3], ["TRIMMED", "MULTIAUDIO"]);
        assert_eq!(badges(&all)[1].details.as_deref(), Some("TRIMMED (00:10 - 01:35.5)"));
        // The codecs of several files may differ.
        all.record.playlist_indices = Some("7,8".into());
        assert_eq!(texts(&all), ["TRIMMED", "MULTIAUDIO", "ESUB", "SPBLOCK(M)", "SPBLOCK(R)"]);
        all.record.trim_stamps = Some("?".into());
        assert_eq!(badges(&all)[0].details, None);
    }

    #[test]
    fn progress_is_shown_once_there_is_some() {
        let known = Progress::Known {
            percent: 42.5,
            item: None,
            size: Some("(1.00 MB / 2.00 MB)".into()),
        };
        for status in ["downloading", "paused", "errored"] {
            assert_eq!(progress(&running(status)), known, "{status}");
        }
        assert_eq!(progress(&running("queued")), Progress::None);
        assert_eq!(progress(&running("starting")), Progress::Indeterminate);

        let mut download = running("downloading");
        download.state.record.status = Some("finished".into());
        assert_eq!(progress(&download), Progress::Indeterminate);
        download.state.record.download_status = "errored".into();
        assert_eq!(progress(&download), Progress::None);

        let mut several = playlist("1,2,3");
        several.record.download_status = "downloading".into();
        several.record.progress = Some(5.0);
        several.record.item = Some("2/3".into());
        let expected = Progress::Known { percent: 5.0, item: Some("(2/3)".into()), size: None };
        assert_eq!(progress(&several), expected);
        several.record.progress = Some(0.0);
        assert_eq!(progress(&several), Progress::None);
    }

    #[test]
    fn the_status_says_what_is_known() {
        assert_eq!(
            status(&running("downloading"), false),
            ["Downloading", "Speed: 2.00 KB/s", "ETA: 01:15"]
        );
        assert_eq!(status(&running("paused"), false), ["Paused"]);
        assert_eq!(status(&running("paused"), true), ["Paused", "ID: 01ABC"]);
        assert_eq!(status(&running("errored"), false), ["Errored", "ID: 01ABC"]);

        let mut download = running("downloading");
        download.state.record.status = Some("finished".into());
        download.frame = Some(11456);
        download.fps = Some(48.7);
        assert_eq!(
            status(&download, false),
            ["Processing", "Frame: 11456", "FPS: 49", "ETA: 01:15"]
        );
    }

    #[test]
    fn a_filter_goes_by_the_type_of_the_files() {
        let mut audio = playlist("1,2");
        audio.record.filetype = Some("audio".into());
        let downloads = [video(), audio, DownloadState::default()];
        let kept = |filter: Filter| downloads.each_ref().map(|download| filter.keeps(download));
        assert_eq!(kept(Filter::All), [true, true, true]);
        assert_eq!(kept(Filter::Video), [true, false, false]);
        assert_eq!(kept(Filter::Audio), [false, true, false]);
    }

    #[test]
    fn a_download_is_ongoing_until_it_stops() {
        for status in ["starting", "downloading", "queued"] {
            assert!(is_ongoing(&running(status)) && !is_completed(&running(status)));
        }
        for status in ["paused", "errored", "completed"] {
            assert!(!is_ongoing(&running(status)));
        }
        assert!(is_completed(&video()));
    }
}
