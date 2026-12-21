// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Environment changes must happen before the Tokio runtime spawns its threads.
    #[cfg(target_os = "linux")]
    neodlp_lib::linux_graphics::apply_webkit_workarounds();

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build the Tokio runtime")
        .block_on(neodlp_lib::run())
}
