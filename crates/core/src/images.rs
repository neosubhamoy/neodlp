//! Thumbnails: downloaded once, cached on disk and decoded for display.

use image::imageops::{self, FilterType};
use image::{DynamicImage, RgbaImage};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Far above any real thumbnail.
const MAX_BYTES: usize = 20 * 1024 * 1024;
/// Enough for the largest place a thumbnail is shown, on a high-density screen.
const MAX_SIDE: u32 = 1280;

#[derive(Clone)]
pub struct Thumbnails {
    client: reqwest::Client,
    cache_dir: PathBuf,
}

impl Thumbnails {
    /// `cache_dir` is the app's; the pictures go in a folder inside it.
    pub fn new(cache_dir: &Path) -> Self {
        Self { client: reqwest::Client::new(), cache_dir: cache_dir.into() }
    }

    pub async fn get(&self, url: &str) -> Result<RgbaImage, String> {
        let file = cache_file(&self.cache_dir, url);
        if let Ok(bytes) = tokio::fs::read(&file).await {
            // Earlier versions cached whatever the server sent, error pages included.
            if let Ok(image) = decode_in_background(bytes).await {
                return Ok(image);
            }
        }
        let bytes = self.download(url).await?;
        let image = decode_in_background(bytes.clone()).await?;
        if let Err(e) = save(&file, &bytes).await {
            log::warn!("Could not cache a thumbnail: {e}");
        }
        Ok(image)
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        let request = self.client.get(url).timeout(Duration::from_secs(30));
        let mut response =
            request.send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            if bytes.len() + chunk.len() > MAX_BYTES {
                return Err("The thumbnail is too large".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}

/// The name earlier versions used, so their cache stays useful.
fn cache_file(cache_dir: &Path, url: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    cache_dir.join("thumbnails").join(format!("thumb_{}.jpg", hasher.finish()))
}

/// Writes to a temporary file first, so that nobody reads half a picture.
async fn save(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let temporary = file.with_extension(ulid::Ulid::generate().to_string());
    let result = match tokio::fs::write(&temporary, bytes).await {
        Ok(()) => tokio::fs::rename(&temporary, file).await,
        failed => failed,
    };
    if result.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    result
}

async fn decode_in_background(bytes: Vec<u8>) -> Result<RgbaImage, String> {
    tokio::task::spawn_blocking(move || decode(&bytes)).await.map_err(|e| e.to_string())?
}

/// Goes by the content: the names and types servers give are often wrong.
fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    let image = image::load_from_memory(bytes).map_err(|e| format!("Not a usable picture: {e}"))?;
    let image = if image.width().max(image.height()) > MAX_SIDE {
        image.resize(MAX_SIDE, MAX_SIDE, FilterType::Triangle)
    } else {
        image
    };
    Ok(image.into_rgba8())
}

/// The pictures peeking out from behind a playlist's thumbnail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StackLayer {
    Middle,
    Back,
}

/// A picture cropped to `width` × `height`, then blurred and darkened for its place in the stack.
/// Done up front because GPUI can't blur an element.
pub fn stacked(image: &RgbaImage, width: u32, height: u32, layer: StackLayer) -> RgbaImage {
    // The blur radius and brightness of the old stylesheet.
    let (blur, brightness) = match layer {
        StackLayer::Middle => (4.0, 0.75),
        StackLayer::Back => (8.0, 0.5),
    };
    let cropped = DynamicImage::ImageRgba8(image.clone())
        .resize_to_fill(width.max(1), height.max(1), FilterType::Triangle)
        .into_rgba8();
    let mut result = imageops::fast_blur(&cropped, blur);
    for pixel in result.pixels_mut() {
        for channel in &mut pixel.0[..3] {
            *channel = (f32::from(*channel) * brightness).round() as u8;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn picture(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let image = image::RgbImage::from_fn(width, height, |x, _| image::Rgb([if x < width / 2 { 200 } else { 40 }, 100, 50]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    /// Answers every request with `status` and `body`, counting them.
    async fn serve(status: &'static str, body: Vec<u8>) -> (String, Arc<AtomicUsize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/thumb.jpg", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let counter = requests.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                counter.fetch_add(1, Ordering::SeqCst);
                let _ = socket.read(&mut [0; 4096]).await;
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&body).await;
            }
        });
        (url, requests)
    }

    #[tokio::test]
    async fn a_thumbnail_is_downloaded_once_and_then_read_from_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let (url, requests) = serve("200 OK", picture(64, 36, ImageFormat::Jpeg)).await;
        assert_eq!(Thumbnails::new(dir.path()).get(&url).await.unwrap().dimensions(), (64, 36));
        assert_eq!(Thumbnails::new(dir.path()).get(&url).await.unwrap().dimensions(), (64, 36));
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        assert_eq!(std::fs::read_dir(dir.path().join("thumbnails")).unwrap().count(), 1, "no temporary files stay");
    }

    /// Earlier versions also cached error pages.
    #[tokio::test]
    async fn a_broken_cache_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let (url, requests) = serve("200 OK", picture(8, 8, ImageFormat::Png)).await;
        let file = cache_file(dir.path(), &url);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "<html>not found</html>").unwrap();
        Thumbnails::new(dir.path()).get(&url).await.unwrap();
        Thumbnails::new(dir.path()).get(&url).await.unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn failures_are_errors_and_are_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let thumbnails = Thumbnails::new(dir.path());
        let (missing, _) = serve("404 Not Found", picture(8, 8, ImageFormat::Png)).await;
        assert!(thumbnails.get(&missing).await.unwrap_err().contains("404"));
        let (page, requests) = serve("200 OK", b"<html></html>".to_vec()).await;
        assert!(thumbnails.get(&page).await.is_err());
        assert!(thumbnails.get(&page).await.is_err());
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        let (huge, _) = serve("200 OK", vec![0; MAX_BYTES + 1]).await;
        assert!(thumbnails.get(&huge).await.unwrap_err().contains("too large"));
        assert!(thumbnails.get("").await.is_err());
        assert!(!dir.path().join("thumbnails").exists());
    }

    #[tokio::test]
    async fn an_unwritable_cache_still_shows_the_picture() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("file");
        std::fs::write(&blocked, "").unwrap();
        let (url, _) = serve("200 OK", picture(8, 8, ImageFormat::Png)).await;
        assert!(Thumbnails::new(&blocked).get(&url).await.is_ok());
    }

    #[test]
    fn common_formats_are_decoded_whatever_their_name() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP, ImageFormat::Gif] {
            assert_eq!(decode(&picture(16, 9, format)).unwrap().dimensions(), (16, 9), "{format:?}");
        }
        assert!(decode(b"").is_err());
    }

    #[test]
    fn large_pictures_are_scaled_down_to_save_memory() {
        assert_eq!(decode(&picture(2560, 1440, ImageFormat::Jpeg)).unwrap().dimensions(), (1280, 720));
        assert_eq!(decode(&picture(1280, 720, ImageFormat::Jpeg)).unwrap().dimensions(), (1280, 720));
    }

    #[test]
    fn stacked_pictures_fill_their_box_darkened_and_blurred() {
        let sharp = RgbaImage::from_fn(200, 200, |x, _| if x < 100 { Rgba([200, 200, 200, 255]) } else { Rgba([0, 0, 0, 255]) });
        let middle = stacked(&sharp, 160, 90, StackLayer::Middle);
        assert_eq!(middle.dimensions(), (160, 90));
        let red = |image: &RgbaImage, x| image.get_pixel(x, 45)[0] as i32;
        assert!((red(&middle, 5) - 150).abs() <= 2, "75% as bright, got {}", red(&middle, 5));
        assert!((40..110).contains(&red(&middle, 80)), "the edge is soft, got {}", red(&middle, 80));
        let back = stacked(&sharp, 160, 90, StackLayer::Back);
        assert!((red(&back, 5) - 100).abs() <= 2, "50% as bright, got {}", red(&back, 5));
        assert!(red(&back, 92) > 0 && red(&middle, 95) == 0, "the back one is blurred further");
        assert_eq!(back.get_pixel(5, 45)[3], 255, "opacity is untouched");
        assert_eq!(stacked(&sharp, 0, 0, StackLayer::Back).dimensions(), (1, 1));
    }
}
