//! What a release offers, and whether this computer can use it. No IO.

use semver::Version;
use serde::Deserialize;
use std::collections::HashMap;
use url::Url;

/// How the app was installed, which decides how it is updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    Nsis,
    Msi,
    /// macOS.
    App,
    Deb,
    Rpm,
}

impl Package {
    /// `tauri-bundler` overwrites the end of a text in the program: `…_VAR_UNK` becomes `…_VAR_MSI`.
    pub fn from_marker(marker: &[u8]) -> Option<Self> {
        match marker.strip_prefix(b"__TAURI_BUNDLE_TYPE_VAR_")? {
            b"NSS" => Some(Self::Nsis),
            b"MSI" => Some(Self::Msi),
            b"DEB" => Some(Self::Deb),
            b"RPM" => Some(Self::Rpm),
            _ => None,
        }
    }

    /// The name in the manifest.
    fn name(self) -> &'static str {
        match self {
            Self::Nsis => "nsis",
            Self::Msi => "msi",
            Self::App => "app",
            Self::Deb => "deb",
            Self::Rpm => "rpm",
        }
    }

    /// Installing an `.exe` over an `.msi` would leave two apps.
    fn is_file(self, url: &Url) -> bool {
        let ending = match self {
            Self::Nsis => ".exe",
            Self::Msi => ".msi",
            Self::App => ".app.tar.gz",
            Self::Deb => ".deb",
            Self::Rpm => ".rpm",
        };
        url.path().ends_with(ending)
    }
}

/// What the app runs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// As in the manifest: `windows`, `darwin` or `linux`.
    pub os: &'static str,
    pub arch: &'static str,
    pub package: Option<Package>,
    /// Such as `10.0.19045`. Unknown on Linux.
    pub os_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct File {
    pub url: Url,
    pub signature: String,
}

/// The format of Tauri's updater, with `requirements` added: the lowest version of each system,
/// such as `{"darwin": "11.0", "darwin-aarch64": "12.0"}`. The one for a processor counts first.
#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    #[serde(deserialize_with = "version")]
    pub version: Version,
    /// The changelog, in Markdown.
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, File>,
    #[serde(default)]
    requirements: HashMap<String, String>,
}

fn version<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Version, D::Error> {
    let text = String::deserialize(deserializer)?;
    Version::parse(text.trim_start_matches('v')).map_err(serde::de::Error::custom)
}

impl Manifest {
    pub fn is_newer_than(&self, current: &Version) -> bool {
        self.version > *current
    }

    /// Whether the system is new enough. If in doubt it isn't: an app that no longer starts can't
    /// update itself out of it.
    pub fn suits(&self, target: &Target) -> bool {
        let specific = self.requirements.get(&format!("{}-{}", target.os, target.arch));
        let Some(lowest) = specific.or_else(|| self.requirements.get(target.os)) else {
            return true;
        };
        let actual = target.os_version.as_deref().and_then(numbers);
        numbers(lowest).zip(actual).is_some_and(|(lowest, actual)| actual >= lowest)
    }

    pub fn file(&self, target: &Target) -> Option<&File> {
        let package = target.package?;
        let general = format!("{}-{}", target.os, target.arch);
        let file = self.platforms.get(&format!("{general}-{}", package.name())).or_else(|| self.platforms.get(&general))?;
        package.is_file(&file.url).then_some(file)
    }
}

/// `12.0.1` as numbers that can be compared. Zeros at the end mean nothing.
fn numbers(version: &str) -> Option<Vec<u32>> {
    let mut numbers = version.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u32>>>()?;
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    Some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn target(os: &'static str, package: Option<Package>) -> Target {
        Target { os, arch: "x86_64", package, os_version: Some("10.0.19045".into()) }
    }

    fn manifest(more: Value) -> Manifest {
        let file = |name: &str| json!({"url": format!("https://x.example/{name}"), "signature": name});
        let mut manifest = json!({
            "version": "1.0.0", "notes": "New", "pub_date": "2026-05-27T05:51:49.292Z",
            "platforms": {
                "windows-x86_64": file("a.exe"), "windows-x86_64-nsis": file("b.exe"),
                "windows-x86_64-msi": file("a.msi"), "darwin-x86_64": file("a.app.tar.gz"),
                "linux-x86_64-deb": file("a.deb"),
            },
        });
        for (key, value) in more.as_object().unwrap() {
            manifest[key] = value.clone();
        }
        serde_json::from_value(manifest).unwrap()
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        let newer = |offered: &str, current: &str| {
            manifest(json!({"version": offered})).is_newer_than(&Version::parse(current).unwrap())
        };
        assert!(newer("1.0.0", "0.4.5"));
        assert!(newer("v0.10.0", "0.9.9"), "numbers, not text");
        assert!(newer("1.0.0", "1.0.0-beta.2"));
        assert!(!newer("1.0.0-beta.2", "1.0.0"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("0.4.5", "1.0.0"));
    }

    #[test]
    fn the_package_decides_the_file() {
        let manifest = manifest(json!({}));
        let file = |target: Target| manifest.file(&target).map(|file| file.signature.clone());
        assert_eq!(file(target("windows", Some(Package::Nsis))).as_deref(), Some("b.exe"));
        assert_eq!(file(target("windows", Some(Package::Msi))).as_deref(), Some("a.msi"));
        assert_eq!(file(target("darwin", Some(Package::App))).as_deref(), Some("a.app.tar.gz"), "the general one");
        assert_eq!(file(target("linux", Some(Package::Rpm))), None);
        assert_eq!(file(Target { arch: "aarch64", ..target("windows", Some(Package::Nsis)) }), None);
        assert_eq!(file(target("windows", None)), None, "a development build");
    }

    #[test]
    fn a_file_of_another_kind_is_not_used() {
        let general = json!({"platforms": {"windows-x86_64": {"url": "https://x.example/a.exe", "signature": ""}}});
        let manifest = manifest(general);
        assert!(manifest.file(&target("windows", Some(Package::Nsis))).is_some());
        assert_eq!(manifest.file(&target("windows", Some(Package::Msi))), None);
    }

    #[test]
    fn older_systems_are_left_alone() {
        let manifest = manifest(json!({"requirements": {"windows": "10.0.17763", "darwin": "12.0"}}));
        let suits = |os, version: &str| {
            let os_version = Some(version.to_owned());
            manifest.suits(&Target { os_version, ..target(os, None) })
        };
        assert!(suits("windows", "10.0.17763") && suits("windows", "10.0.26100"));
        assert!(!suits("windows", "10.0.9200") && !suits("windows", "6.3.9600"));
        assert!(suits("darwin", "12") && suits("darwin", "15.1.2"));
        assert!(!suits("darwin", "11.7.10"));
        assert!(suits("linux", "1"), "nothing is said about it");
        assert!(manifest.suits(&Target { os_version: None, ..target("linux", None) }));
    }

    #[test]
    fn a_processor_can_need_a_newer_system() {
        let manifest = manifest(json!({"requirements": {"darwin": "11.0", "darwin-aarch64": "12.0"}}));
        let suits = |arch, version: &str| {
            manifest.suits(&Target { arch, os_version: Some(version.into()), ..target("darwin", None) })
        };
        assert!(suits("x86_64", "11.7.10") && !suits("x86_64", "10.15.7"));
        assert!(suits("aarch64", "12.0") && !suits("aarch64", "11.7.10"));
    }

    /// A typo must not offer an update to computers that can't run it.
    #[test]
    fn a_requirement_that_makes_no_sense_is_not_met() {
        let manifest = manifest(json!({"requirements": {"windows": "Windows 10"}}));
        assert!(!manifest.suits(&target("windows", None)));
    }

    #[test]
    fn the_marker_tells_the_package() {
        let package = |end: &str| Package::from_marker(format!("__TAURI_BUNDLE_TYPE_VAR_{end}").as_bytes());
        assert_eq!(package("NSS"), Some(Package::Nsis));
        assert_eq!(package("MSI"), Some(Package::Msi));
        assert_eq!(package("DEB"), Some(Package::Deb));
        assert_eq!(package("RPM"), Some(Package::Rpm));
        assert_eq!(package("UNK"), None);
        assert_eq!(Package::from_marker(b"MSI"), None);
    }
}
