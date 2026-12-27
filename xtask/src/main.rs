//! Builds, packages and publishes the app. `cargo xtask` lists what it can do.

mod bundle;
mod download;
mod manifest;
mod sign;
mod target;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use target::{Os, Target};

const HELP: &str = "\
cargo xtask download [target] [name]   Fetch the programs shipped with the app
cargo xtask dev [arguments]            Run the app with everything it needs beside it
cargo xtask bundle [target] [version]  Build the app and make its packages
cargo xtask release <dir> <tag> [url]  Sign the packages in a folder and write latest-v2.json
cargo xtask package-check [key] [url]  Build the program that tries a package's updater and player
cargo xtask test-key                   Make a key for trying updates (first the secret one)

Targets: host (default), linux-x64, linux-arm64, macos-x64, macos-arm64, windows-x64, windows-arm64";

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[&str]) -> Result<(), String> {
    let target = |name: Option<&&str>| name.map_or(Ok(Target::host()), |name| Target::parse(name));
    match arguments {
        ["download", rest @ ..] if rest.len() < 3 => download::run(target(rest.first())?, rest.get(1).copied()),
        ["dev", rest @ ..] => dev(rest),
        ["bundle", rest @ ..] if rest.len() < 3 => {
            for package in bundle::run(target(rest.first())?, rest.get(1).copied())? {
                println!("{}", package.display());
            }
            Ok(())
        }
        ["release", dir, tag, url @ ..] if url.len() < 2 => release(Path::new(dir), tag, url.first().copied()),
        ["package-check", rest @ ..] if rest.len() < 3 => package_check(rest),
        ["test-key"] => {
            let (secret, public) = sign::test_key()?;
            println!("{secret}\n{public}");
            Ok(())
        }
        [] | ["help" | "--help" | "-h"] => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(format!("That is not how it works:\n\n{HELP}")),
    }
}

/// `url` is where the packages will be, by default in the release on GitHub.
fn release(dir: &Path, tag: &str, url: Option<&str>) -> Result<(), String> {
    let signer = sign::Signer::from_env()?;
    if url.is_none() && !signer.is_the_apps()? {
        return Err("This is not the key that the app expects; it would refuse the update".into());
    }
    let version = manifest::version_of(tag);
    let mut packages: Vec<PathBuf> =
        std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().map(|entry| entry.path()).collect();
    packages.retain(|path| {
        let name = path.to_string_lossy();
        [".exe", ".msi", ".deb", ".rpm", ".app.tar.gz"].iter().any(|ending| name.ends_with(ending))
    });
    for package in &packages {
        signer.sign(package, version)?;
    }
    let changelog = std::fs::read_to_string(target::root().join("CHANGELOG.md")).map_err(|e| e.to_string())?;
    let notes = manifest::notes_for_the_app(&manifest::notes(&changelog, tag));
    let github = format!("https://github.com/neosubhamoy/neodlp/releases/download/{tag}");
    let manifest = manifest::manifest(dir, version, &notes, url.unwrap_or(&github))?;
    let write = |name: &str, content: &str| std::fs::write(dir.join(name), content).map_err(|e| e.to_string());
    write("latest-v2.json", &serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?)?;
    println!("Signed {} packages for version {version}", packages.len());
    Ok(())
}

/// Used by `packaging/tests/upgrade.py`. The key and the address of the updates replace the real ones.
fn package_check(update: &[&str]) -> Result<(), String> {
    let target = Target::host();
    let mut cargo = bundle::release_build(target, "rustc");
    cargo.args(["-p", "neodlp-core", "--example", "package_check"]);
    for (name, value) in ["NEODLP_TEST_KEY", "NEODLP_TEST_MANIFEST"].into_iter().zip(update) {
        cargo.env(name, value);
    }
    if target.os == Os::MacOs {
        // Like the app's own, see `crates/app/build.rs`.
        cargo.args(["--", "-C", "link-arg=-Wl,-rpath,@executable_path/../Frameworks"]);
    }
    bundle::call(&mut cargo)?;
    let examples = target::build_output().join(target.triple()).join("release/examples");
    println!("{}", examples.join(format!("package_check{}", target.exe())).display());
    Ok(())
}

/// Puts the downloaded programs and the plugins where the app looks for them, then runs it.
fn dev(arguments: &[&str]) -> Result<(), String> {
    let target = Target::host();
    let output = target::build_output().join("debug");
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let copy = |from: &Path, to: &Path| {
        let newer = |path: &Path| path.metadata().and_then(|file| file.modified()).ok();
        if newer(to) >= newer(from) && to.exists() {
            return Ok(());
        }
        let _ = std::fs::remove_file(to);
        std::fs::copy(from, to).map(drop).map_err(|e| format!("{}: {e}", from.display()))
    };
    let ending = format!("-{}{}", target.triple(), target.exe());
    let programs = std::fs::read_dir(target::binaries()).map_err(|e| e.to_string())?.flatten();
    for program in programs.map(|entry| entry.path()).filter(|path| path.is_file()) {
        let name = program.file_name().unwrap_or_default().to_string_lossy();
        if let Some(name) = name.strip_suffix(&ending) {
            copy(&program, &output.join(format!("{name}{}", target.exe())))?;
        }
    }
    copy(&target::assets().join("resources/pot/neodlp-pot.js"), &output.join("neodlp-pot.js"))?;
    // On macOS the app also looks for a library from Homebrew.
    if target.os == Os::Windows {
        for (download, library) in [("libmpv", "libmpv-2.dll"), ("vulkan", "vulkan-1.dll")] {
            let from = download::libraries(target, download).join(library);
            if from.exists() {
                copy(&from, &output.join(library))?;
            }
        }
    }
    let mut cargo = Command::new("cargo");
    cargo.current_dir(target::root());
    bundle::call(cargo.args(["build", "-p", "neodlp-msghost"]))?;
    let mut cargo = Command::new("cargo");
    cargo.current_dir(target::root());
    bundle::call(cargo.args(["run", "-p", "neodlp-app", "--"]).args(arguments))
}
