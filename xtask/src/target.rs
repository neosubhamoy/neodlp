//! The systems a release is made for.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    MacOs,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub os: Os,
    pub arch: Arch,
}

impl Target {
    pub const ALL: [Self; 6] = [
        Self { os: Os::Linux, arch: Arch::X64 },
        Self { os: Os::Linux, arch: Arch::Arm64 },
        Self { os: Os::MacOs, arch: Arch::X64 },
        Self { os: Os::MacOs, arch: Arch::Arm64 },
        Self { os: Os::Windows, arch: Arch::X64 },
        Self { os: Os::Windows, arch: Arch::Arm64 },
    ];

    /// `linux-x64`, `macos-arm64` and so on, or `host`.
    pub fn parse(name: &str) -> Result<Self, String> {
        if name == "host" {
            return Ok(Self::host());
        }
        let known = || Self::ALL.map(|target| target.name()).join(", ");
        Self::ALL
            .into_iter()
            .find(|target| target.name() == name)
            .ok_or_else(|| format!("Unknown target {name:?}. There are: host, {}", known()))
    }

    pub fn host() -> Self {
        let os = match std::env::consts::OS {
            "windows" => Os::Windows,
            "macos" => Os::MacOs,
            _ => Os::Linux,
        };
        let arch = if std::env::consts::ARCH == "aarch64" { Arch::Arm64 } else { Arch::X64 };
        Self { os, arch }
    }

    pub fn name(self) -> String {
        let os = match self.os {
            Os::Linux => "linux",
            Os::MacOs => "macos",
            Os::Windows => "windows",
        };
        let arch = match self.arch {
            Arch::X64 => "x64",
            Arch::Arm64 => "arm64",
        };
        format!("{os}-{arch}")
    }

    pub fn triple(self) -> String {
        let system = match self.os {
            Os::Linux => "unknown-linux-gnu",
            Os::MacOs => "apple-darwin",
            Os::Windows => "pc-windows-msvc",
        };
        let arch = match self.arch {
            Arch::X64 => "x86_64",
            Arch::Arm64 => "aarch64",
        };
        format!("{arch}-{system}")
    }

    /// The ending of programs.
    pub fn exe(self) -> &'static str {
        if self.os == Os::Windows { ".exe" } else { "" }
    }
}

/// The folder of the repository.
pub fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask is in the repository")
}

/// Icons, installer parts and the files next to the app. They move with the end of the Tauri app.
pub fn assets() -> PathBuf {
    root().join("src-tauri")
}

/// Downloaded programs, named `<program>-<triple>`.
pub fn binaries() -> PathBuf {
    assets().join("binaries")
}

pub fn build_output() -> PathBuf {
    root().join("src-tauri/target")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_have_names() {
        for target in Target::ALL {
            assert_eq!(Target::parse(&target.name()), Ok(target));
        }
        assert_eq!(Target::parse("host"), Ok(Target::host()));
        assert_eq!(Target::parse("windows-arm64").unwrap().triple(), "aarch64-pc-windows-msvc");
        assert!(Target::parse("bsd-x64").unwrap_err().contains("macos-arm64"));
    }
}
