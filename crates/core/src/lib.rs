//! NeoDLP's backend. It knows nothing about the UI: callers use its types directly and it reports
//! back through the event traits, so any front end can drive it.

pub mod app;
pub mod config;
pub mod downloader;
pub mod events;
pub mod extension;
pub mod lifetime;
pub mod logic;
pub mod migrations;
pub mod sidecar;
pub mod tools;
pub mod websocket;
