//! Fetches the programs and libraries the app is shipped with.

use crate::target::{Arch, Os, Target, binaries};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

const YT_DLP: &str = "2026.12.18.232715";
const DENO: &str = "2.9.9";
const ARIA2: &str = "1.37.0";
const POT: &str = "0.8.1";
/// Needs macOS 12, see `bundle::macos`.
const FFMPEG_MACOS_ARM: &str = "1795207104_9.1";
/// LGPL builds, see `packaging/licenses`.
const MPV_MACOS: &str = "v0.7.3";
/// A copy from zhongfly/mpv-winbuild, which deletes its releases after a month.
const MPV_WINDOWS: &str = "20261225-git-af4a2cd749";
/// mpv doesn't load without it, and not every graphics driver brings it.
const VULKAN: &str = "1.4.370.0";
/// How often a download that failed is tried in total.
const ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub name: &'static str,
    pub url: String,
    /// Only missing for what has no fixed version.
    pub sha256: Option<&'static str>,
    pub files: Files,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Files {
    /// The download is the program.
    Program,
    /// Programs somewhere in an archive.
    Programs(Vec<&'static str>),
    /// Every file in an archive whose path ends like this; they go to a folder in [`libraries`].
    Libraries(&'static str),
}

/// Where the libraries of one download are.
pub fn libraries(target: Target, name: &str) -> PathBuf {
    binaries().join(format!("lib-{}", target.triple())).join(name)
}

/// Everything there is for a target.
pub fn downloads(target: Target) -> Vec<Download> {
    use {Arch::*, Os::*};
    let github =
        |project: &str, tag: &str, file: &str| format!("https://github.com/{project}/releases/download/{tag}/{file}");
    let mut all = Vec::new();

    let (file, sha256) = match (target.os, target.arch) {
        (Linux, X64) => ("yt-dlp_linux", "518a0e9b76f047eb12c4a08446e56a9c9e8ab8e1d277ec1e0fba635e54eb651f"),
        (Linux, Arm64) => ("yt-dlp_linux_aarch64", "dbdc724775dd24d83f6d762ee1c4e3c1c8d5d9538e1a147b734c50e1740f3589"),
        (MacOs, _) => ("yt-dlp_macos", "a0ef3577f302b383eb9f05843118c04cd62adf8720d671d1b5bb5c7b4f2b4b72"),
        (Windows, X64) => ("yt-dlp.exe", "a43298ed80e0b3217a8a67a8e2d71a9672075d6c23b48435f8a62a14d1253134"),
        (Windows, Arm64) => ("yt-dlp_arm64.exe", "30a50afdf3b24700dac74556b21b3a1b0296ca233673c01ecbdd638170e31451"),
    };
    all.push(Download {
        name: "yt-dlp",
        url: github("yt-dlp/yt-dlp-nightly-builds", YT_DLP, file),
        sha256: Some(sha256),
        files: Files::Program,
    });

    let sha256 = match (target.os, target.arch) {
        (Linux, X64) => "96d071a7efe3104f3aab665ea4cfd7be8268a9b0e1ecdb4648b0108da91dd909",
        (Linux, Arm64) => "038787cef2029b4c8260abfea17bbfd7b7af2d62e023d4d629d0006848c36df1",
        (MacOs, X64) => "a9b39ef1fb1839eb3a5c37573f3967ce43be4ea0cc0592cacec7a924b2f9e6cb",
        (MacOs, Arm64) => "09a92f9c78ae8f6215631156dd5585f038aa81f9e20d185d6f8a7dcfe925e17f",
        (Windows, X64) => "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade",
        (Windows, Arm64) => "ff26a561821d20dde72a982a69d5db2dfc70cec75abdfdf620666f4f076d9d41",
    };
    all.push(Download {
        name: "deno",
        url: github("denoland/deno", &format!("v{DENO}"), &format!("deno-{}.zip", target.triple())),
        sha256: Some(sha256),
        files: Files::Programs(vec!["deno"]),
    });

    let (file, sha256) = match (target.os, target.arch) {
        (Linux, X64) => ("linux-x86_64", "e7c264a574fa2705b6e5dc62283a8a4e80130f27b9d7e9df44e6b09aa6151a87"),
        (Linux, Arm64) => ("linux-aarch64", "4f4a1f681dba45e695e1c14d314517da180a1fd374afd09d634fd80ef6d0284b"),
        (MacOs, X64) => ("macos-x86_64", "0391175fa938c7fabbb8b40a40bd43182ef75af97e1dd3fab56eb23b4ac3e113"),
        (MacOs, Arm64) => ("macos-aarch64", "34b83baf0a557fecaa6d67a8177e53e169c2ccf987182883a4bae289a7176883"),
        // There is none for ARM, which runs this one too.
        (Windows, _) => ("windows-x86_64.exe", "25d6b05c79176aa792454c3d1727922ca47e56cf11cb1e866615d751819b14a0"),
    };
    all.push(Download {
        name: "neodlp-pot",
        url: github("jim60105/bgutil-ytdlp-pot-provider-rs", &format!("v{POT}"), &format!("bgutil-pot-{file}")),
        sha256: Some(sha256),
        files: Files::Program,
    });

    if target == (Target { os: MacOs, arch: Arm64 }) {
        for (name, sha256) in [
            ("ffmpeg", "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1"),
            ("ffprobe", "6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd"),
        ] {
            all.push(Download {
                name,
                url: format!("https://ffmpeg.martin-riedl.de/download/macos/arm64/{FFMPEG_MACOS_ARM}/{name}.zip"),
                sha256: Some(sha256),
                files: Files::Programs(vec![name]),
            });
        }
    } else if target.os == MacOs {
        // Always the newest build. It is only for Intel, whatever its name says.
        for name in ["ffmpeg", "ffprobe"] {
            all.push(Download {
                name,
                url: format!(
                    "https://github.com/neosubhamoy/evermeet-static-ffmpeg/releases/latest/download/{name}-universal-apple-darwin.zip"
                ),
                sha256: None,
                files: Files::Programs(vec![name]),
            });
        }
    } else {
        // Always the newest build.
        let file = match (target.os, target.arch) {
            (Windows, X64) => "win64-gpl.zip",
            (Windows, Arm64) => "winarm64-gpl.zip",
            (_, X64) => "linux64-gpl.tar.xz",
            (_, Arm64) => "linuxarm64-gpl.tar.xz",
        };
        all.push(Download {
            name: "ffmpeg",
            url: format!(
                "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-{file}"
            ),
            sha256: None,
            files: Files::Programs(vec!["ffmpeg", "ffprobe"]),
        });
    }

    let aria2 = match (target.os, target.arch) {
        (Linux, X64) => Some((
            github(
                "asdo92/aria2-static-builds",
                &format!("v{ARIA2}"),
                &format!("aria2-{ARIA2}-linux-gnu-64bit-build1.tar.bz2"),
            ),
            "80c0a04aabaedf1f3cf8ec77861547823b7ecc317fb61220b06c28edf97bb964",
        )),
        (Linux, Arm64) => Some((
            github(
                "aria2/aria2",
                &format!("release-{ARIA2}"),
                &format!("aria2-{ARIA2}-aarch64-linux-android-build1.zip"),
            ),
            "a22d18b621f06025926f581875b094e89899fda123a7d2286fe5841e1b4e13a1",
        )),
        (Windows, X64) => Some((
            github("aria2/aria2", &format!("release-{ARIA2}"), &format!("aria2-{ARIA2}-win-64bit-build1.zip")),
            "67d015301eef0b612191212d564c5bb0a14b5b9c4796b76454276a4d28d9b288",
        )),
        (Windows, Arm64) => Some((
            github("minnyres/aria2-windows-arm64", &format!("v{ARIA2}"), &format!("aria2_{ARIA2}_arm64.zip")),
            "5694080902fff84c8636e561c48f7a65278e8d4f05efefe953637f60a397c81f",
        )),
        // Comes from Homebrew.
        (MacOs, _) => None,
    };
    all.extend(aria2.map(|(url, sha256)| Download {
        name: "aria2c",
        url,
        sha256: Some(sha256),
        files: Files::Programs(vec!["aria2c"]),
    }));

    let mpv = match (target.os, target.arch) {
        // The packages of the distribution are used.
        (Linux, _) => None,
        (MacOs, arch) => {
            let (arch, sha256) = match arch {
                X64 => ("amd64", "0dc5fc4f33eb40ec8f114b47100e0c0ddf690445f47be4afc4b83dbedd3316a9"),
                Arm64 => ("arm64", "9137a736c97dd8429a51b2dbbf061b69e879b0b69dc88b9d3a200d2354166af5"),
            };
            let file = format!("libmpv-libs_{MPV_MACOS}_macos-{arch}-video-default.tar.gz");
            Some((github("media-kit/libmpv-darwin-build", MPV_MACOS, &file), sha256, ".dylib"))
        }
        (Windows, arch) => {
            let (arch, sha256) = match arch {
                X64 => ("x86_64", "f50b754efb9a9dbb86e24c203e4a3bb3aee4fc60968061d75882cf8efdc9db79"),
                Arm64 => ("aarch64", "3a12058644386e2b28db7e594bc73f239f2c5c03da3b027e40006a456c3ea042"),
            };
            let file = format!("mpv-dev-lgpl-{arch}-{MPV_WINDOWS}.7z");
            Some((github("neosubhamoy/zhongfly-static-mpv", "2026-12-25-af4a2cd749", &file), sha256, ".dll"))
        }
    };
    all.extend(mpv.map(|(url, sha256, ending)| Download {
        name: "libmpv",
        url,
        sha256: Some(sha256),
        files: Files::Libraries(ending),
    }));
    if target.os == Windows {
        let (system, arch, ending, sha256) = match target.arch {
            X64 => (
                "windows",
                "X64",
                "/x64/vulkan-1.dll",
                "c6da9e9a9cd77302e93fa4d1c5e1bbe7587abad80108d5dbebebe0d9ee9dd82f",
            ),
            Arm64 => {
                ("warm", "ARM64", "/vulkan-1.dll", "9bac3ce4cee2c0e2b867dcd801601eb33e21e1db1926dd7013fb7ec2d5880d3a")
            }
        };
        all.push(Download {
            name: "vulkan",
            url: format!(
                "https://sdk.lunarg.com/sdk/download/{VULKAN}/{system}/VulkanRT-{arch}-{VULKAN}-Components.zip"
            ),
            sha256: Some(sha256),
            files: Files::Libraries(ending),
        });
    }
    all
}

/// Downloads one program or, without a name, all of them.
pub fn run(target: Target, name: Option<&str>) -> Result<(), String> {
    let all = downloads(target);
    let names: Vec<_> = all.iter().map(|download| download.name).collect();
    let wanted: Vec<_> = all.iter().filter(|download| name.is_none_or(|name| name == download.name)).collect();
    if wanted.is_empty() {
        return Err(format!("There is nothing called {name:?} for {}, only {}", target.name(), names.join(", ")));
    }
    fs::create_dir_all(binaries()).map_err(|e| e.to_string())?;
    std::thread::scope(|scope| {
        let running: Vec<_> = wanted
            .into_iter()
            .map(|download| scope.spawn(move || fetch(download, target).map_err(|e| format!("{}: {e}", download.name))))
            .collect();
        running.into_iter().try_for_each(|thread| thread.join().expect("a download panicked"))
    })
}

fn fetch(download: &Download, target: Target) -> Result<(), String> {
    println!("Downloading {} from {}", download.name, download.url);
    let bytes = (1..=ATTEMPTS)
        .find_map(|attempt| match get(&download.url) {
            Err(e) if attempt < ATTEMPTS => {
                eprintln!("{}: {e}. Trying again", download.name);
                None
            }
            result => Some(result),
        })
        .expect("the last attempt has a result")?;
    if let Some(expected) = download.sha256 {
        let actual: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        if actual != expected {
            return Err(format!("The file has changed: its SHA-256 is {actual}, not {expected}"));
        }
    }
    let program = |name: &str| binaries().join(format!("{name}-{}{}", target.triple(), target.exe()));
    match &download.files {
        Files::Program => {
            check_processor(download.name, &bytes, target)?;
            save(&program(download.name), &bytes)
        }
        Files::Programs(names) => {
            let files: Vec<_> = names.iter().map(|name| format!("{name}{}", target.exe())).collect();
            let found = extract(&download.url, &bytes, |file| files.iter().any(|wanted| wanted == name_of(file)))?;
            for (name, file) in names.iter().zip(&files) {
                let (_, content) = found
                    .iter()
                    .find(|(found, _)| found == file)
                    .ok_or_else(|| format!("{file} is not in the archive"))?;
                check_processor(name, content, target)?;
                save(&program(name), content)?;
            }
            Ok(())
        }
        Files::Libraries(ending) => {
            let found = extract(&download.url, &bytes, |file| file.ends_with(ending))?;
            if found.is_empty() {
                return Err(format!("There is no {ending} in the archive"));
            }
            found.iter().try_for_each(|(name, content)| check_processor(name, content, target))?;
            let dir = libraries(target, download.name);
            // Leaves nothing of another version behind.
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            found.iter().try_for_each(|(name, content)| save(&dir.join(name), content))
        }
    }
}

/// Refuses what a Mac could only run with Rosetta, which many don't have: yt-dlp doesn't merge
/// anything if FFmpeg can't start, and doesn't call that an error.
fn check_processor(name: &str, content: &[u8], target: Target) -> Result<(), String> {
    let wanted: u32 = match target {
        Target { os: Os::MacOs, arch: Arch::X64 } => 0x0100_0007,
        Target { os: Os::MacOs, arch: Arch::Arm64 } => 0x0100_000c,
        _ => return Ok(()),
    };
    let word = |at: usize| content.get(at..at + 4).map(|bytes| <[u8; 4]>::try_from(bytes).unwrap());
    let processors: Vec<_> = match word(0) {
        Some([0xcf, 0xfa, 0xed, 0xfe]) => word(4).map(u32::from_le_bytes).into_iter().collect(),
        // Several programs in one, with a list of 20 bytes for each.
        Some([0xca, 0xfe, 0xba, 0xbe]) => {
            let count = word(4).map_or(0, u32::from_be_bytes).min(16) as usize;
            (0..count).filter_map(|index| word(8 + 20 * index)).map(u32::from_be_bytes).collect()
        }
        _ => return Err(format!("{name} is not a program for macOS")),
    };
    if processors.contains(&wanted) { Ok(()) } else { Err(format!("{name} is not made for {}", target.name())) }
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    let text = |e: ureq::Error| e.to_string();
    let request = ureq::get(url).config().timeout_connect(Some(Duration::from_secs(30)));
    // Connections sometimes go silent; the largest file takes far less than this.
    let request = request.timeout_global(Some(Duration::from_secs(300))).build();
    let mut response = request.call().map_err(text)?;
    response.body_mut().with_config().limit(1 << 30).read_to_vec().map_err(text)
}

fn save(path: &Path, content: &[u8]) -> Result<(), String> {
    let error = |e: std::io::Error| format!("Could not write {}: {e}", path.display());
    // A running copy can't be written to, but it can be replaced.
    let _ = fs::remove_file(path);
    fs::write(path, content).map_err(error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(error)?;
    }
    Ok(())
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Returns the files whose paths are wanted, without their folders. `name` tells the format.
fn extract(name: &str, archive: &[u8], wanted: impl Fn(&str) -> bool) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut found = Vec::new();
    let mut check = |path: &str, content: &mut dyn Read| -> std::io::Result<()> {
        let path = path.replace('\\', "/");
        if wanted(&path) {
            let mut bytes = Vec::new();
            content.read_to_end(&mut bytes)?;
            found.push((name_of(&path).to_owned(), bytes));
        }
        Ok(())
    };
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|e| e.to_string())?;
        for index in 0..zip.len() {
            let mut file = zip.by_index(index).map_err(|e| e.to_string())?;
            if file.is_file() {
                let path = file.name().map_err(|e| e.to_string())?.into_owned();
                check(&path, &mut file).map_err(|e| e.to_string())?;
            }
        }
    } else if name.ends_with(".7z") {
        let mut archive = sevenz_rust2::ArchiveReader::new(Cursor::new(archive), sevenz_rust2::Password::empty())
            .map_err(|e| e.to_string())?;
        archive
            .for_each_entries(|entry, content| {
                if !entry.is_directory() {
                    check(entry.name(), content)?;
                }
                // Files share a stream, so what isn't wanted has to be read as well.
                std::io::copy(content, &mut std::io::sink())?;
                Ok(true)
            })
            .map_err(|e| e.to_string())?;
    } else {
        let content: Box<dyn Read> = if name.ends_with(".tar.xz") {
            Box::new(lzma_rust2::XzReader::new(archive, true))
        } else if name.ends_with(".tar.bz2") {
            Box::new(bzip2::read::BzDecoder::new(archive))
        } else if name.ends_with(".tar.gz") {
            Box::new(flate2::read::GzDecoder::new(archive))
        } else {
            return Err(format!("Unknown kind of archive: {name}"));
        };
        for entry in tar::Archive::new(content).entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            if entry.header().entry_type().is_file() {
                let path = entry.path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
                check(&path, &mut entry).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn everything_with_a_version_has_a_checksum() {
        for target in Target::ALL {
            for download in downloads(target) {
                assert!(download.url.starts_with("https://"));
                let latest = download.url.contains("/latest/");
                assert_eq!(download.sha256.is_none(), latest, "{}", download.url);
                assert!(download.sha256.is_none_or(|sum| sum.len() == 64));
            }
        }
    }

    #[test]
    fn every_target_gets_what_its_packages_need() {
        for target in Target::ALL {
            let all = downloads(target);
            let programs: Vec<_> = all
                .iter()
                .flat_map(|download| match &download.files {
                    Files::Program => vec![download.name],
                    Files::Programs(names) => names.clone(),
                    Files::Libraries(_) => vec![],
                })
                .collect();
            for name in crate::bundle::programs(target.os) {
                assert!(programs.contains(name), "{name} for {}", target.name());
            }
            let library = all.iter().any(|download| matches!(download.files, Files::Libraries(_)));
            assert_eq!(library, target.os != Os::Linux);
        }
    }

    #[test]
    fn mac_programs_have_to_be_made_for_the_processor() {
        const INTEL: [u8; 4] = [7, 0, 0, 1];
        const ARM: [u8; 4] = [12, 0, 0, 1];
        let single = |processor: [u8; 4]| [&[0xcf, 0xfa, 0xed, 0xfe], &processor[..], &[0; 24]].concat();
        let universal = [
            &[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2][..],
            &[&[1, 0, 0, 7][..], &[0; 16]].concat(),
            &[&[1, 0, 0, 12][..], &[0; 16]].concat(),
        ]
        .concat();
        let check = |content: &[u8], name| check_processor("ffmpeg", content, Target::parse(name).unwrap());
        assert_eq!(check(&single(INTEL), "macos-arm64").unwrap_err(), "ffmpeg is not made for macos-arm64");
        assert!(check(&single(ARM), "macos-x64").is_err());
        for name in ["macos-x64", "macos-arm64"] {
            assert_eq!(check(&universal, name), Ok(()));
            assert!(check(b"<html>", name).is_err());
            assert!(check(b"", name).is_err());
        }
        assert_eq!(check(&single(INTEL), "macos-x64"), Ok(()));
        assert_eq!(check(&single(ARM), "macos-arm64"), Ok(()));
        // Windows on ARM runs programs for Intel by itself.
        assert_eq!(check(b"MZ", "windows-arm64"), Ok(()));
    }

    #[test]
    fn files_are_found_in_any_folder_of_an_archive() {
        let mut tar = tar::Builder::new(Vec::new());
        for (path, content) in [("a/bin/tool", "yes"), ("a/tool.txt", "no")] {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            tar.append_data(&mut header, path, content.as_bytes()).unwrap();
        }
        let tar = tar.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        gz.write_all(&tar).unwrap();
        let mut bz2 = bzip2::write::BzEncoder::new(Vec::new(), Default::default());
        bz2.write_all(&tar).unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("a/bin/tool", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"yes").unwrap();
        for (name, archive) in [
            ("x.tar.gz", gz.finish().unwrap()),
            ("x.tar.bz2", bz2.finish().unwrap()),
            ("x.zip", zip.finish().unwrap().into_inner()),
        ] {
            let found = extract(name, &archive, |path| path.ends_with("/tool")).unwrap();
            assert_eq!(found, [("tool".to_owned(), b"yes".to_vec())], "{name}");
        }
        assert!(extract("x.rar", b"", |_| true).is_err());
    }
}
