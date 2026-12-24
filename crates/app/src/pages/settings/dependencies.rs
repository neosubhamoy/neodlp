//! What NeoDLP is made of, with the licenses.

pub struct Dependency {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub url: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
}

const fn dependency(
    key: &'static str,
    name: &'static str,
    description: &'static str,
    url: &'static str,
    license: &'static str,
    license_url: &'static str,
) -> Dependency {
    Dependency {
        key,
        name,
        description,
        url,
        license,
        license_url,
    }
}

pub const GROUPS: [(&str, &[Dependency]); 3] = [
    ("External Binaries", &BINARIES),
    ("Languages, Frameworks & Tooling", &FRAMEWORKS),
    ("Notable Libraries", &LIBRARIES),
];

const BINARIES: [Dependency; 6] = [
    dependency(
        "yt-dlp",
        "YT-DLP",
        "The core video/audio downloading engine",
        "https://github.com/yt-dlp/yt-dlp",
        "Unlicense",
        "https://github.com/yt-dlp/yt-dlp/blob/master/LICENSE",
    ),
    dependency(
        "ffmpeg",
        "FFmpeg",
        "Multimedia framework for handling video/audio processing",
        "https://ffmpeg.org/",
        "LGPLv2.1+",
        "https://ffmpeg.org/legal.html",
    ),
    dependency(
        "ffprobe",
        "FFprobe",
        "Multimedia stream analyzer for retrieving media information",
        "https://ffmpeg.org/ffprobe.html",
        "LGPLv2.1+",
        "https://ffmpeg.org/legal.html",
    ),
    dependency(
        "deno",
        "Deno",
        "The modern JavaScript/TypeScript runtime",
        "https://deno.land/",
        "MIT",
        "https://github.com/denoland/deno/blob/main/LICENSE.md",
    ),
    dependency(
        "aria2",
        "Aria2",
        "Lightweight multi-protocol & multi-source download utility",
        "https://aria2.github.io/",
        "GPLv2+",
        "https://github.com/aria2/aria2/blob/master/COPYING",
    ),
    dependency(
        "bgutil-pot-rs",
        "BgUtils POT Provider (Rust)",
        "A high-performance YouTube POT (Proof-of-Origin Token) provider implemented in Rust",
        "https://github.com/jim60105/bgutil-ytdlp-pot-provider-rs",
        "GPLv3+",
        "https://github.com/jim60105/bgutil-ytdlp-pot-provider-rs/blob/master/LICENSE",
    ),
];

const FRAMEWORKS: [Dependency; 5] = [
    dependency(
        "rust",
        "Rust",
        "A language empowering everyone to build reliable and efficient software",
        "https://www.rust-lang.org/",
        "MIT, Apache-2.0",
        "https://github.com/rust-lang/rust/blob/main/LICENSE-APACHE",
    ),
    dependency(
        "gpui",
        "GPUI",
        "A fast, GPU-accelerated UI framework for Rust",
        "https://www.gpui.rs/",
        "Apache-2.0",
        "https://github.com/zed-industries/zed/blob/main/LICENSE-APACHE",
    ),
    dependency(
        "gpui-kit",
        "GPUI Kit",
        "UI components for building desktop applications with GPUI",
        "https://github.com/longbridge/gpui-kit",
        "Apache-2.0",
        "https://github.com/longbridge/gpui-kit/blob/main/LICENSE-APACHE",
    ),
    dependency(
        "shadcn-ui",
        "shadcn/ui",
        "The Foundation for your Design System",
        "https://ui.shadcn.com/",
        "MIT",
        "https://github.com/shadcn-ui/ui/blob/main/LICENSE.md",
    ),
    dependency(
        "sqlite3",
        "SQLite3",
        "A C library that implements a small, fast, self-contained SQL database engine",
        "https://www.sqlite.org/",
        "Public",
        "https://www.sqlite.org/copyright.html",
    ),
];

const LIBRARIES: [Dependency; 12] = [
    dependency(
        "gpuicn",
        "gpuicn",
        "shadcn/ui components for GPUI",
        "https://github.com/karyalabs/gpuicn",
        "MIT",
        "https://github.com/karyalabs/gpuicn/blob/main/LICENSE",
    ),
    dependency(
        "lucide",
        "Lucide Icons",
        "A simple and consistent icon system",
        "https://lucide.dev/",
        "ISC",
        "https://github.com/lucide-icons/lucide/blob/main/LICENSE",
    ),
    dependency(
        "hugeicons",
        "Huge Icons",
        "Beautiful, consistent, pixel-perfect icons for every framework",
        "https://hugeicons.com/",
        "MIT",
        "https://github.com/hugeicons/hugeicons/blob/main/LICENSE.md",
    ),
    dependency(
        "inter",
        "Inter",
        "A typeface carefully crafted for computer screens",
        "https://rsms.me/inter/",
        "OFL-1.1",
        "https://github.com/rsms/inter/blob/master/LICENSE.txt",
    ),
    dependency(
        "tokio",
        "Tokio",
        "An asynchronous runtime for the Rust programming language",
        "https://tokio.rs/",
        "MIT",
        "https://github.com/tokio-rs/tokio/blob/master/LICENSE",
    ),
    dependency(
        "reqwest",
        "Reqwest",
        "An easy and powerful HTTP Client for Rust",
        "https://crates.io/crates/reqwest",
        "MIT, Apache-2.0",
        "https://github.com/seanmonstar/reqwest/blob/master/LICENSE-MIT",
    ),
    dependency(
        "tungstenite",
        "Tokio Tungstenite",
        "Asynchronous WebSockets for Tokio",
        "https://github.com/snapview/tokio-tungstenite",
        "MIT",
        "https://github.com/snapview/tokio-tungstenite/blob/master/LICENSE",
    ),
    dependency(
        "serde",
        "Serde",
        "A framework for serializing and deserializing Rust data structures",
        "https://serde.rs/",
        "MIT, Apache-2.0",
        "https://github.com/serde-rs/serde/blob/master/LICENSE-MIT",
    ),
    dependency(
        "sqlx",
        "SQLx",
        "An async, pure Rust SQL crate",
        "https://crates.io/crates/sqlx",
        "MIT, Apache-2.0",
        "https://github.com/launchbadge/sqlx/blob/main/LICENSE-MIT",
    ),
    dependency(
        "image",
        "Image",
        "Encoding and decoding images in Rust",
        "https://crates.io/crates/image",
        "MIT, Apache-2.0",
        "https://github.com/image-rs/image/blob/main/LICENSE-MIT",
    ),
    dependency(
        "jiff",
        "Jiff",
        "A date-time library for Rust that encourages you to jump into the pit of success",
        "https://crates.io/crates/jiff",
        "Unlicense, MIT",
        "https://github.com/BurntSushi/jiff/blob/master/LICENSE-MIT",
    ),
    dependency(
        "directories",
        "Directories",
        "A Rust library for platform-specific standard locations",
        "https://crates.io/crates/directories",
        "MIT, Apache-2.0",
        "https://github.com/dirs-dev/directories-rs/blob/main/LICENSE-MIT",
    ),
];
