//! NeoDLP's backend. It knows nothing about the UI: callers use its types directly and it reports
//! back through the event traits, so any front end can drive it.

pub mod activity;
pub mod announcements;
pub mod app;
pub mod config;
pub mod detect;
pub mod downloader;
pub mod events;
pub mod extension;
pub mod images;
pub mod integrations;
pub mod kv;
pub mod lifetime;
pub mod links;
pub mod logic;
pub mod logs;
pub mod migrations;
pub mod network;
pub mod paths;
pub mod preview;
pub mod settings;
pub mod sidecar;
pub mod sponsored;
mod website;
pub mod stored;
pub mod tools;
pub mod updater;
pub mod websocket;

/// All parts of the app are released together with the same version.
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
