//! The pictures on screen, ready to draw. The files are cached by the backend.

use crate::state::AppState;
use gpui_kit::{App, AppContext as _, Context, RenderImage};
use image::{Frame, RgbaImage, imageops};
use neodlp_core::images::{StackLayer, stacked};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Decoded pictures are large: one of full size takes 3.5 MB.
const MAX_BYTES: usize = 64 * 1024 * 1024;
/// How long a picture has to be off screen before it may be forgotten or tried again.
const UNUSED: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageSize {
    /// For lists, up to 160 px wide.
    Small,
    /// For cards, up to 320 px wide.
    Medium,
    Full,
    /// Behind the picture of a playlist in the library.
    Stacked(StackLayer),
}

#[derive(Debug, Clone)]
pub enum Picture {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

struct Entry {
    picture: Picture,
    bytes: usize,
    used: Instant,
}

#[derive(Default)]
pub struct Images(HashMap<(String, ImageSize), Entry>);

impl Images {
    /// Starts loading the picture unless that happened already. Notifies when it is there.
    pub fn get(&mut self, url: &str, size: ImageSize, cx: &mut Context<Self>) -> Picture {
        let now = cx.background_executor().now();
        let key = (url.to_owned(), size);
        if let Some(entry) = self.0.get_mut(&key) {
            let unused = now.duration_since(entry.used) > UNUSED;
            entry.used = now;
            if !(unused && matches!(entry.picture, Picture::Failed)) {
                return entry.picture.clone();
            }
        }
        if url.is_empty() {
            return Picture::Failed;
        }

        let loading = AppState::get(cx).backend.thumbnail(url);
        self.0.insert(
            key.clone(),
            Entry {
                picture: Picture::Loading,
                bytes: 0,
                used: now,
            },
        );
        cx.spawn(async move |images, cx| {
            let result = match loading.await {
                Ok(image) => {
                    let ready = cx.background_spawn(async move { prepare(image, size) });
                    Ok(ready.await)
                }
                Err(e) => Err(e),
            };
            let _ = images.update(cx, |images, cx| {
                let Some(entry) = images.0.get_mut(&key) else {
                    return;
                };
                match result {
                    Ok((picture, bytes)) => {
                        entry.picture = Picture::Ready(picture);
                        entry.bytes = bytes;
                        images.make_room(cx);
                    }
                    Err(e) => {
                        log::warn!("Could not load the thumbnail {}: {e}", key.0);
                        entry.picture = Picture::Failed;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        Picture::Loading
    }

    /// Forgets the pictures that have been off screen the longest.
    fn make_room(&mut self, cx: &mut App) {
        let now = cx.background_executor().now();
        let mut total: usize = self.0.values().map(|entry| entry.bytes).sum();
        while total > MAX_BYTES {
            let oldest = self
                .0
                .iter()
                .filter(|(_, entry)| entry.bytes > 0 && now.duration_since(entry.used) > UNUSED)
                .min_by_key(|(_, entry)| entry.used);
            let Some(key) = oldest.map(|(key, _)| key.clone()) else {
                return;
            };
            if let Some(entry) = self.0.remove(&key) {
                total -= entry.bytes;
                if let Picture::Ready(picture) = entry.picture {
                    // GPUI keeps its own copy until told otherwise.
                    cx.drop_image(picture, None);
                }
            }
        }
    }
}

fn prepare(mut image: RgbaImage, size: ImageSize) -> (Arc<RenderImage>, usize) {
    // Twice what is needed, for high-resolution screens.
    let limit = match size {
        ImageSize::Small => 320,
        ImageSize::Medium => 640,
        ImageSize::Full => u32::MAX,
        ImageSize::Stacked(layer) => {
            image = stacked(&image, 240, 135, layer);
            u32::MAX
        }
    };
    if image.width().max(image.height()) > limit {
        let scale = limit as f32 / image.width().max(image.height()) as f32;
        let side = |side: u32| ((side as f32 * scale).round() as u32).max(1);
        image = imageops::thumbnail(&image, side(image.width()), side(image.height()));
    }
    // GPUI wants blue first.
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let bytes = image.as_raw().len();
    (Arc::new(RenderImage::new(vec![Frame::new(image)])), bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Loaded;
    use crate::state::Environment;
    use crate::testing::FakeBackend;
    use gpui_kit::TestAppContext;
    use image::Rgba;
    use std::rc::Rc;

    fn install(cx: &mut TestAppContext) -> (Rc<FakeBackend>, AppState) {
        let backend = FakeBackend::new(Loaded::default());
        let app = cx.update(|cx| AppState::install(backend.clone(), Environment::test(), cx));
        (backend, app)
    }

    fn get(app: &AppState, url: &str, cx: &mut TestAppContext) -> Picture {
        cx.update(|cx| {
            app.images
                .update(cx, |images, cx| images.get(url, ImageSize::Small, cx))
        })
    }

    #[gpui_kit::test]
    fn a_picture_is_loaded_once(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        assert!(matches!(get(&app, "a", cx), Picture::Loading));
        assert!(matches!(get(&app, "a", cx), Picture::Loading));
        cx.run_until_parked();
        assert!(matches!(get(&app, "a", cx), Picture::Ready(_)));
        assert_eq!(backend.calls(), ["thumbnail a"]);
    }

    #[gpui_kit::test]
    fn a_failed_picture_is_tried_again_later(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        *backend.thumbnail.borrow_mut() = Err("offline".into());
        get(&app, "a", cx);
        cx.run_until_parked();
        assert!(matches!(get(&app, "a", cx), Picture::Failed));
        assert_eq!(backend.calls().len(), 1);

        *backend.thumbnail.borrow_mut() = Ok(RgbaImage::new(1, 1));
        cx.executor().advance_clock(UNUSED * 2);
        assert!(matches!(get(&app, "a", cx), Picture::Loading));
        cx.run_until_parked();
        assert!(matches!(get(&app, "a", cx), Picture::Ready(_)));
    }

    #[gpui_kit::test]
    fn no_address_is_a_failure(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        assert!(matches!(get(&app, "", cx), Picture::Failed));
        assert!(backend.calls().is_empty());
    }

    #[gpui_kit::test]
    fn only_pictures_off_screen_are_forgotten(cx: &mut TestAppContext) {
        let (backend, app) = install(cx);
        // 16 MB each.
        *backend.thumbnail.borrow_mut() = Ok(RgbaImage::new(2048, 2048));
        let load = |url: &str, cx: &mut TestAppContext| {
            cx.update(|cx| {
                app.images
                    .update(cx, |images, cx| images.get(url, ImageSize::Full, cx))
            });
            cx.run_until_parked();
        };
        for url in ["a", "b", "c", "d", "e"] {
            load(url, cx);
        }
        let count = |cx: &mut TestAppContext| app.images.read_with(cx, |images, _| images.0.len());
        assert_eq!(count(cx), 5, "all are in use");

        cx.executor().advance_clock(UNUSED * 2);
        load("e", cx);
        load("f", cx);
        assert_eq!(count(cx), 4);
        app.images.read_with(cx, |images, _| {
            for url in ["e", "f"] {
                assert!(images.0.contains_key(&(url.into(), ImageSize::Full)));
            }
        });
    }

    #[test]
    fn pictures_are_shrunk_and_reordered() {
        let red = RgbaImage::from_pixel(1280, 720, Rgba([255, 0, 0, 255]));
        let (picture, bytes) = prepare(red.clone(), ImageSize::Small);
        assert_eq!(bytes, 320 * 180 * 4);
        assert_eq!(picture.as_bytes(0).unwrap()[..4], [0, 0, 255, 255]);
        assert_eq!(prepare(red, ImageSize::Full).1, 1280 * 720 * 4);
    }
}
