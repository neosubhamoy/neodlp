//! How this copy of the app was packaged, which decides how it is updated.

use neodlp_core::updater::manifest::Package;

/// `tauri-bundler` looks for this text in the program and writes the package type over its end.
/// It replaces only the first one it finds, so the whole text must not appear anywhere else.
#[used]
static MARKER: [u8; 27] = *b"__TAURI_BUNDLE_TYPE_VAR_UNK";

/// Unknown for a program that wasn't packaged.
pub fn current() -> Option<Package> {
    if cfg!(target_os = "macos") {
        // It leaves these alone.
        return Some(Package::App);
    }
    // SAFETY: it is a valid array. Read this way, as the compiler would otherwise use the value
    // from before packaging.
    Package::from_marker(&unsafe { std::ptr::read_volatile(&raw const MARKER) })
}
