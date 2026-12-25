//! Playing a video before it is downloaded.

#[cfg(target_os = "linux")]
mod gpu;
mod mpv;
pub mod player;
pub mod source;

pub use mpv::Previews;
