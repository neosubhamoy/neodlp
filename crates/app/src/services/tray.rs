//! The icon in the system tray, which keeps the app reachable while its window is closed.

use crate::lifecycle::DesktopRequest;
use futures::channel::mpsc::UnboundedSender;

#[cfg(target_os = "linux")]
pub use linux::Tray;
#[cfg(not(target_os = "linux"))]
pub use other::Tray;

const SHOW: &str = "Show NeoDLP";
const QUIT: &str = "Quit";

/// The icon as RGBA and its side length.
pub fn icon() -> (Vec<u8>, u32) {
    let file = std::io::Cursor::new(include_bytes!("../../assets/icon.png"));
    let mut reader = png::Decoder::new(file)
        .read_info()
        .expect("the icon is a valid PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("the icon is small")];
    let info = reader
        .next_frame(&mut pixels)
        .expect("the icon is a valid PNG");
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight)
    );
    (pixels, info.width)
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::StandardItem;
    use ksni::{MenuItem, ToolTip};
    use neodlp_core::paths::{APP_ID, APP_NAME};

    /// Removes the icon when dropped.
    pub struct Tray(Handle<Icon>);

    impl Tray {
        pub fn new(
            requests: UnboundedSender<DesktopRequest>,
            flatpak: bool,
        ) -> Result<Self, String> {
            Icon::new(requests)
                // The sandbox doesn't allow the usual name, and trays don't need it.
                .disable_dbus_name(flatpak)
                // At login the app may be up before the panel; the icon then appears later.
                .assume_sni_available(true)
                .spawn()
                .map(Self)
                .map_err(|e| e.to_string())
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            self.0.shutdown().wait();
        }
    }

    pub(super) struct Icon {
        requests: UnboundedSender<DesktopRequest>,
        image: ksni::Icon,
    }

    impl Icon {
        pub(super) fn new(requests: UnboundedSender<DesktopRequest>) -> Self {
            let (pixels, side) = icon();
            let image = ksni::Icon {
                width: side as i32,
                height: side as i32,
                data: argb(pixels),
            };
            Self { requests, image }
        }

        fn send(&self, request: DesktopRequest) {
            // Fails only while quitting.
            let _ = self.requests.unbounded_send(request);
        }
    }

    pub(super) fn argb(mut rgba: Vec<u8>) -> Vec<u8> {
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.rotate_right(1);
        }
        rgba
    }

    impl ksni::Tray for Icon {
        fn id(&self) -> String {
            APP_ID.into()
        }

        fn title(&self) -> String {
            APP_NAME.into()
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip {
                title: APP_NAME.into(),
                ..Default::default()
            }
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            vec![self.image.clone()]
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            self.send(DesktopRequest::Show);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let item = |label: &str, request| {
                let activate = Box::new(move |icon: &mut Self| icon.send(request));
                StandardItem {
                    label: label.into(),
                    activate,
                    ..Default::default()
                }
                .into()
            };
            vec![
                item(SHOW, DesktopRequest::Show),
                item(QUIT, DesktopRequest::Quit),
            ]
        }
    }
}

/// Windows and macOS.
#[cfg(not(target_os = "linux"))]
mod other {
    use super::*;
    use neodlp_core::paths::APP_NAME;
    use std::sync::Arc;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    /// Removes the icon when dropped.
    pub struct Tray(#[allow(dead_code)] TrayIcon);

    impl Tray {
        /// Must run on the main thread, after the app's event loop has started.
        pub fn new(
            requests: UnboundedSender<DesktopRequest>,
            _flatpak: bool,
        ) -> Result<Self, String> {
            Self::build(requests).map_err(|e| e.to_string())
        }

        fn build(
            requests: UnboundedSender<DesktopRequest>,
        ) -> Result<Self, Box<dyn std::error::Error>> {
            let show = MenuItem::new(SHOW, true, None);
            let quit = MenuItem::new(QUIT, true, None);
            let menu = Menu::with_items(&[&show, &quit])?;
            let (show, quit) = (show.id().clone(), quit.id().clone());
            let sender = requests.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                if event.id == show {
                    let _ = sender.unbounded_send(DesktopRequest::Show);
                } else if event.id == quit {
                    let _ = sender.unbounded_send(DesktopRequest::Quit);
                }
            })));
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    let _ = requests.unbounded_send(DesktopRequest::Show);
                }
            }));
            let (pixels, side) = icon();
            let tray = TrayIconBuilder::new()
                .with_icon(Icon::from_rgba(pixels, side, side)?)
                .with_tooltip(APP_NAME)
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()?;
            Ok(Self(tray))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_square_picture() {
        let (pixels, side) = icon();
        assert_eq!(pixels.len() as u32, side * side * 4);
        assert!(pixels.chunks(4).any(|pixel| pixel[3] == 255), "not empty");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_gets_the_bytes_in_its_own_order() {
        assert_eq!(
            linux::argb(vec![1, 2, 3, 4, 5, 6, 7, 8]),
            [4, 1, 2, 3, 8, 5, 6, 7]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn clicks_and_menu_items_become_requests() {
        use ksni::{MenuItem, Tray as _};
        let (sender, mut requests) = futures::channel::mpsc::unbounded();
        let mut tray = linux::Icon::new(sender);
        tray.activate(0, 0);
        let mut labels = Vec::new();
        for item in tray.menu() {
            if let MenuItem::Standard(item) = item {
                labels.push(item.label.clone());
                (item.activate)(&mut tray);
            }
        }
        assert_eq!(labels, ["Show NeoDLP", "Quit"]);
        let received = std::iter::from_fn(|| requests.try_recv().ok()).collect::<Vec<_>>();
        assert_eq!(
            received,
            [
                DesktopRequest::Show,
                DesktopRequest::Show,
                DesktopRequest::Quit
            ]
        );
    }
}
