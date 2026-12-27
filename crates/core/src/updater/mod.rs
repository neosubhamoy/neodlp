//! Updates of the app itself: finds a newer release, downloads it, checks its signature and starts
//! installing it. On Linux it only finds one. For the GPUI app; the Tauri app has its own.

pub mod install;
pub mod manifest;
mod signature;

use install::Next;
use manifest::{File, Manifest, Package, Target};
use semver::Version;
use std::sync::Mutex;
use std::time::Duration;

/// Not `latest.json`: versions before 0.4.6 read that one, and can't tell which systems a release
/// needs.
const MANIFEST: &str = match TEST_MANIFEST {
    Some(url) => url,
    None => "https://github.com/neosubhamoy/neodlp/releases/latest/download/latest-v2.json",
};
/// Set while building, for trying real updates with a key and a server of our own. `cargo xtask
/// bundle` never passes them on.
const TEST_MANIFEST: Option<&str> = option_env!("NEODLP_TEST_MANIFEST");
const TEST_KEY: Option<&str> = option_env!("NEODLP_TEST_KEY");
/// A connection that sends nothing for this long is dead.
const SILENCE: Duration = Duration::from_secs(30);

pub struct Updater {
    client: reqwest::Client,
    manifest: String,
    key: String,
    target: Target,
    found: Mutex<Option<Update>>,
}

/// What to tell the user about a newer version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// The changelog, in Markdown. May be empty.
    pub notes: String,
}

#[derive(Debug, Clone)]
struct Update {
    version: Version,
    package: Package,
    file: File,
}

/// Downloaded, and signed by us.
#[derive(Debug)]
pub struct Verified {
    version: Version,
    package: Package,
    file: Vec<u8>,
}

impl Verified {
    pub async fn install(self) -> Result<Next, String> {
        tokio::task::spawn_blocking(move || install::install(self.package, &self.file, &self.version))
            .await
            .map_err(|e| e.to_string())?
    }
}

impl Updater {
    /// `package` is unknown for a program that wasn't packaged. It can't update itself.
    pub fn new(package: Option<Package>) -> Self {
        Self::with(MANIFEST.into(), TEST_KEY.unwrap_or(signature::PUBLIC_KEY).into(), Target::current(package))
    }

    fn with(manifest: String, key: String, target: Target) -> Self {
        let client = reqwest::Client::builder()
            .https_only(!cfg!(test) && TEST_MANIFEST.is_none())
            .connect_timeout(SILENCE)
            .read_timeout(SILENCE)
            .build()
            .expect("the HTTP client can't be set up");
        Self { client, manifest, key, target, found: Mutex::default() }
    }

    /// Returns a newer release that this computer can use.
    pub async fn find(&self, current: &str) -> Result<Option<Release>, String> {
        let current = Version::parse(current).map_err(|e| e.to_string())?;
        let bytes = self.get(&self.manifest, |_| {}).await?;
        let manifest: Manifest =
            serde_json::from_slice(&bytes).map_err(|e| format!("The list of releases can't be read: {e}"))?;
        let version = manifest.version.clone();
        if !manifest.is_newer_than(&current) {
            return Ok(None);
        }
        if !manifest.suits(&self.target) {
            log::info!("NeoDLP {version} needs a newer system than this one");
            return Ok(None);
        }
        let update = manifest.file(&self.target).zip(self.target.package).map(|(file, package)| Update {
            version: version.clone(),
            package,
            file: file.clone(),
        });
        // On Linux the user gets it from the release's page.
        if update.is_none() && self.target.os != "linux" {
            log::info!("NeoDLP {version} has no package for {:?}", self.target);
            return Ok(None);
        }
        *self.found.lock().unwrap() = update;
        Ok(Some(Release { version: version.to_string(), notes: manifest.notes.unwrap_or_default() }))
    }

    /// Downloads what [`find`](Self::find) found. `progress` gets percentages.
    pub async fn download(&self, progress: impl Fn(f64)) -> Result<Verified, String> {
        let update = self.found.lock().unwrap().clone();
        let Update { version, package, file: File { url, signature } } =
            update.ok_or("There is no update to install")?;
        let file = self.get(url.as_str(), progress).await?;
        let key = self.key.clone();
        tokio::task::spawn_blocking(move || {
            signature::verify(&file, &signature, &key, &version)?;
            Ok(Verified { version, package, file })
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Fails if the connection ends before the file does.
    async fn get(&self, url: &str, progress: impl Fn(f64)) -> Result<Vec<u8>, String> {
        let error = |e: reqwest::Error| format!("The download failed: {}", causes(&e));
        let response = self.client.get(url).send().await.and_then(|response| response.error_for_status());
        let mut response = response.map_err(error)?;
        let size = response.content_length().filter(|size| *size > 0);
        let mut file = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(error)? {
            file.extend_from_slice(&chunk);
            if let Some(size) = size {
                progress((file.len() as f64 / size as f64 * 100.).min(100.));
            }
        }
        Ok(file)
    }
}

/// The error alone often only says that something went wrong.
fn causes(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text = format!("{text}: {cause}");
        source = cause.source();
    }
    text
}

impl Target {
    fn current(package: Option<Package>) -> Self {
        let os = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
        Self { os, arch: std::env::consts::ARCH, package, os_version: os_version() }
    }
}

#[cfg(windows)]
fn os_version() -> Option<String> {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut info =
        OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    // SAFETY: the structure is ours and says how large it is. Other functions lie to programs
    // whose manifest doesn't name the version.
    let status = unsafe { RtlGetVersion(&mut info) };
    (status == 0).then(|| format!("{}.{}.{}", info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber))
}

#[cfg(target_os = "macos")]
fn os_version() -> Option<String> {
    let mut text = [0u8; 32];
    let mut size = text.len();
    // SAFETY: at most `size` bytes are written to the buffer.
    let result = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            text.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    let version = std::ffi::CStr::from_bytes_until_nul(&text).ok()?.to_str().ok()?;
    (result == 0 && !version.is_empty()).then(|| version.to_owned())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_version() -> Option<String> {
    None
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use serde_json::json;
    use signature::testing::Signer;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    pub const FILE: &[u8] = &[7; 200_000];

    /// Offers version 2.0.0, of which only the first `sent` bytes arrive.
    pub async fn offering(os: &'static str, package: Option<Package>, sent: usize) -> Updater {
        let signer = Signer::new();
        let signature = signer.sign_version(FILE, "2.0.0");
        with_signature(os, package, sent, signature, signer.key()).await
    }

    pub async fn with_signature(
        os: &'static str,
        package: Option<Package>,
        sent: usize,
        signature: String,
        key: String,
    ) -> Updater {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let file = |name: &str| json!({"url": format!("{address}/{name}"), "signature": signature});
        let manifest = json!({
            "version": "2.0.0", "notes": "- **New**", "requirements": {"windows": "10.0.17763"},
            "platforms": {"windows-x86_64-nsis": file("a.exe"), "linux-x86_64-deb": file("a.deb")},
        })
        .to_string();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0; 2048];
                let read = stream.read(&mut request).await.unwrap();
                let (body, sent) = if request[..read].starts_with(b"GET /latest.json") {
                    (manifest.as_bytes(), manifest.len())
                } else {
                    (FILE, sent)
                };
                let head = format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len());
                stream.write_all(head.as_bytes()).await.unwrap();
                let _ = stream.write_all(&body[..sent]).await;
            }
        });
        let target = Target { os, arch: "x86_64", package, os_version: Some("10.0.19045".into()) };
        Updater::with(format!("{address}/latest.json"), key, target)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{offering, with_signature, FILE};
    use super::*;
    use signature::testing::Signer;
    use std::cell::RefCell;

    #[tokio::test]
    async fn an_update_is_found_downloaded_and_verified() {
        let updater = offering("windows", Some(Package::Nsis), FILE.len()).await;
        assert!(updater.download(|_| {}).await.is_err(), "nothing was found yet");
        let release = Release { version: "2.0.0".into(), notes: "- **New**".into() };
        assert_eq!(updater.find("1.0.0").await, Ok(Some(release)));
        let progress = RefCell::new(Vec::new());
        let update = updater.download(|percent| progress.borrow_mut().push(percent)).await.unwrap();
        assert_eq!((update.file.as_slice(), update.package), (FILE, Package::Nsis));
        let progress = progress.into_inner();
        assert!(progress.is_sorted() && progress.last() == Some(&100.), "{progress:?}");
    }

    #[tokio::test]
    async fn only_what_can_be_installed_is_offered() {
        let find = |os, package, current: &'static str| async move {
            offering(os, package, 0).await.find(current).await.unwrap().map(|release| release.version)
        };
        assert_eq!(find("windows", Some(Package::Nsis), "2.0.0").await, None);
        assert_eq!(find("windows", Some(Package::Msi), "1.0.0").await, None);
        assert_eq!(find("windows", None, "1.0.0").await, None);
        assert_eq!(find("linux", None, "1.0.0").await.as_deref(), Some("2.0.0"), "such as from the AUR");
        let mut old = offering("windows", Some(Package::Nsis), 0).await;
        old.target.os_version = Some("6.1.7601".into());
        assert_eq!(old.find("1.0.0").await, Ok(None));
    }

    #[tokio::test]
    async fn an_interrupted_download_is_an_error() {
        let updater = offering("windows", Some(Package::Nsis), FILE.len() / 2).await;
        updater.find("1.0.0").await.unwrap();
        assert!(updater.download(|_| {}).await.unwrap_err().starts_with("The download failed"));
    }

    #[tokio::test]
    async fn a_file_with_a_wrong_signature_is_refused() {
        let (ours, other) = (Signer::new(), Signer::new());
        for signature in [other.sign_version(FILE, "2.0.0"), ours.sign_version(b"x", "2.0.0"), ours.sign_version(FILE, "1.5.0")] {
            let updater = with_signature("windows", Some(Package::Nsis), FILE.len(), signature, ours.key()).await;
            updater.find("1.0.0").await.unwrap();
            assert!(updater.download(|_| {}).await.unwrap_err().contains("sign"));
        }
    }

    #[test]
    fn the_version_of_the_system_is_known() {
        let target = Target::current(None);
        println!("{target:?}");
        assert!(["windows", "darwin", "linux"].contains(&target.os));
        assert_eq!(target.os_version.is_some(), target.os != "linux");
        if let Some(version) = target.os_version {
            assert!(version.split('.').next().unwrap().parse::<u32>().unwrap() >= 10);
        }
    }
}
