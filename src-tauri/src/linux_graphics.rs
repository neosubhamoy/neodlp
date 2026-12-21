//! WebKitGTK rendering workarounds for Linux.
//!
//! WebKitGTK crashes or shows a blank window on the proprietary NVIDIA driver
//! (see <https://v2.tauri.app/develop/debug/linux-graphics/>). The workarounds
//! only apply when the NVIDIA driver is actually the one rendering the app, so
//! other GPUs keep the faster DMABUF rendering path.

use std::path::Path;

/// Variables a user can set to choose the workaround themselves.
const OVERRIDES: [&str; 2] = [
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "__NV_DISABLE_EXPLICIT_SYNC",
];

/// Applies the NVIDIA workaround when NVIDIA renders the app, unless the user
/// already set one of the variables themselves. Must run before any other
/// thread is spawned (`set_var` is not thread-safe).
pub fn apply_webkit_workarounds() {
    if OVERRIDES.iter().any(|key| std::env::var_os(key).is_some()) {
        return;
    }
    let env = |key: &str| std::env::var(key).ok();
    let nvidia = nvidia_renders(Path::new("/sys/class/drm"), env);
    if let Some((key, value)) = workaround_for(nvidia, uses_wayland(env)) {
        eprintln!("NVIDIA GPU is rendering: setting {key}={value}");
        std::env::set_var(key, value);
    }
}

/// On Wayland, disabling NVIDIA's explicit sync fixes the `Error 71` crash and
/// keeps the DMABUF renderer. On X11 that variable does nothing, so the DMABUF
/// renderer is disabled instead.
fn workaround_for(nvidia: bool, wayland: bool) -> Option<(&'static str, &'static str)> {
    match (nvidia, wayland) {
        (false, _) => None,
        (true, true) => Some(("__NV_DISABLE_EXPLICIT_SYNC", "1")),
        (true, false) => Some(("WEBKIT_DISABLE_DMABUF_RENDERER", "1")),
    }
}

/// Whether GTK will talk to a Wayland compositor (not XWayland).
fn uses_wayland(env: impl Fn(&str) -> Option<String>) -> bool {
    if env("GDK_BACKEND").is_some_and(|b| b.starts_with("x11")) {
        return false;
    }
    env("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty())
        || env("XDG_SESSION_TYPE").as_deref() == Some("wayland")
}

/// Whether the proprietary NVIDIA driver renders this process.
///
/// - No GPU bound to the `nvidia` driver: no.
/// - Launched with PRIME render offload (`prime-run` and friends): yes.
/// - An NVIDIA card drives a connected display, or NVIDIA is the only GPU: yes.
/// - Hybrid setup where another GPU drives the displays: no, the app renders
///   on that GPU.
/// - Nothing reports a connected display (no KMS): yes, to stay safe.
fn nvidia_renders(drm_root: &Path, env: impl Fn(&str) -> Option<String>) -> bool {
    let cards = drm_cards(drm_root);
    let (nvidia, others): (Vec<_>, Vec<_>) = cards.iter().partition(|c| c.driver == "nvidia");
    if nvidia.is_empty() {
        return false;
    }
    let offloaded = env("__NV_PRIME_RENDER_OFFLOAD").as_deref() == Some("1")
        || env("__GLX_VENDOR_LIBRARY_NAME").as_deref() == Some("nvidia");
    if offloaded || nvidia.iter().any(|c| c.has_display) {
        return true;
    }
    !others.iter().any(|c| c.has_display)
}

struct DrmCard {
    driver: String,
    has_display: bool,
}

/// Reads `cardN` entries (driver from `cardN/device/driver`) and marks the ones
/// with a `cardN-<connector>/status` of `connected`.
fn drm_cards(drm_root: &Path) -> Vec<DrmCard> {
    let Ok(entries) = std::fs::read_dir(drm_root) else {
        return Vec::new();
    };
    let names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

    names
        .iter()
        .filter(|n| {
            n.strip_prefix("card")
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|card| {
            let driver = std::fs::read_link(drm_root.join(card).join("device/driver")).ok()?;
            let driver = driver.file_name()?.to_string_lossy().into_owned();
            let prefix = format!("{card}-");
            let has_display = names
                .iter()
                .filter(|n| n.starts_with(&prefix))
                .any(|connector| {
                    std::fs::read_to_string(drm_root.join(connector).join("status"))
                        .is_ok_and(|s| s.trim() == "connected")
                });
            Some(DrmCard {
                driver,
                has_display,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    /// Fake `/sys/class/drm`: each card is (driver, [connector statuses]).
    fn drm(cards: &[(&str, &[&str])]) -> TempDir {
        let dir = TempDir::new().unwrap();
        let drivers = dir.path().join("drivers");
        for (i, (driver, connectors)) in cards.iter().enumerate() {
            std::fs::create_dir_all(drivers.join(driver)).unwrap();
            let device = dir.path().join(format!("card{i}/device"));
            std::fs::create_dir_all(&device).unwrap();
            symlink(drivers.join(driver), device.join("driver")).unwrap();
            for (j, status) in connectors.iter().enumerate() {
                let connector = dir.path().join(format!("card{i}-DP-{j}"));
                std::fs::create_dir_all(&connector).unwrap();
                std::fs::write(connector.join("status"), format!("{status}\n")).unwrap();
            }
        }
        // Render nodes sit next to the cards and must be ignored.
        std::fs::create_dir_all(dir.path().join("renderD128")).unwrap();
        dir
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn no_nvidia_gpu() {
        let d = drm(&[("i915", &["connected"]), ("amdgpu", &["disconnected"])]);
        assert!(!nvidia_renders(d.path(), no_env));
    }

    #[test]
    fn missing_drm_dir() {
        assert!(!nvidia_renders(Path::new("/nonexistent/drm"), no_env));
    }

    #[test]
    fn nvidia_only_gpu() {
        let d = drm(&[("nvidia", &[])]);
        assert!(nvidia_renders(d.path(), no_env));
    }

    #[test]
    fn nvidia_drives_a_display() {
        let d = drm(&[
            ("i915", &["connected"]),
            ("nvidia", &["disconnected", "connected"]),
        ]);
        assert!(nvidia_renders(d.path(), no_env));
    }

    #[test]
    fn hybrid_with_display_on_integrated_gpu() {
        let d = drm(&[
            ("i915", &["connected", "disconnected"]),
            ("nvidia", &["disconnected"]),
        ]);
        assert!(!nvidia_renders(d.path(), no_env));
    }

    #[test]
    fn hybrid_with_prime_offload() {
        let d = drm(&[("i915", &["connected"]), ("nvidia", &[])]);
        let offload = |k: &str| (k == "__NV_PRIME_RENDER_OFFLOAD").then(|| "1".to_string());
        assert!(nvidia_renders(d.path(), offload));
        let glx = |k: &str| (k == "__GLX_VENDOR_LIBRARY_NAME").then(|| "nvidia".to_string());
        assert!(nvidia_renders(d.path(), glx));
    }

    #[test]
    fn hybrid_without_any_connected_display_stays_safe() {
        let d = drm(&[("i915", &["disconnected"]), ("nvidia", &[])]);
        assert!(nvidia_renders(d.path(), no_env));
    }

    #[test]
    fn nouveau_is_not_the_proprietary_driver() {
        let d = drm(&[("nouveau", &["connected"])]);
        assert!(!nvidia_renders(d.path(), no_env));
    }

    fn env_of(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            vars.iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn wayland_session_detection() {
        assert!(uses_wayland(env_of(&[("WAYLAND_DISPLAY", "wayland-0")])));
        assert!(uses_wayland(env_of(&[("XDG_SESSION_TYPE", "wayland")])));
        assert!(!uses_wayland(env_of(&[
            ("XDG_SESSION_TYPE", "x11"),
            ("DISPLAY", ":0")
        ])));
        assert!(!uses_wayland(env_of(&[("WAYLAND_DISPLAY", "")])));
        // GDK_BACKEND=x11 runs the app through XWayland.
        assert!(!uses_wayland(env_of(&[
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("GDK_BACKEND", "x11")
        ])));
    }

    #[test]
    fn workaround_choice() {
        assert_eq!(workaround_for(false, true), None);
        assert_eq!(workaround_for(false, false), None);
        assert_eq!(
            workaround_for(true, true),
            Some(("__NV_DISABLE_EXPLICIT_SYNC", "1"))
        );
        assert_eq!(
            workaround_for(true, false),
            Some(("WEBKIT_DISABLE_DMABUF_RENDERER", "1"))
        );
    }
}
