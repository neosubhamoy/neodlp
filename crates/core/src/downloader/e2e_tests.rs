//! End-to-end check against the real yt-dlp: the real manager, runner, process layer and parser
//! download a file from a local HTTP server. Opt-in, because it needs the bundled binary:
//!
//!     cargo test --lib e2e -- --ignored --nocapture
//!
//! Set `NEODLP_YTDLP` to use a different yt-dlp than the one `cargo xtask download` fetched.

use super::manager::{
    Events, LogLevel, Manager, Paths, ProgressEvent, Runner, Spawned, StartParams,
};
use super::process::kill_process_tree;
use super::repo::testing::{memory_repo, set_setting};
use super::repo::DownloadState;
use super::runner::spawn_command;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::process::Command;

const FILE_NAME: &str = "日本語のタイトル café 🎬.mp4";
const FILE_SIZE: usize = 3 * 1024 * 1024;

struct RealRunner(PathBuf);

impl Runner for RealRunner {
    fn spawn(&self, args: Vec<String>) -> io::Result<Spawned> {
        let mut command = Command::new(&self.0);
        command.args(args);
        spawn_command(command)
    }

    fn kill(&self, pid: u32) {
        let _ = kill_process_tree(pid);
    }
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<String>>>);

impl Events for Recorder {
    fn state(&self, state: &DownloadState) {
        self.0.lock().unwrap().push(format!("state:{}", state.record.download_status));
    }
    fn progress(&self, _: &ProgressEvent) {
        self.0.lock().unwrap().push("progress".into());
    }
    fn removed(&self, id: &str) {
        self.0.lock().unwrap().push(format!("removed:{id}"));
    }
    fn log(&self, level: LogLevel, source: &str, message: &str) {
        println!("[{level:?}] {source}: {message}");
    }
}

/// Serves `FILE_SIZE` bytes of `video/mp4` for any path, so yt-dlp's generic extractor treats the
/// URL as a direct media link.
async fn serve_video() -> u16 {
    serve("video/mp4", (0..FILE_SIZE).map(|i| (i % 251) as u8).collect()).await
}

async fn serve(content_type: &'static str, body: Vec<u8>) -> u16 {
    let body = Arc::new(body);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let mut request = Vec::new();
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&buf[..n]),
                    }
                }
                let is_head = request.starts_with(b"HEAD");
                // FFmpeg asks for a part when it seeks.
                let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
                let part = request.split("range: bytes=").nth(1).and_then(|range| {
                    range.split('-').next()?.parse::<usize>().ok()
                });
                let from = part.unwrap_or(0).min(body.len());
                let status = match part {
                    Some(_) => format!(
                        "206 Partial Content\r\nContent-Range: bytes {from}-{}/{}",
                        body.len() - 1,
                        body.len()
                    ),
                    None => "200 OK".into(),
                };
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    body.len() - from
                );
                let _ = socket.write_all(header.as_bytes()).await;
                if !is_head {
                    let _ = socket.write_all(&body[from..]).await;
                }
                let _ = socket.shutdown().await;
            });
        }
    });
    port
}

/// Panics when missing: a skipped check must not look like a passed one.
fn ytdlp_binary() -> PathBuf {
    let path = std::env::var_os("NEODLP_YTDLP")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::sidecar::testing::bundled("yt-dlp"));
    assert!(path.exists(), "{} not found; run `cargo xtask download`", path.display());
    path
}

#[tokio::test]
#[ignore = "needs the bundled yt-dlp binary; run with --ignored"]
async fn downloads_a_non_ascii_file_with_the_real_ytdlp() {
    download_a_non_ascii_file(false).await;
}

/// What was chosen in the browser isn't looked up again.
#[tokio::test]
#[ignore = "needs the bundled yt-dlp binary; run with --ignored"]
async fn downloads_what_the_browser_detected() {
    download_a_non_ascii_file(true).await;
}

async fn download_a_non_ascii_file(detected: bool) {
    let ytdlp = ytdlp_binary();
    let work = std::env::temp_dir().join(format!("neodlp-e2e-{detected}-{}", std::process::id()));
    let (temp_dir, download_dir) = (work.join("tmp"), work.join("out"));
    let _ = std::fs::remove_dir_all(&work);

    let port = serve_video().await;
    let url = format!("http://127.0.0.1:{port}/{}", urlencoding_path(FILE_NAME));

    let repo = memory_repo().await;
    // The app defaults to --restrict-filenames, which would transliterate away the very characters
    // this test is about, so turn the filename restrictions off.
    for key in ["restrict_filenames", "windows_filenames", "unique_filenames"] {
        set_setting(&repo, key, serde_json::json!(false)).await;
    }
    let events = Recorder::default();
    let manager = Manager::new(repo.clone(), RealRunner(ytdlp), events.clone(), None);
    manager.set_paths(Paths {
        temp_dir: temp_dir.to_string_lossy().into(),
        download_dir: download_dir.to_string_lossy().into(),
    });

    let metadata = match detected {
        true => Some(Arc::new(manager.detect(&url).await.unwrap())),
        false => None,
    };
    let id = manager
        .start_download(StartParams {
            url: url.clone(),
            selected_format: "best".into(),
            metadata,
            ..Default::default()
        })
        .await
        .unwrap_or_else(|e| panic!("start_download failed: {e}"));

    let state = tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            let state = repo.fetch_by_id(&id).await.unwrap().unwrap();
            if matches!(state.record.download_status.as_str(), "completed" | "errored") {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("download did not finish in time");

    println!("final row: {:#?}", state.record);
    assert_eq!(
        state.record.download_status, "completed",
        "error: {:?}",
        state.record.error_message
    );

    let path = PathBuf::from(state.record.filepath.clone().expect("a final file path"));
    assert!(path.exists(), "downloaded file missing: {path:?}");
    assert_eq!(std::fs::metadata(&path).unwrap().len(), FILE_SIZE as u64);
    assert_eq!(state.record.ext.as_deref(), Some("mp4"));
    assert!(
        path.to_string_lossy().contains("café"),
        "non-ASCII characters must survive in the path: {path:?}"
    );
    assert!(state.record.completed_at.is_some());
    assert_eq!(manager.running_count(), 0);

    // The row is saved right before the event is sent.
    let mut log = Vec::new();
    for _ in 0..50 {
        log = events.0.lock().unwrap().clone();
        if log.last().is_some_and(|event| event == "state:completed") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(log.iter().any(|e| e == "state:downloading"), "{log:?}");
    assert_eq!(log.last().map(String::as_str), Some("state:completed"));

    let _ = std::fs::remove_dir_all(&work);
}

/// The only keyframes of the source are far from where it is cut.
#[tokio::test]
#[ignore = "needs the bundled binaries; run with --ignored"]
async fn precise_cuts_start_where_they_should() {
    let work = std::env::temp_dir().join(format!("neodlp-e2e-cuts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let programs = work.join("programs");
    std::fs::create_dir_all(&programs).unwrap();
    // yt-dlp looks for them by their plain names.
    for name in ["ffmpeg", "ffprobe", "deno"] {
        let file = programs.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(crate::sidecar::testing::bundled(name), file).unwrap();
    }
    let source = work.join("source.webm");
    let made = Command::new(programs.join("ffmpeg"))
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=12"])
        .args(["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "150"])
        .arg(&source)
        .status()
        .await
        .unwrap();
    assert!(made.success());
    let port = serve("video/webm", std::fs::read(&source).unwrap()).await;
    let url = format!("http://127.0.0.1:{port}/source.webm");

    let repo = memory_repo().await;
    let manager = Manager::new(repo.clone(), RealRunner(ytdlp_binary()), Recorder::default(), Some(&programs));
    manager.set_paths(Paths {
        temp_dir: work.join("tmp").to_string_lossy().into(),
        download_dir: work.join("out").to_string_lossy().into(),
    });
    // Without this, the length of a plain file isn't known and nothing can be trimmed.
    let mut metadata = manager.detect(&url).await.unwrap();
    metadata["duration"] = 12.into();
    let format = metadata["formats"][0]["format_id"].as_str().unwrap().to_owned();
    let metadata = Arc::new(metadata);

    let mut lengths = Vec::new();
    for precise in [false, true] {
        let mut params = StartParams {
            url: url.clone(),
            selected_format: format.clone(),
            metadata: Some(metadata.clone()),
            ..Default::default()
        };
        params.download_config.trim_stamps = Some(vec![8.0, 10.0]);
        params.download_config.precise_cuts = precise;
        let id = manager.start_download(params).await.unwrap();
        let state = tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                let state = repo.fetch_by_id(&id).await.unwrap().unwrap();
                if matches!(state.record.download_status.as_str(), "completed" | "errored") {
                    return state;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("download did not finish in time");
        assert_eq!(state.record.error_message, None);
        let probed = Command::new(programs.join("ffprobe"))
            .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
            .arg(state.record.filepath.expect("a final file path"))
            .output()
            .await
            .unwrap();
        lengths.push(String::from_utf8_lossy(&probed.stdout).trim().parse::<f64>().unwrap());
    }
    println!("lengths: {lengths:?}");
    assert!(lengths[0] > 4.0, "starts at the keyframe before: {lengths:?}");
    assert!((lengths[1] - 2.0).abs() < 0.1, "{lengths:?}");
    let _ = std::fs::remove_dir_all(&work);
}

/// The size, type and name are those of the audio file.
#[tokio::test]
#[ignore = "needs the bundled binaries; run with --ignored"]
async fn only_the_sound_of_a_video_is_kept() {
    let work = std::env::temp_dir().join(format!("neodlp-e2e-extract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let programs = work.join("programs");
    std::fs::create_dir_all(&programs).unwrap();
    for name in ["ffmpeg", "ffprobe", "deno"] {
        let file = programs.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(crate::sidecar::testing::bundled(name), file).unwrap();
    }
    let source = work.join("source.webm");
    let made = Command::new(programs.join("ffmpeg"))
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=4"])
        .args(["-f", "lavfi", "-i", "sine=d=4", "-c:a", "libopus"])
        .args(["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8"])
        .arg(&source)
        .status()
        .await
        .unwrap();
    assert!(made.success());
    let port = serve("video/webm", std::fs::read(&source).unwrap()).await;

    let repo = memory_repo().await;
    let manager = Manager::new(repo.clone(), RealRunner(ytdlp_binary()), Recorder::default(), Some(&programs));
    manager.set_paths(Paths {
        temp_dir: work.join("tmp").to_string_lossy().into(),
        download_dir: work.join("out").to_string_lossy().into(),
    });
    for (output, ext, codec) in [(None, "opus", "opus"), (Some("mp3"), "mp3", "mp3"), (Some("m4a"), "m4a", "aac")] {
        let url = format!("http://127.0.0.1:{port}/{ext}.webm");
        let metadata = manager.detect(&url).await.unwrap();
        let mut params = StartParams {
            url,
            selected_format: metadata["formats"][0]["format_id"].as_str().unwrap().into(),
            ..Default::default()
        };
        params.download_config.extract_audio = true;
        params.download_config.embed_metadata = Some(true);
        params.download_config.output_format = output.map(Into::into);
        let id = manager.start_download(params).await.unwrap();
        let state = tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                let state = repo.fetch_by_id(&id).await.unwrap().unwrap();
                if matches!(state.record.download_status.as_str(), "completed" | "errored") {
                    return state;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("download did not finish in time");
        assert_eq!(state.record.error_message, None);
        assert!(super::video::is_extracted(&state.record));
        assert_eq!(state.record.ext.as_deref(), Some(ext));
        let file = PathBuf::from(state.record.filepath.expect("a final file path"));
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.contains("audio") && name.ends_with(ext), "{name}");
        let size = std::fs::metadata(&file).unwrap().len();
        assert_eq!(state.record.filesize, Some(size as i64));
        let probed = Command::new(programs.join("ffprobe"))
            .args(["-v", "error", "-show_entries", "stream=codec_name", "-of", "csv=p=0"])
            .arg(&file)
            .output()
            .await
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&probed.stdout).trim(), codec);
    }
    let left = std::fs::read_dir(work.join("out")).unwrap().count();
    assert_eq!(left, 3, "the videos are gone");
    let _ = std::fs::remove_dir_all(&work);
}

/// Percent-encodes everything outside the unreserved set (the file name is the URL path).
fn urlencoding_path(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
