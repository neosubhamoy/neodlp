use crate::Click;
use futures::channel::mpsc::UnboundedSender;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub struct Tray(TrayIcon);

impl Tray {
    pub fn new(clicks: UnboundedSender<()>) -> Result<Self, String> {
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = clicks.unbounded_send(());
            }
        }));
        let pixels = [230, 60, 60, 255].repeat(32 * 32);
        let icon = Icon::from_rgba(pixels, 32, 32).map_err(|e| e.to_string())?;
        TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("NeoDLP platform check")
            .build()
            .map(Self)
            .map_err(|e| e.to_string())
    }

    /// Posts the message Windows sends for a click, so it takes the real path through GPUI's
    /// message loop.
    #[cfg(windows)]
    pub fn click(&self) -> Click {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_LBUTTONUP};
        /// `WM_USER_TRAYICON` in tray-icon 0.29.
        const TRAY_MESSAGE: u32 = 6002;
        // tray-icon drops clicks while Windows can't say where the icon is.
        if self.0.rect().is_none() {
            return Click::Impossible("this session has no taskbar");
        }
        let window = self.0.window_handle();
        if unsafe { PostMessageW(window as _, TRAY_MESSAGE, 0, WM_LBUTTONUP as isize) } == 0 {
            return Click::Impossible("the click could not be posted");
        }
        Click::Sent
    }

    #[cfg(target_os = "macos")]
    pub fn click(&self) -> Click {
        let _ = &self.0;
        Click::Impossible("macOS needs a real click; use --interactive")
    }
}
