//! Playing a video before it is downloaded.

mod mpv;
pub mod player;
pub mod source;

pub use mpv::{open, stop_all};
