//! Tries what only works in a real package, for the packaging checks. It has to be copied next to
//! the installed app:
//!
//! - `package_check play <url>` plays the start of a video with the mpv library of the package.
//! - `package_check merge <url>` downloads a video and a sound that yt-dlp has to merge with FFmpeg.
//! - `package_check token` lets the PO-token server make a token, for which it asks YouTube.
//! - `package_check update <nsis|msi|app> <version>` installs the update that is offered to
//!   `version`. Built with `NEODLP_TEST_MANIFEST` and `NEODLP_TEST_KEY`, see `updater/mod.rs`.

use neodlp_core::app::{Core, CorePaths, open_database};
use neodlp_core::downloader::manager::{Paths, StartParams};
use neodlp_core::events::CoreEvent;
use neodlp_core::paths::AppPaths;
use neodlp_core::preview::Previews;
use neodlp_core::preview::source::Source;
use neodlp_core::sidecar::{Launcher, mpv_libraries};
use neodlp_core::updater::Updater;
use neodlp_core::updater::manifest::Package;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["play", url] => tokio::time::timeout(Duration::from_secs(60), play(url))
            .await
            .map_err(|_| "The video took too long")?,
        ["merge", url] => tokio::time::timeout(Duration::from_secs(180), merge(url))
            .await
            .map_err(|_| "The download took too long")?,
        ["token"] => tokio::time::timeout(Duration::from_secs(120), token())
            .await
            .map_err(|_| "The token took too long")?,
        ["update", package, version] => update(package, version).await,
        _ => Err("Usage: package_check play <url> | merge <url> | token | update <nsis|msi|app> <version>".into()),
    }
}

async fn play(url: &str) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = program.parent().ok_or("The program has no folder")?;
    let cache = std::env::temp_dir().join("neodlp-package-check");
    let previews = Previews::new(mpv_libraries(folder), cache);
    let source = Source {
        url: url.into(),
        audio: None,
        headers: Vec::new(),
        cookies: Vec::new(),
    };
    let player = previews
        .open(&source, None)
        .map_err(|e| format!("{e:?}"))?;
    let feed = player.feed();
    let mut pictures = 0;
    let result = loop {
        let (picture, status) = feed.next().await;
        pictures += usize::from(picture.is_some());
        if let Some(e) = status.error {
            break Err(e);
        }
        if status.time > 1. && pictures > 5 {
            println!("{pictures} pictures, {status:?}");
            break Ok(());
        }
    };
    drop(player);
    previews.close();
    tokio::time::sleep(Duration::from_millis(150)).await;
    result
}

/// The app's core as it is installed, but with its files in an empty folder.
async fn core(name: &str) -> Result<(Core, PathBuf), String> {
    let work = std::env::temp_dir().join(format!("neodlp-{name}-check-{}", std::process::id()));
    let folder = |name: &str| work.join(name);
    let pool = open_database(&folder("config")).await?;
    let launcher = Launcher::for_current_app(folder("data")).map_err(|e| e.to_string())?;
    let paths = CorePaths {
        config_dir: folder("config"),
        resource_dir: AppPaths::current()?.resource_dir,
        home_dir: folder("home"),
        cache_dir: folder("cache"),
        extension_config: folder("config").join("msghost-config.json"),
    };
    let (core, mut events) = Core::new(paths, launcher, pool);
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            if let CoreEvent::Log { message, .. } = event {
                println!("{message}");
            }
        }
    });
    Ok((core, work))
}

async fn token() -> Result<(), String> {
    let (core, work) = core("token").await?;
    let free = std::net::TcpListener::bind("127.0.0.1:0").and_then(|listener| listener.local_addr());
    let port = free.map_err(|e| e.to_string())?.port();
    core.pot.start(port)?;
    while !core.pot.status().running {
        if core.pot.status().pid.is_none() {
            return Err("The token server ended by itself".into());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let mut result = Err(String::new());
    // It needs answers from YouTube.
    for _ in 0..3 {
        let request = reqwest::Client::new()
            .post(format!("http://127.0.0.1:{port}/get_pot"))
            .body(r#"{"content_binding":"dQw4w9WgXcQ"}"#);
        let answer = async { request.send().await?.text().await }.await.map_err(|e| e.to_string())?;
        if answer.contains("\"poToken\":\"") {
            result = Ok(println!("Got a token"));
            break;
        }
        result = Err(format!("There is no token: {answer}"));
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    core.shutdown().await;
    let _ = std::fs::remove_dir_all(&work);
    result
}

async fn merge(url: &str) -> Result<(), String> {
    let (core, work) = core("merge").await?;
    let folder = |name: &str| work.join(name);
    core.downloads.set_paths(Paths {
        temp_dir: folder("temporary").to_string_lossy().into(),
        download_dir: folder("downloads").to_string_lossy().into(),
    });
    let start = StartParams {
        url: url.into(),
        selected_format: "bestvideo+bestaudio".into(),
        ..Default::default()
    };
    let id = core.downloads.start_download(start).await?;
    let result = loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let state = core.repo.fetch_by_id(&id).await.map_err(|e| e.to_string())?;
        let download = state.ok_or("The download is gone")?.record;
        match download.download_status.as_str() {
            "completed" => match download.filepath {
                Some(path) if Path::new(&path).is_file() => break Ok(println!("Merged into {path}")),
                path => break Err(format!("The download is completed, but {path:?} doesn't exist")),
            },
            "errored" => break Err(format!("The download failed: {:?}", download.error_message)),
            _ => {}
        }
    };
    core.shutdown().await;
    let _ = std::fs::remove_dir_all(&work);
    result
}

async fn update(package: &str, version: &str) -> Result<(), String> {
    let package = match package {
        "nsis" => Package::Nsis,
        "msi" => Package::Msi,
        "app" => Package::App,
        _ => return Err(format!("There is no updating a {package}")),
    };
    let updater = Updater::new(Some(package));
    let found = updater.find(version).await?.ok_or("No update was found")?;
    println!("Found {}", found.version);
    let next = updater.download(|_| {}).await?.install().await?;
    println!("{next:?}");
    Ok(())
}
