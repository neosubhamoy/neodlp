//! The list of a release's packages that the updater reads.

use crate::bundle::MACOS;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// The lowest version of each system that can run the app. Computers below stay on what they have.
const REQUIREMENTS: [(&str, &str); 2] = [("windows", "10.0.17763"), ("darwin", MACOS)];

/// The names a package has in the manifest. The general one is for versions of the app that ask
/// without the kind of their package.
fn platforms(package: &str) -> Vec<String> {
    let kinds = [
        ("-setup.exe", "windows", "nsis"),
        (".msi", "windows", "msi"),
        (".app.tar.gz", "darwin", "app"),
        (".deb", "linux", "deb"),
        (".rpm", "linux", "rpm"),
    ];
    let Some((_, os, kind)) = kinds.into_iter().find(|(ending, ..)| package.ends_with(ending)) else {
        return Vec::new();
    };
    let arm = ["arm64", "aarch64"].iter().any(|arch| package.contains(arch));
    let general = format!("{os}-{}", if arm { "aarch64" } else { "x86_64" });
    let specific = format!("{general}-{kind}");
    if ["nsis", "app", "deb"].contains(&kind) { vec![general, specific] } else { vec![specific] }
}

/// Lists the signed packages in `dir`, which will be at `url`.
pub fn manifest(dir: &Path, version: &str, notes: &str, url: &str) -> Result<Value, String> {
    let mut packages: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !platforms(name).is_empty())
        .collect();
    packages.sort();
    let mut all = Map::new();
    for package in packages {
        let signature = fs::read_to_string(dir.join(format!("{package}.sig")))
            .map_err(|e| format!("The signature of {package} is missing: {e}"))?;
        for platform in platforms(&package) {
            let file = json!({ "signature": signature.trim(), "url": format!("{url}/{package}") });
            if all.insert(platform.clone(), file).is_some() {
                return Err(format!("There are two packages for {platform}"));
            }
        }
    }
    let now = OffsetDateTime::now_utc().format(&Rfc3339).map_err(|e| e.to_string())?;
    Ok(json!({
        "version": version,
        "notes": notes,
        "pub_date": now,
        "requirements": Map::from_iter(REQUIREMENTS.map(|(os, version)| (os.to_owned(), version.into()))),
        "platforms": all,
    }))
}

/// Fills in the placeholders of `CHANGELOG.md`.
pub fn notes(changelog: &str, tag: &str) -> String {
    changelog.replace("<release_tag>", tag).replace("<version>", version_of(tag))
}

/// What the app shows of the changelog before updating: without the lists of programs and downloads,
/// which are for the release's page, and without GitHub's own syntax for warnings.
pub fn notes_for_the_app(notes: &str) -> String {
    let mut shown = true;
    let mut text = Vec::new();
    for line in notes.lines() {
        if let Some(title) = line.strip_prefix("### ") {
            shown = !["Shipped Binaries", "Download Section"].contains(&title.trim());
        }
        let warning = line.strip_prefix("> [!").and_then(|rest| rest.trim_end().strip_suffix(']'));
        match warning {
            _ if !shown => {}
            Some(kind) if !kind.is_empty() => {
                let (first, rest) = kind.split_at(1);
                text.push(format!("> **{first}{}**", rest.to_lowercase()));
                text.push(">".into());
            }
            _ => text.push(line.to_owned()),
        }
    }
    text.join("\n").trim().to_owned()
}

/// `1.0.0` of `v1.0.0` and `v1.0.0-test`.
pub fn version_of(tag: &str) -> &str {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    version.split('-').next().unwrap_or(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the 0.4.5 release has them.
    const PACKAGES: [&str; 10] = [
        "NeoDLP-1.0.0-1.aarch64.rpm",
        "NeoDLP-1.0.0-1.x86_64.rpm",
        "NeoDLP_1.0.0_amd64.deb",
        "NeoDLP_1.0.0_arm64-setup.exe",
        "NeoDLP_1.0.0_arm64.deb",
        "NeoDLP_1.0.0_arm64_en-US.msi",
        "NeoDLP_1.0.0_x64-setup.exe",
        "NeoDLP_1.0.0_x64_en-US.msi",
        "NeoDLP_aarch64.app.tar.gz",
        "NeoDLP_x64.app.tar.gz",
    ];

    #[test]
    fn a_release_is_listed_for_every_platform() {
        let dir = tempfile::tempdir().unwrap();
        for package in PACKAGES {
            fs::write(dir.path().join(package), "").unwrap();
            fs::write(dir.path().join(format!("{package}.sig")), format!("signature of {package}\n")).unwrap();
        }
        fs::write(dir.path().join("NeoDLP_1.0.0_x64.dmg"), "").unwrap();
        let manifest = manifest(dir.path(), "1.0.0", "New", "https://x.example/v1.0.0").unwrap();
        let platforms = manifest["platforms"].as_object().unwrap();
        let mut names: Vec<_> = platforms.keys().map(String::as_str).collect();
        names.sort();
        assert_eq!(
            names,
            [
                "darwin-aarch64",
                "darwin-aarch64-app",
                "darwin-x86_64",
                "darwin-x86_64-app",
                "linux-aarch64",
                "linux-aarch64-deb",
                "linux-aarch64-rpm",
                "linux-x86_64",
                "linux-x86_64-deb",
                "linux-x86_64-rpm",
                "windows-aarch64",
                "windows-aarch64-msi",
                "windows-aarch64-nsis",
                "windows-x86_64",
                "windows-x86_64-msi",
                "windows-x86_64-nsis",
            ]
        );
        let file = &platforms["windows-aarch64-msi"];
        assert_eq!(file["url"], "https://x.example/v1.0.0/NeoDLP_1.0.0_arm64_en-US.msi");
        assert_eq!(file["signature"], "signature of NeoDLP_1.0.0_arm64_en-US.msi");
        assert_eq!(platforms["windows-x86_64"], platforms["windows-x86_64-nsis"]);
        assert_eq!(manifest["requirements"], json!({"windows": "10.0.17763", "darwin": "12.0"}));
    }

    #[test]
    fn a_package_without_a_signature_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(PACKAGES[2]), "").unwrap();
        assert!(manifest(dir.path(), "1.0.0", "", "").unwrap_err().contains("amd64.deb"));
    }

    #[test]
    fn the_app_gets_only_what_changed() {
        let changelog = "### Changelog\n\n- New\n\n### Notes\n\n> [!CAUTION]\n> Wait\n\n### Shipped Binaries\n\n| a |\n\n\
            ### Download Section\n\n> ⬆️ icon\n";
        assert_eq!(notes_for_the_app(changelog), "### Changelog\n\n- New\n\n### Notes\n\n> **Caution**\n>\n> Wait");
        let real = fs::read_to_string(crate::target::root().join("CHANGELOG.md")).unwrap();
        let shown = notes_for_the_app(&real);
        assert!(shown.contains("### Changelog") && !shown.contains("releases/download") && !shown.contains("[!"));
    }

    #[test]
    fn the_changelog_is_filled_in() {
        let notes = notes("<release_tag>/NeoDLP_<version>.deb", "v1.0.0-test");
        assert_eq!(notes, "v1.0.0-test/NeoDLP_1.0.0.deb");
    }
}
