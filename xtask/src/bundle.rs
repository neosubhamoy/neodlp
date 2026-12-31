//! Builds the app and makes its packages. Names, contents and identifiers match those of the Tauri
//! app, so that installing one of them upgrades it.

use crate::download::libraries;
use crate::target::{Arch, Os, Target, assets, binaries, build_output, root};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri_bundler::{
    AppCategory, BundleBinary, BundleSettings, DebianSettings, MacOsSettings, NsisSettings, PackageSettings,
    PackageType, RpmSettings, SettingsBuilder, WindowsSettings, WixSettings,
};
use tauri_utils::config::WebviewInstallMode;

pub const APP_ID: &str = "com.neosubhamoy.neodlp";
const DESCRIPTION: &str =
    "Cross-platform Video/Audio Downloader Desktop App based on YT-DLP with Modern UI and Browser Integration";
/// The lowest version of macOS that the app, its libraries and FFmpeg are built for.
pub const MACOS: &str = "12.0";

/// The programs shipped with the app. On Linux, packages of the distribution provide the others.
pub fn programs(os: Os) -> &'static [&'static str] {
    match os {
        Os::Linux => &["yt-dlp", "deno"],
        Os::MacOs => &["yt-dlp", "ffmpeg", "ffprobe", "deno"],
        Os::Windows => &["yt-dlp", "ffmpeg", "ffprobe", "aria2c", "deno"],
    }
}

/// The version in the app's `Cargo.toml`.
pub fn app_version() -> Result<String, String> {
    let path = root().join("crates/app/Cargo.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.lines()
        .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
        .map(Into::into)
        .ok_or_else(|| "The app has no version".into())
}

/// Files that go with the app, by their place in the resource folder. A folder ends with a slash.
fn resources(target: Target, staged: &Path) -> Vec<(PathBuf, &'static str)> {
    let files = assets().join("resources");
    let manifests = files.join("msghost-manifest");
    let mut all = vec![
        (files.join("plugins/yt-dlp-plugins/"), "yt-dlp-plugins/"),
        (files.join("pot/neodlp-pot.js"), "neodlp-pot.js"),
        (files.join("pot/licenses.txt"), "neodlp-pot.licenses.txt"),
    ];
    match target.os {
        Os::Linux => {}
        Os::MacOs => all.extend([
            (staged.join("neodlp-msghost"), "neodlp-msghost"),
            (manifests.join("macos/chrome.json"), "neodlp-msghost.json"),
            (manifests.join("macos/firefox.json"), "neodlp-msghost-moz.json"),
            (files.join("autostart/macos/autostart.plist"), "neodlp-autostart.plist"),
        ]),
        Os::Windows => all.extend([
            (staged.join("neodlp-msghost.exe"), "neodlp-msghost.exe"),
            (manifests.join("windows/chrome.json"), "chrome.json"),
            (manifests.join("windows/firefox.json"), "firefox.json"),
            (libraries(target, "libmpv").join("libmpv-2.dll"), "libmpv-2.dll"),
            (libraries(target, "vulkan").join("vulkan-1.dll"), "vulkan-1.dll"),
        ]),
    }
    if target.os != Os::Linux {
        // They come with mpv's library.
        all.push((root().join("packaging/licenses/"), "licenses/"));
    }
    all
}

/// Files of the Linux packages outside of the app's own folder.
fn linux_files(staged: &Path) -> HashMap<PathBuf, PathBuf> {
    let files = assets().join("resources");
    let chrome = files.join("msghost-manifest/linux/chrome.json");
    let manifest = |dir: &str| PathBuf::from(format!("{dir}/native-messaging-hosts/{APP_ID}.json"));
    HashMap::from([
        (manifest("/etc/opt/chrome"), chrome.clone()),
        (manifest("/etc/chromium"), chrome),
        (manifest("/usr/lib/mozilla"), files.join("msghost-manifest/linux/firefox.json")),
        ("/usr/bin/neodlp-msghost".into(), staged.join("neodlp-msghost")),
        ("/etc/xdg/autostart/neodlp-autostart.desktop".into(), files.join("autostart/linux/autostart.desktop")),
    ])
}

fn package_types(os: Os) -> Vec<PackageType> {
    match os {
        Os::Linux => vec![PackageType::Deb, PackageType::Rpm],
        Os::MacOs => vec![PackageType::MacOsBundle, PackageType::Dmg],
        Os::Windows => vec![PackageType::Nsis, PackageType::WindowsMsi],
    }
}

/// `staged` has the built programs under their final names.
fn settings(target: Target, staged: &Path) -> Result<BundleSettings, String> {
    let text = |path: &Path| path.display().to_string();
    let list = |names: &[&str]| Some(names.iter().map(|name| name.to_string()).collect::<Vec<_>>());
    let icons = ["32x32.png", "128x128.png", "128x128@2x.png", "icon.icns", "icon.ico"];
    let files = resources(target, staged);
    let frameworks = if target.os == Os::MacOs { frameworks(&libraries(target, "libmpv"))? } else { Vec::new() };
    // They have files that the user may have from elsewhere already.
    let replaced = list(&["yt-dlp", "deno"]);
    Ok(BundleSettings {
        identifier: Some(APP_ID.into()),
        icon: Some(icons.iter().map(|icon| text(&assets().join("icons").join(icon))).collect()),
        // The bundler tells folders by the slash at the end.
        resources_map: Some(files.iter().map(|(source, name)| (text(source), name.to_string())).collect()),
        external_bin: Some(programs(target.os).iter().map(|name| text(&binaries().join(name))).collect()),
        license: Some("MIT".into()),
        license_file: Some(root().join("LICENSE")),
        category: Some(AppCategory::Utility),
        deb: DebianSettings {
            depends: list(&["ffmpeg", "aria2", "libxcb1", "libxkbcommon0", "libxkbcommon-x11-0", "libegl1"]),
            // The video preview, and drawing with the graphics card.
            recommends: list(&["libmpv2 | libmpv1", "libvulkan1"]),
            provides: replaced.clone(),
            conflicts: replaced.clone(),
            files: linux_files(staged),
            ..Default::default()
        },
        rpm: RpmSettings {
            // Distributions name their packages differently, but not the libraries in them.
            depends: list(&[
                "ffmpeg",
                "aria2",
                "libxcb.so.1()(64bit)",
                "libxkbcommon.so.0()(64bit)",
                "libxkbcommon-x11.so.0()(64bit)",
                "libEGL.so.1()(64bit)",
            ]),
            recommends: list(&["libmpv.so.2()(64bit)", "libvulkan.so.1()(64bit)"]),
            provides: replaced.clone(),
            conflicts: replaced,
            release: "1".into(),
            files: linux_files(staged),
            ..Default::default()
        },
        macos: MacOsSettings {
            frameworks: Some(frameworks.iter().map(|path| text(path)).collect()),
            minimum_system_version: Some(MACOS.into()),
            provider_short_name: Some("neosubhamoy".into()),
            ..Default::default()
        },
        #[allow(deprecated)] // the default is relative to the current folder
        windows: WindowsSettings {
            icon_path: assets().join("icons/icon.ico"),
            webview_install_mode: WebviewInstallMode::Skip,
            wix: Some(WixSettings {
                fragment_paths: vec![assets().join("installer/windows/wix/reg-fragment.wxs")],
                component_refs: vec!["NeoDlpRegEntriesFragment".into()],
                ..Default::default()
            }),
            nsis: Some(NsisSettings {
                installer_hooks: Some(assets().join("installer/windows/nsis/hooks.nsi")),
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    })
}

/// mpv's library and those it needs.
fn frameworks(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let error = |e| format!("{}: {e}. Run `cargo xtask download` first", dir.display());
    let mut all: Vec<_> = fs::read_dir(dir).map_err(error)?.flatten().map(|entry| entry.path()).collect();
    all.sort();
    Ok(all)
}

/// Runs a program and fails if it does.
pub fn call(command: &mut Command) -> Result<(), String> {
    let status = command.status().map_err(|e| format!("{:?}: {e}", command.get_program()))?;
    if status.success() { Ok(()) } else { Err(format!("{:?} failed: {status}", command.get_program())) }
}

/// Makes the app report another version than its own, see `app_version` in `neodlp-core`.
const TEST_VERSION: &str = "NEODLP_TEST_VERSION";

/// Builds the programs for the packages. They have to agree with their package about the version, or
/// the app takes itself for the one that it has replaced.
fn build_programs(target: Target, version: Option<&str>) -> Command {
    let mut cargo = release_build(target, "build");
    cargo.args(["-p", "neodlp-app", "-p", "neodlp-msghost"]);
    if let Some(version) = version {
        cargo.env(TEST_VERSION, version);
    }
    cargo
}

/// `cargo` for building what users get.
pub fn release_build(target: Target, action: &str) -> Command {
    let mut cargo = Command::new("cargo");
    // Another key and other servers, see `updater/mod.rs` and `website.rs`.
    for name in ["NEODLP_TEST_MANIFEST", "NEODLP_TEST_KEY", "NEODLP_TEST_WEBSITE", TEST_VERSION] {
        cargo.env_remove(name);
    }
    cargo.current_dir(root()).args([action, "--release", "--locked", "--target", &target.triple()]);
    match target.os {
        Os::MacOs => {
            cargo.env("MACOSX_DEPLOYMENT_TARGET", MACOS);
        }
        // Not every Windows has the C runtime.
        Os::Windows => {
            cargo.env("RUSTFLAGS", "-C target-feature=+crt-static");
        }
        Os::Linux => {}
    }
    cargo
}

/// Makes all packages for a target and returns them. `version` replaces the app's own one in them.
pub fn run(target: Target, version: Option<&str>) -> Result<Vec<PathBuf>, String> {
    call(&mut build_programs(target, version))?;
    let version = version.map_or_else(app_version, |version| Ok(version.into()))?;

    let built = build_output().join(target.triple()).join("release");
    let staged = build_output().join("package").join(target.name());
    let _ = fs::remove_dir_all(&staged);
    fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
    for (from, to) in [("neodlp-app", "neodlp"), ("neodlp-msghost", "neodlp-msghost")] {
        let from = built.join(format!("{from}{}", target.exe()));
        fs::copy(&from, staged.join(format!("{to}{}", target.exe())))
            .map_err(|e| format!("{}: {e}", from.display()))?;
    }

    let settings = settings(target, &staged)?;
    let missing: Vec<_> = programs(target.os)
        .iter()
        .map(|name| binaries().join(format!("{name}-{}{}", target.triple(), target.exe())))
        .chain(resources(target, &staged).into_iter().map(|(source, _)| source))
        .filter(|path| !path.exists())
        .map(|path| path.display().to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!("Missing: {}. Run `cargo xtask download {}` first", missing.join(", "), target.name()));
    }
    let bundles = |types| {
        let settings = SettingsBuilder::new()
            .project_out_directory(&staged)
            .package_types(types)
            .package_settings(PackageSettings {
                product_name: "NeoDLP".into(),
                version: version.clone(),
                description: DESCRIPTION.into(),
                homepage: Some("https://neodlp.neosubhamoy.com".into()),
                authors: Some(vec!["neosubhamoy <hey@neosubhamoy.com>".into()]),
                default_run: None,
            })
            .bundle_settings(settings.clone())
            // It adds the ending for Windows.
            .binaries(vec![BundleBinary::new("neodlp".into(), true)])
            .target(target.triple())
            .build()
            .map_err(|e| e.to_string())?;
        tauri_bundler::bundle_project(&settings).map_err(|e| format!("Packaging failed: {e:?}"))
    };
    // `hdiutil` sometimes finds the disk image busy.
    let made = bundles(package_types(target.os)).or_else(|e| {
        if target.os != Os::MacOs {
            return Err(e);
        }
        eprintln!("{e}\nTrying once more");
        bundles(package_types(target.os))
    })?;
    let mut packages: Vec<_> =
        made.into_iter().flat_map(|bundle| bundle.bundle_paths).filter(|path| path.is_file()).collect();
    if target.os == Os::MacOs {
        packages.push(pack_app(target, &staged.join("bundle/macos"))?);
    }
    Ok(packages)
}

/// What the updater downloads on macOS.
fn pack_app(target: Target, dir: &Path) -> Result<PathBuf, String> {
    let arch = if target.arch == Arch::X64 { "x64" } else { "aarch64" };
    let path = dir.join(format!("NeoDLP_{arch}.app.tar.gz"));
    let pack = || -> std::io::Result<()> {
        let file = fs::File::create(&path)?;
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(file, Default::default()));
        tar.follow_symlinks(false);
        tar.append_dir_all("NeoDLP.app", dir.join("NeoDLP.app"))?;
        tar.into_inner()?.finish()?;
        Ok(())
    };
    pack().map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(name: &str) -> Target {
        Target::parse(name).unwrap()
    }

    #[test]
    fn only_test_builds_report_another_version() {
        for version in [None, Some("1.0.0")] {
            let cargo = build_programs(Target::host(), version);
            let set = cargo.get_envs().find(|(name, _)| *name == TEST_VERSION).map(|(_, value)| value);
            // Without one, it is also taken out of what this program was started with.
            assert_eq!(set, Some(version.map(std::ffi::OsStr::new)));
        }
    }

    #[test]
    fn the_version_is_the_apps() {
        let version = app_version().unwrap();
        assert_eq!(version.split('.').count(), 3, "{version}");
    }

    /// Compared with the 0.4.5 packages. The file names in them come from the bundler.
    #[test]
    fn linux_packages_have_the_files_they_always_had() {
        let settings = settings(target("linux-x64"), Path::new("/staged")).unwrap();
        let mut files: Vec<_> = settings.deb.files.keys().map(|path| path.display().to_string()).collect();
        files.sort();
        assert_eq!(
            files,
            [
                "/etc/chromium/native-messaging-hosts/com.neosubhamoy.neodlp.json",
                "/etc/opt/chrome/native-messaging-hosts/com.neosubhamoy.neodlp.json",
                "/etc/xdg/autostart/neodlp-autostart.desktop",
                "/usr/bin/neodlp-msghost",
                "/usr/lib/mozilla/native-messaging-hosts/com.neosubhamoy.neodlp.json",
            ]
        );
        assert_eq!(settings.deb.files, settings.rpm.files);
        assert_eq!(settings.deb.conflicts.unwrap(), ["yt-dlp", "deno"]);
        let mut resources: Vec<_> = settings.resources_map.unwrap().into_values().collect();
        resources.sort();
        assert_eq!(resources, ["neodlp-pot.js", "neodlp-pot.licenses.txt", "yt-dlp-plugins/"]);
    }

    #[test]
    fn linux_packages_need_no_web_view() {
        let settings = settings(target("linux-arm64"), Path::new("/staged")).unwrap();
        let all = [settings.deb.depends, settings.deb.recommends, settings.rpm.depends, settings.rpm.recommends];
        for name in all.into_iter().flatten().flatten() {
            let name = name.to_lowercase();
            assert!(!["webkit", "gtk", "appindicator", "gstreamer"].iter().any(|old| name.contains(old)), "{name}");
        }
    }

    /// The app, the browser extension and the installer look for them by these names.
    #[test]
    fn the_app_finds_its_files() {
        let names = |name| {
            let files = resources(target(name), Path::new("/staged"));
            files.into_iter().map(|(_, name)| name).collect::<Vec<_>>()
        };
        for file in
            ["neodlp-msghost.exe", "chrome.json", "firefox.json", "libmpv-2.dll", "yt-dlp-plugins/", "neodlp-pot.js"]
        {
            assert!(names("windows-x64").contains(&file), "{file}");
        }
        for file in [
            "neodlp-msghost",
            "neodlp-msghost.json",
            "neodlp-msghost-moz.json",
            "neodlp-autostart.plist",
            "neodlp-pot.js",
        ] {
            assert!(names("macos-arm64").contains(&file), "{file}");
        }
    }

    #[test]
    fn everything_from_the_repository_exists() {
        for target in Target::ALL {
            let files = resources(target, Path::new("/staged")).into_iter().map(|(source, _)| source);
            let files = files.chain(linux_files(Path::new("/staged")).into_values());
            for file in files.filter(|file| !file.starts_with("/staged") && !file.starts_with(binaries())) {
                assert!(file.exists(), "{}", file.display());
            }
        }
    }
}
