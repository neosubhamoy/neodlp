//! Packages the platform check like NeoDLP itself: same product name, identifier and installer
//! customisations. Usage: `bundle-spike <dir with the neodlp binary> <repo root> <target triple>`
use std::{collections::HashMap, path::PathBuf};
use tauri_bundler::{
    BundleBinary, BundleSettings, MacOsSettings, NsisSettings, PackageSettings, PackageType,
    SettingsBuilder, WindowsSettings, WixSettings, bundle_project,
};
use tauri_utils::config::WebviewInstallMode;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let mut args = std::env::args().skip(1);
    let mut next = |what: &str| args.next().unwrap_or_else(|| panic!("missing argument: {what}"));
    let out = PathBuf::from(next("binary dir"));
    let tauri = PathBuf::from(next("repo root")).join("src-tauri");
    let target = next("target triple");

    let (types, manifests): (_, &[(&str, &str)]) = if target.contains("windows") {
        (
            vec![PackageType::Nsis, PackageType::WindowsMsi],
            &[("windows/chrome.json", "chrome.json"), ("windows/firefox.json", "firefox.json")],
        )
    } else if target.contains("apple") {
        (
            vec![PackageType::MacOsBundle, PackageType::Dmg],
            &[("macos/chrome.json", "neodlp-msghost.json"), ("macos/firefox.json", "neodlp-msghost-moz.json")],
        )
    } else {
        (vec![PackageType::Deb, PackageType::Rpm], &[])
    };
    let mut resources = HashMap::from([(
        tauri.join("resources/plugins/yt-dlp-plugins/").display().to_string(),
        "yt-dlp-plugins/".to_string(),
    )]);
    for (source, name) in manifests {
        let source = tauri.join("resources/msghost-manifest").join(source);
        resources.insert(source.display().to_string(), name.to_string());
    }
    let icons = ["32x32.png", "128x128.png", "128x128@2x.png", "icon.icns", "icon.ico"];

    let settings = SettingsBuilder::new()
        .project_out_directory(&out)
        .package_types(types)
        .package_settings(PackageSettings {
            product_name: "NeoDLP".into(),
            version: "1.0.0".into(),
            description: "Modern Video/Audio Downloader".into(),
            homepage: None,
            authors: None,
            default_run: None,
        })
        .bundle_settings(BundleSettings {
            identifier: Some("com.neosubhamoy.neodlp".into()),
            icon: Some(icons.iter().map(|i| tauri.join("icons").join(i).display().to_string()).collect()),
            resources_map: Some(resources),
            macos: MacOsSettings {
                provider_short_name: Some("neosubhamoy".into()),
                ..Default::default()
            },
            #[allow(deprecated)] // the default is relative to the current directory
            windows: WindowsSettings {
                icon_path: tauri.join("icons/icon.ico"),
                webview_install_mode: WebviewInstallMode::Skip,
                wix: Some(WixSettings {
                    fragment_paths: vec![tauri.join("installer/windows/wix/reg-fragment.wxs")],
                    component_refs: vec!["NeoDlpRegEntriesFragment".into()],
                    ..Default::default()
                }),
                nsis: Some(NsisSettings {
                    installer_hooks: Some(tauri.join("installer/windows/nsis/hooks.nsi")),
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .binaries(vec![BundleBinary::new("neodlp".into(), true)])
        .target(target)
        .build()
        .expect("invalid bundle settings");
    for bundle in bundle_project(&settings).expect("bundling failed") {
        println!("{:?} {:?}", bundle.package_type, bundle.bundle_paths);
    }
}
