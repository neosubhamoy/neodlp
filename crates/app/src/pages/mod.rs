//! The pages shown next to the sidebar.

pub mod downloader;

use gpui_kit::{Pixels, Window, px};

/// Like Tailwind's `container`: no wider than the last breakpoint that the window reaches.
pub fn container_width(window: &Window) -> Pixels {
    let window = window.viewport_size().width;
    let breakpoints = [640., 768., 1024., 1280., 1536.].map(px);
    let reached = breakpoints.into_iter().rev().find(|width| *width <= window);
    reached.unwrap_or(window)
}
