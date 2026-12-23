//! Checks the GPUI features NeoDLP depends on, on the machine it runs on, and exits non-zero if
//! one fails. `--interactive` keeps the window open instead, to try it by hand.

#[cfg(target_os = "linux")]
#[path = "tray_linux.rs"]
mod tray;
#[cfg(not(target_os = "linux"))]
#[path = "tray_native.rs"]
mod tray;

use futures::{StreamExt, channel::mpsc};
use gpui_kit::*;
use gpuicn::{
    app::AppConfig,
    button::Button,
    input::{Input, InputState},
    theme::UiTheme,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

/// `tauri-bundler` replaces the end of this with the package type.
#[used]
static BUNDLE: [u8; 27] = *b"__TAURI_BUNDLE_TYPE_VAR_UNK";

static RENDERS: AtomicUsize = AtomicUsize::new(0);
static FAILED: AtomicBool = AtomicBool::new(false);

/// What a simulated tray click could show on this machine.
#[allow(dead_code)] // no platform uses every variant
pub enum Click {
    Sent,
    Impossible(&'static str),
}

fn check(name: &str, ok: bool) {
    println!("{} {name}", if ok { "PASS" } else { "FAIL" });
    if !ok {
        FAILED.store(true, SeqCst);
    }
}

struct Page {
    input: Entity<InputState>,
}

impl Page {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Repaint regularly so the check can tell that frames keep coming.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self { input: cx.new(|cx| InputState::new(window, cx).placeholder("Type here")) }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        RENDERS.fetch_add(1, SeqCst);
        let theme = UiTheme::read(cx).clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .items_center()
            .justify_center()
            .bg(theme.colors.background)
            .text_color(theme.colors.foreground)
            .font_family(theme.fonts.body.clone())
            .child("NeoDLP platform check: 日本語 テスト")
            .child(div().w(px(240.)).child(Input::new(&self.input).aria_label("Text")))
            .child(Button::new("button").label("gpuicn button"))
    }
}

async fn open(cx: &mut AsyncApp) -> bool {
    let opening = cx.update(|cx| {
        cx.open_window(WindowOptions::default(), |window, cx| cx.new(|cx| Page::new(window, cx)))
    });
    match opening.await {
        Ok(_) => true,
        Err(e) => {
            println!("window error: {e:#}");
            false
        }
    }
}

async fn wait(cx: &AsyncApp, ms: u64) {
    cx.background_executor().timer(Duration::from_millis(ms)).await;
}

async fn frames_keep_coming(cx: &AsyncApp) -> bool {
    let before = RENDERS.load(SeqCst);
    wait(cx, 2000).await;
    RENDERS.load(SeqCst) >= before + 5
}

fn close_all(cx: &mut AsyncApp) {
    cx.update(|cx| {
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });
}

async fn self_test(cx: &mut AsyncApp, tray: Option<tray::Tray>, mut clicks: mpsc::UnboundedReceiver<()>) {
    check("a window with gpuicn components opens", open(cx).await);
    check("frames are drawn", frames_keep_coming(cx).await);
    check("the tray icon is created", tray.is_some());

    // Leaves time for the workflow to take a screenshot.
    let hold = std::env::var("SPIKE_HOLD_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    wait(cx, hold).await;

    close_all(cx);
    wait(cx, 2000).await;
    check("the app survives closing its last window", cx.update(|cx| cx.windows().is_empty()));

    if let Some(tray) = &tray {
        match tray.click() {
            Click::Sent => {
                let timeout = cx.background_executor().timer(Duration::from_secs(5));
                let clicked = futures::future::select(clicks.next(), Box::pin(timeout)).await;
                check(
                    "a tray click arrives with no window open",
                    matches!(clicked, futures::future::Either::Left((Some(()), _))),
                );
            }
            Click::Impossible(why) => println!("SKIP a tray click arrives with no window open: {why}"),
        }
    }

    check("a window reopens", open(cx).await);
    check("the reopened window draws frames", frames_keep_coming(cx).await);
    cx.update(|cx| cx.quit());
}

fn main() {
    let bundle = unsafe { std::ptr::read_volatile(&BUNDLE) };
    println!("bundle marker: {}", String::from_utf8_lossy(&bundle));
    let interactive = std::env::args().any(|arg| arg == "--interactive");
    if !interactive {
        // The check itself runs on the event loop, so a stuck loop needs an outside observer.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(90));
            println!("FAIL the checks finish within 90 seconds");
            std::process::exit(2);
        });
    }

    gpui_kit::platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .with_assets(gpui_icons::LucideAssetSource)
        .run(move |cx| {
            AppConfig::new("NeoDLP platform check").install(cx);
            let (sender, mut clicks) = mpsc::unbounded();
            // On macOS and Windows this has to happen here, on the main thread.
            let tray = match tray::Tray::new(sender) {
                Ok(tray) => Some(tray),
                Err(e) => {
                    println!("tray error: {e}");
                    None
                }
            };
            cx.spawn(async move |cx| {
                if interactive {
                    let _tray = tray;
                    open(cx).await;
                    println!("Close the window, then click the tray icon to reopen it. Ctrl+C quits.");
                    while clicks.next().await.is_some() {
                        println!("tray click");
                        open(cx).await;
                    }
                } else {
                    self_test(cx, tray, clicks).await;
                }
            })
            .detach();
        });

    check("the app quits normally", true);
    std::process::exit(FAILED.load(SeqCst) as i32);
}
