//! The player: mpv's library, loaded when it is first needed. It draws on a thread of its own: on an
//! Intel or AMD graphics card on Linux, and otherwise, or if that fails, into memory.
//!
//! Rules learned the hard way:
//! - The library is never unloaded.
//! - Before the app ends, every player's thread must have ended ([`Previews::close`]), or it crashes.

#[cfg(target_os = "linux")]
use super::gpu::Gpu;
use super::player::{Feed, Picture, Player, PreviewError};
use super::source::{Cookie, Source};
use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// About half an hour in 4K.
const CACHE_LIMIT: u64 = 4 << 30;
/// How much is loaded in advance, in seconds. All of a long video would be a waste if someone only
/// looks at its start.
const READ_AHEAD: &str = "120";
/// Once the cache is full.
const READ_AHEAD_FULL: &str = "1";

/// Until the window says how large the player is.
const FIRST_SIZE: (u32, u32) = (854, 480);

/// The colours while `vaapi` decodes, from -100 to 100. Everything else keeps mpv's, which are 0.
const VAAPI_COLOURS: [(&str, &str); 2] = [("contrast", "7"), ("saturation", "45")];

/// Keeps loud videos below what a sound card can play, or they are distorted: 3 dB quieter, as sites
/// do with loud videos themselves, and never above -1 dB. After making it stereo, as that adds up
/// all channels.
const LIMITER: &str = "format=channels=stereo,alimiter=level_in=0.708:limit=0.891:level=disabled";

type Handle = *mut c_void;
type Callback = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct Event {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct EventEndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct EventLog {
    prefix: *const c_char,
    level: *const c_char,
    text: *const c_char,
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct OpenGl {
    get_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    context: *mut c_void,
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct Framebuffer {
    id: c_int,
    width: c_int,
    height: c_int,
    format: c_int,
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct Drm {
    screen: c_int,
    crtc: c_int,
    connector: c_int,
    request: *mut c_void,
    render: c_int,
}

// From mpv/client.h, mpv/render.h and mpv/render_gl.h.
const EVENT_NONE: c_int = 0;
const EVENT_SHUTDOWN: c_int = 1;
const EVENT_LOG: c_int = 2;
const EVENT_END_FILE: c_int = 7;
const EVENT_PLAYBACK_RESTART: c_int = 21;
const EVENT_PROPERTY: c_int = 22;
const END_FILE_ERROR: c_int = 4;
const FORMAT_STRING: c_int = 1;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const PARAM_END: c_int = 0;
const PARAM_API: c_int = 1;
#[cfg(target_os = "linux")]
const PARAM_OPENGL: c_int = 2;
#[cfg(target_os = "linux")]
const PARAM_FRAMEBUFFER: c_int = 3;
#[cfg(target_os = "linux")]
const PARAM_DRM: c_int = 16;
const PARAM_SIZE: c_int = 17;
const PARAM_FORMAT: c_int = 18;
const PARAM_STRIDE: c_int = 19;
const PARAM_PIXELS: c_int = 20;
const UPDATE_FRAME: u64 = 1;

macro_rules! library {
    ($($name:ident: fn($($arg:ty),*) $(-> $result:ty)?;)*) => {
        #[derive(Clone, Copy)]
        struct Mpv {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $result)?,)*
        }

        impl Mpv {
            fn from_library(library: &Library) -> Result<Self, libloading::Error> {
                // Safety: the types are those of the headers.
                unsafe {
                    Ok(Self { $($name: *library.get(concat!("mpv_", stringify!($name)).as_bytes())?,)* })
                }
            }
        }
    };
}

library! {
    create: fn() -> Handle;
    initialize: fn(Handle) -> c_int;
    terminate_destroy: fn(Handle);
    set_option_string: fn(Handle, *const c_char, *const c_char) -> c_int;
    request_log_messages: fn(Handle, *const c_char) -> c_int;
    command: fn(Handle, *mut *const c_char) -> c_int;
    command_async: fn(Handle, u64, *mut *const c_char) -> c_int;
    observe_property: fn(Handle, u64, *const c_char, c_int) -> c_int;
    wait_event: fn(Handle, f64) -> *mut Event;
    set_wakeup_callback: fn(Handle, Option<Callback>, *mut c_void);
    error_string: fn(c_int) -> *const c_char;
    render_context_create: fn(*mut Handle, Handle, *mut RenderParam) -> c_int;
    render_context_set_update_callback: fn(Handle, Option<Callback>, *mut c_void);
    render_context_update: fn(Handle) -> u64;
    render_context_render: fn(Handle, *mut RenderParam) -> c_int;
    render_context_free: fn(Handle);
}

impl Mpv {
    /// Tries again next time if it isn't found, as it may be installed in the meantime.
    fn load(candidates: &[PathBuf]) -> Result<Self, String> {
        static LOADED: Mutex<Option<Mpv>> = Mutex::new(None);
        let mut loaded = LOADED.lock().unwrap();
        if let Some(mpv) = *loaded {
            return Ok(mpv);
        }
        let mut errors = Vec::new();
        for path in candidates {
            // Safety: mpv's library has no requirements for being loaded.
            let library = match unsafe { Library::new(path) } {
                Ok(library) => std::mem::ManuallyDrop::new(library),
                Err(e) => {
                    errors.push(e.to_string());
                    continue;
                }
            };
            match Self::from_library(&library) {
                Ok(mpv) => {
                    *loaded = Some(mpv);
                    return Ok(mpv);
                }
                Err(e) => errors.push(e.to_string()),
            }
        }
        Err(format!("mpv could not be loaded: {}", errors.join("; ")))
    }

    fn check(&self, code: c_int, what: &str) -> Result<(), String> {
        if code >= 0 {
            return Ok(());
        }
        Err(format!("{what}: {}", self.describe(code)))
    }

    fn describe(&self, code: c_int) -> String {
        // Safety: it returns a constant string for any number.
        unsafe { string((self.error_string)(code)) }
    }
}

/// Safety: `text` is null or ends with a zero byte.
unsafe fn string(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    CStr::from_ptr(text).to_string_lossy().into_owned()
}

enum Message {
    /// mpv has an event or a picture.
    Wake,
    Command(Vec<String>),
    Size(u32, u32),
    Stop,
}

struct MpvPlayer {
    feed: Arc<Feed>,
    messages: Sender<Message>,
}

impl MpvPlayer {
    fn command(&self, parts: &[&str]) {
        let parts = parts.iter().map(ToString::to_string).collect();
        // It fails when playback has ended with an error, which the feed has reported.
        let _ = self.messages.send(Message::Command(parts));
    }
}

impl Player for MpvPlayer {
    fn feed(&self) -> Arc<Feed> {
        self.feed.clone()
    }

    fn set_paused(&self, paused: bool) {
        self.command(&["set", "pause", if paused { "yes" } else { "no" }]);
    }

    fn seek(&self, time: f64) {
        self.command(&["seek", &time.max(0.).to_string(), "absolute"]);
    }

    fn set_volume(&self, volume: f64) {
        self.command(&["set", "volume", &(volume.clamp(0., 1.) * 100.).to_string()]);
    }

    fn set_size(&self, width: u32, height: u32) {
        let _ = self.messages.send(Message::Size(width.max(1), height.max(1)));
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        // Ending takes a moment, for which the window shouldn't wait.
        let _ = self.messages.send(Message::Stop);
    }
}

type Running = Vec<(Sender<Message>, JoinHandle<()>)>;

/// Opens players and knows which are still running.
#[derive(Clone)]
pub struct Previews {
    libraries: Arc<[PathBuf]>,
    /// Where players keep what they have loaded, each in a folder of its own.
    cache: PathBuf,
    /// In bytes, for each player.
    cache_limit: u64,
    /// The graphics card to draw on. Without one, mpv draws into memory.
    card: Option<PathBuf>,
    /// `None` once the app is closing.
    running: Arc<Mutex<Option<Running>>>,
}

impl Previews {
    /// `libraries` is where mpv's may be, best first.
    pub fn new(libraries: Vec<PathBuf>, cache: PathBuf) -> Self {
        #[cfg(target_os = "linux")]
        let card = super::gpu::render_node(Path::new("/sys/class/drm"));
        #[cfg(not(target_os = "linux"))]
        let card = None;
        Self { libraries: libraries.into(), cache, cache_limit: CACHE_LIMIT, card, running: Arc::new(Mutex::new(Some(Vec::new()))) }
    }

    /// Starts playing. Problems with the stream itself are reported through the feed.
    pub fn open(&self, source: &Source, proxy: Option<&str>) -> Result<Box<dyn Player>, PreviewError> {
        let (url, options, lists) = arguments(source, proxy);
        self.start(url, options, lists)
    }

    /// `lists` are options with several values, each given as it is.
    fn start(
        &self,
        url: String,
        options: Options,
        lists: Options,
    ) -> Result<Box<dyn Player>, PreviewError> {
        let mut running = self.running.lock().unwrap();
        let running = running.as_mut().ok_or_else(|| "The app is closing".to_string())?;
        let mpv = Mpv::load(&self.libraries).map_err(PreviewError::NoLibrary)?;
        let feed = Arc::new(Feed::default());
        feed.update(|status| status.loading = true);
        let (messages, inbox) = channel();
        let player = MpvPlayer { feed: feed.clone(), messages: messages.clone() };
        let waker = messages.clone();
        let card = self.card.clone();
        running.retain(|(_, thread)| !thread.is_finished());
        if running.is_empty() {
            // Left behind by a crash.
            let _ = std::fs::remove_dir_all(&self.cache);
        }
        let cache = Cache::new(&self.cache, self.cache_limit);
        let play = move || {
            let result = Session::new(mpv, waker).and_then(|mut session| {
                session.cache = cache;
                session.open(&url, &options, &lists, card.as_deref())?;
                session.play(&inbox, &feed)
            });
            if let Err(e) = result {
                log::warn!("The preview stopped: {e}");
                feed.update(|status| {
                    status.loading = false;
                    status.error = Some(e);
                });
            }
        };
        let thread = std::thread::Builder::new().name("preview".into()).spawn(play).map_err(|e| e.to_string())?;
        running.push((messages, thread));
        Ok(Box::new(player))
    }

    /// Ends every player, waits for that and lets no more start. Returns whether there was one.
    pub fn close(&self) -> bool {
        let running = self.running.lock().unwrap().take().unwrap_or_default();
        for (messages, _) in &running {
            let _ = messages.send(Message::Stop);
        }
        let mut any = false;
        for (_, thread) in running {
            any |= !thread.is_finished();
            let _ = thread.join();
        }
        any
    }
}

/// mpv leaves the fourth byte of every pixel undefined in memory. Four pixels at a time, as this would slow
/// down large videos in builds without optimization.
fn make_opaque(pixels: &mut [u8]) {
    const OPAQUE: u128 = u128::from_ne_bytes([0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]);
    // Safety: every value is valid for both types.
    let (start, middle, end) = unsafe { pixels.align_to_mut::<u128>() };
    let whole = start.len() % 4 == 0;
    if whole {
        for four in middle {
            *four |= OPAQUE;
        }
        for pixel in start.chunks_exact_mut(4).chain(end.chunks_exact_mut(4)) {
            pixel[3] = 255;
        }
    } else {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
    }
}

type Options = Vec<(&'static str, String)>;

/// The address, the options and the options that are lists.
fn arguments(source: &Source, proxy: Option<&str>) -> (String, Options, Options) {
    let mut options = Vec::new();
    let mut lists = Vec::new();
    if let Some(proxy) = proxy {
        options.push(("http-proxy", proxy.to_owned()));
    }
    for (name, value) in &source.headers {
        lists.push(("http-header-fields", format!("{name}: {value}")));
    }
    if let Some(audio) = &source.audio {
        lists.push(("audio-files", audio.clone()));
    }
    if !source.cookies.is_empty() {
        lists.push(("stream-lavf-o", format!("cookies={}", set_cookie_lines(&source.cookies))));
        options.push(("cookies-file", format!("memory://{}", cookie_file(&source.cookies))));
    }
    (source.url.clone(), options, lists)
}

/// For mpv versions that load everything with FFmpeg.
fn set_cookie_lines(cookies: &[Cookie]) -> String {
    let line = |cookie: &Cookie| {
        let Cookie { name, value, domain, path, secure } = cookie;
        format!("{name}={value}; path={path}; domain={domain};{}", if *secure { " secure;" } else { "" })
    };
    cookies.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// The format of cookies.txt, for mpv versions that use curl.
fn cookie_file(cookies: &[Cookie]) -> String {
    let flag = |on| if on { "TRUE" } else { "FALSE" };
    let line = |cookie: &Cookie| {
        let Cookie { name, value, domain, path, secure } = cookie;
        format!("{domain}\t{}\t{path}\t{}\t0\t{name}\t{value}\n", flag(domain.starts_with('.')), flag(*secure))
    };
    let lines: String = cookies.iter().map(line).collect();
    format!("# Netscape HTTP Cookie File\n{lines}")
}

/// What a player has loaded, on the disk as videos can be large. Removed when it is dropped.
struct Cache {
    folder: PathBuf,
    /// Every start has a folder of its own in there, as the files of the last one stay for a moment.
    starts: u32,
    limit: u64,
    full: bool,
}

impl Cache {
    /// Without a folder, mpv keeps a little in memory.
    fn new(parent: &Path, limit: u64) -> Option<Self> {
        let folder = parent.join(ulid::Ulid::generate().to_string());
        if let Err(e) = std::fs::create_dir_all(&folder) {
            log::warn!("Previews can't be kept in {}: {e}", folder.display());
            return None;
        }
        // Never more than half of what is free.
        let limit = free_space(&folder).map_or(limit, |free| limit.min(free / 2));
        Some(Self { folder, starts: 0, limit, full: false })
    }

    fn current(&self) -> PathBuf {
        self.folder.join(self.starts.to_string())
    }

    /// Returns the folder for the next start.
    fn start_over(&mut self) -> Result<String, String> {
        self.starts += 1;
        self.full = false;
        let folder = self.current();
        std::fs::create_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        Ok(folder.to_string_lossy().into_owned())
    }

    /// mpv only ever adds to its files, also when it has no use for a part any more.
    fn size(&self) -> u64 {
        let files = std::fs::read_dir(self.current()).into_iter().flatten().flatten();
        files.filter_map(|file| std::fs::metadata(file.path()).ok()).map(|file| file.len()).sum()
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.folder) {
            log::warn!("{} is left: {e}", self.folder.display());
        }
    }
}

/// In bytes. Only known on Unix.
#[cfg(unix)]
fn free_space(folder: &Path) -> Option<u64> {
    let path = c_string(folder.to_str()?).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // Safety: the path ends with a zero byte, and the result is only read if it was written.
    let info = unsafe { (libc::statvfs(path.as_ptr(), info.as_mut_ptr()) == 0).then(|| info.assume_init())? };
    // The types differ between systems.
    #[allow(clippy::unnecessary_cast)]
    Some(info.f_bavail as u64 * info.f_frsize as u64)
}

#[cfg(not(unix))]
fn free_space(_: &Path) -> Option<u64> {
    None
}

/// Safety: `context` is the `Sender` of a [`Session`], which outlives mpv's use of it.
unsafe extern "C" fn wake(context: *mut c_void) {
    let _ = (*context.cast::<Sender<Message>>()).send(Message::Wake);
}

/// One mpv, used on one thread only.
struct Session {
    mpv: Mpv,
    handle: Handle,
    renderer: Handle,
    waker: *mut Sender<Message>,
    /// What is played.
    url: String,
    /// Removed after mpv has ended.
    cache: Option<Cache>,
    /// Boxed, as mpv keeps their addresses. Freed last.
    #[cfg(target_os = "linux")]
    gpu: Option<(Box<Gpu>, Box<Drm>)>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // Safety: in this order, nothing uses what is already gone.
        unsafe {
            if !self.renderer.is_null() {
                (self.mpv.render_context_free)(self.renderer);
            }
            (self.mpv.terminate_destroy)(self.handle);
            drop(Box::from_raw(self.waker));
        }
    }
}

impl Session {
    fn new(mpv: Mpv, waker: Sender<Message>) -> Result<Self, String> {
        // mpv refuses to work with decimal commas. Rust itself doesn't use this setting.
        #[cfg(unix)]
        // Safety: the string is constant.
        unsafe {
            libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
        }
        // Safety: it has no requirements.
        let handle = unsafe { (mpv.create)() };
        if handle.is_null() {
            return Err("mpv could not be started".into());
        }
        let waker = Box::into_raw(Box::new(waker));
        Ok(Self {
            mpv,
            handle,
            renderer: ptr::null_mut(),
            waker,
            url: String::new(),
            cache: None,
            #[cfg(target_os = "linux")]
            gpu: None,
        })
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let (key, value) = (c_string(name)?, c_string(value)?);
        // Safety: both strings live until it returns.
        let code = unsafe { (self.mpv.set_option_string)(self.handle, key.as_ptr(), value.as_ptr()) };
        self.mpv.check(code, name)
    }

    fn command(&self, parts: &[&str], wait: bool) -> Result<(), String> {
        let strings = parts.iter().map(|part| c_string(part)).collect::<Result<Vec<_>, _>>()?;
        let mut args: Vec<_> = strings.iter().map(|part| part.as_ptr()).collect();
        args.push(ptr::null());
        // Safety: mpv copies the strings before it returns; the list ends with null.
        let code = unsafe {
            if wait {
                (self.mpv.command)(self.handle, args.as_mut_ptr())
            } else {
                (self.mpv.command_async)(self.handle, 0, args.as_mut_ptr())
            }
        };
        self.mpv.check(code, parts[0])
    }

    fn open(
        &mut self,
        url: &str,
        options: &[(&str, String)],
        lists: &[(&str, String)],
        card: Option<&Path>,
    ) -> Result<(), String> {
        let fixed = [
            ("vo", "libmpv"),
            ("keep-open", "yes"),
            ("audio-client-name", "NeoDLP"),
            ("audio-fallback-to-null", "yes"),
            ("demuxer-max-bytes", "64MiB"),
            ("demuxer-max-back-bytes", "64MiB"),
            ("demuxer-seekable-cache", "yes"),
            ("cache-secs", READ_AHEAD),
            ("network-timeout", "20"),
            ("sub", "no"),
        ];
        for (name, value) in fixed {
            self.set(name, value)?;
        }
        // The address comes from yt-dlp already. Builds without Lua, such as the one shipped for
        // macOS, can't ask it again and don't have the option.
        let _ = self.set("ytdl", "no");
        if let Some(folder) = self.cache.as_mut().map(Cache::start_over).transpose()? {
            // The limits above are then for its table of contents, which stays in memory.
            let kept = self
                .set("demuxer-cache-dir", &folder)
                .and_then(|_| self.set("demuxer-cache-unlink-files", "whendone"))
                .and_then(|_| self.set("cache-on-disk", "yes"));
            if let Err(e) = kept {
                log::warn!("This version of mpv keeps less of a preview: {e}");
            }
        }
        // Not every build of mpv has it.
        if let Err(e) = self.set("af", LIMITER) {
            log::warn!("Loud previews may be distorted: {e}");
        }
        // Older versions can't read a cookie file from memory, and would then ignore the list.
        let mut curl = self.set("curl-enabled", "yes").is_ok();
        if curl {
            self.set("cookies", "yes")?;
            // Instead of half a minute. Someone is waiting, and there is a second attempt.
            self.set("curl-connect-timeout", "10")?;
        }
        for (name, value) in options {
            self.set(name, value)?;
            curl &= (*name, value.as_str()) != ("curl-enabled", "no");
        }
        // FFmpeg only knows HTTP proxies, and goes around all others without a word.
        let proxy = options.iter().find(|(name, _)| *name == "http-proxy").map(|(_, value)| value.to_lowercase());
        if !curl && proxy.is_some_and(|proxy| !proxy.starts_with("http://")) {
            return Err("With this version of mpv, previews only work with HTTP proxies".into());
        }
        if card.is_some() {
            // Otherwise it also prepares other cards, which wakes them.
            let _ = self.set("gpu-hwdec-interop", "vaapi");
            // Built-in cards are too slow for the better ways of resizing: 20 pictures/s in 4K.
            for (name, value) in [
                ("scale", "bilinear"),
                ("cscale", "bilinear"),
                ("dscale", "bilinear"),
                ("dither-depth", "no"),
                ("correct-downscaling", "no"),
                ("linear-downscaling", "no"),
                ("sigmoid-upscaling", "no"),
            ] {
                self.set(name, value)?;
            }
        }
        // Safety: the handle is valid and strings are constant. The callback's context lives as
        // long as the handle.
        unsafe {
            self.mpv.check((self.mpv.initialize)(self.handle), "mpv could not be started")?;
            (self.mpv.request_log_messages)(self.handle, c"warn".as_ptr());
            for (name, format) in [
                (c"time-pos", FORMAT_DOUBLE),
                (c"duration", FORMAT_DOUBLE),
                (c"demuxer-cache-time", FORMAT_DOUBLE),
                (c"pause", FORMAT_FLAG),
                (c"paused-for-cache", FORMAT_FLAG),
                (c"seeking", FORMAT_FLAG),
                (c"eof-reached", FORMAT_FLAG),
                (c"demuxer-cache-idle", FORMAT_FLAG),
                (c"hwdec-current", FORMAT_STRING),
            ] {
                (self.mpv.observe_property)(self.handle, 0, name.as_ptr(), format);
            }
            (self.mpv.set_wakeup_callback)(self.handle, Some(wake), self.waker.cast());
        }
        self.prepare_drawing(card)?;
        // Safety: as above.
        unsafe {
            (self.mpv.render_context_set_update_callback)(self.renderer, Some(wake), self.waker.cast());
        }
        for (name, value) in lists {
            // Unlike in an option, commas and colons have no meaning here.
            self.command(&["change-list", name, "append", value], true)?;
        }
        self.url = url.to_owned();
        self.command(&["loadfile", url], true)
    }

    /// Reads no further ahead once the cache is full, and starts over with an empty one when that
    /// is used up. Nothing else gives the space back.
    fn limit_cache(&mut self, feed: &Feed, waiting: &mut Waiting) -> Result<(), String> {
        let Some(cache) = &mut self.cache else { return Ok(()) };
        if !cache.full {
            if cache.size() < cache.limit {
                return Ok(());
            }
            cache.full = true;
            log::info!("The preview's cache is full");
            return self.command(&["set", "cache-secs", READ_AHEAD_FULL], true);
        }
        let status = feed.status();
        // At the very end there is nothing left to load.
        if status.buffered > status.time + 1.5 || status.buffered > status.duration - 1. || waiting.any() {
            return Ok(());
        }
        let folder = cache.start_over()?;
        waiting.opening = true;
        (waiting.last_loaded, waiting.idle) = (status.time, false);
        self.command(&["set", "demuxer-cache-dir", &folder], true)?;
        self.command(&["set", "cache-secs", READ_AHEAD], true)?;
        self.command(&["set", "start", &status.time.to_string()], true)?;
        self.command(&["loadfile", &self.url], true)
    }

    fn prepare_drawing(&mut self, card: Option<&Path>) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        if let Some(card) = card {
            match self.draw_on(card) {
                Ok(()) => {
                    log::info!("The preview is drawn on {}", card.display());
                    for (name, value) in VAAPI_COLOURS {
                        self.set(name, value)?;
                    }
                    // What the card can't decode is decoded elsewhere, and still drawn there.
                    return self.set("hwdec", "vaapi,auto-copy-safe").or_else(|_| self.set("hwdec", "vaapi"));
                }
                Err(e) => log::warn!("The preview can't be drawn on {}: {e}", card.display()),
            }
        }
        let _ = card;
        // For large videos. Only what is known to work, and software for the rest.
        self.set("hwdec", "auto-copy-safe")?;
        self.create_renderer(&mut [
            RenderParam { kind: PARAM_API, data: c"sw".as_ptr() as *mut c_void },
            RenderParam { kind: PARAM_END, data: ptr::null_mut() },
        ])
    }

    fn create_renderer(&mut self, params: &mut [RenderParam]) -> Result<(), String> {
        // Safety: the handle is valid, and the list ends with `PARAM_END`.
        let code =
            unsafe { (self.mpv.render_context_create)(&mut self.renderer, self.handle, params.as_mut_ptr()) };
        self.mpv.check(code, "mpv can't draw")
    }

    #[cfg(target_os = "linux")]
    fn draw_on(&mut self, card: &Path) -> Result<(), String> {
        use std::os::fd::AsRawFd;
        use std::sync::atomic::AtomicPtr;
        let mut gpu = Box::new(Gpu::new(card)?);
        let mut opengl = OpenGl { get_address: Gpu::function, context: ptr::from_mut(&mut *gpu).cast() };
        // Only for drawing straight to a screen.
        static NO_REQUEST: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
        let mut drm = Box::new(Drm {
            screen: -1,
            crtc: -1,
            connector: -1,
            request: NO_REQUEST.as_ptr().cast(),
            render: gpu.card.as_raw_fd(),
        });
        self.create_renderer(&mut [
            RenderParam { kind: PARAM_API, data: c"opengl".as_ptr() as *mut c_void },
            RenderParam { kind: PARAM_OPENGL, data: ptr::from_mut(&mut opengl).cast() },
            RenderParam { kind: PARAM_DRM, data: ptr::from_mut(&mut *drm).cast() },
            RenderParam { kind: PARAM_END, data: ptr::null_mut() },
        ])?;
        self.gpu = Some((gpu, drm));
        Ok(())
    }

    fn play(&mut self, inbox: &Receiver<Message>, feed: &Feed) -> Result<(), String> {
        // What keeps it from playing right now.
        let mut waiting = Waiting { opening: true, ..Default::default() };
        let mut size = FIRST_SIZE;
        while let Ok(first) = inbox.recv() {
            let old_size = size;
            // mpv wakes up more often than there is something to do.
            for message in std::iter::once(first).chain(inbox.try_iter()) {
                match message {
                    Message::Wake => {}
                    Message::Command(parts) => {
                        let parts: Vec<_> = parts.iter().map(String::as_str).collect();
                        if let Err(e) = self.command(&parts, false) {
                            log::warn!("The preview could not {e}");
                        }
                    }
                    Message::Size(width, height) => size = (width, height),
                    Message::Stop => return Ok(()),
                }
            }
            if !self.handle_events(feed, &mut waiting)? {
                return Ok(());
            }
            feed.update(|status| {
                status.buffered = loaded_until(waiting.last_loaded, waiting.idle, status.duration);
            });
            if std::mem::take(&mut waiting.loaded_more) {
                self.limit_cache(feed, &mut waiting)?;
            }
            // Safety: the renderer is valid.
            let new = unsafe { (self.mpv.render_context_update)(self.renderer) } & UPDATE_FRAME != 0;
            waiting.pictures |= new;
            // A paused video needs the same picture in the new size.
            if new || (waiting.pictures && size != old_size) {
                feed.show(self.draw(size)?);
                waiting.opening = false;
            }
            feed.update(|status| status.loading = waiting.any());
        }
        Ok(())
    }

    /// Returns whether playback goes on.
    fn handle_events(&self, feed: &Feed, waiting: &mut Waiting) -> Result<bool, String> {
        loop {
            // Safety: an event and its data are valid until the next call. The type of the data
            // follows from the event's id, and from the format for properties.
            unsafe {
                let event = &*(self.mpv.wait_event)(self.handle, 0.);
                match event.id {
                    EVENT_NONE => return Ok(true),
                    EVENT_SHUTDOWN => return Ok(false),
                    EVENT_LOG => {
                        let line = &*event.data.cast::<EventLog>();
                        let text = string(line.text);
                        log::info!("mpv {}: {}", string(line.prefix), text.trim_end());
                        // The first is the cause of the others. Addresses are long and can be private.
                        if waiting.problem.is_none() && string(line.level) == "error" && !text.contains("://") {
                            waiting.problem = Some(text.trim().trim_start_matches("error: ").to_owned());
                        }
                    }
                    EVENT_END_FILE => {
                        let end = &*event.data.cast::<EventEndFile>();
                        if end.reason == END_FILE_ERROR {
                            let what = self.mpv.describe(end.error);
                            return Err(match waiting.problem.take() {
                                Some(problem) => format!("{what}: {problem}"),
                                None => what,
                            });
                        }
                    }
                    // Without pictures, this is when it can be heard.
                    EVENT_PLAYBACK_RESTART => waiting.opening = false,
                    EVENT_PROPERTY => {
                        let property = &*event.data.cast::<EventProperty>();
                        let name = string(property.name);
                        match property.format {
                            FORMAT_DOUBLE => {
                                let value = *property.data.cast::<f64>();
                                waiting.loaded_more |= name != "duration";
                                feed.update(|status| match name.as_str() {
                                    "time-pos" => status.time = value.max(0.),
                                    "duration" => status.duration = value,
                                    "demuxer-cache-time" => waiting.last_loaded = value,
                                    _ => {}
                                });
                            }
                            FORMAT_FLAG => {
                                let value = *property.data.cast::<c_int>() != 0;
                                match name.as_str() {
                                    "pause" => feed.update(|status| status.paused = value),
                                    "eof-reached" => feed.update(|status| status.ended = value),
                                    "paused-for-cache" => waiting.for_data = value,
                                    "seeking" => waiting.seeking = value,
                                    "demuxer-cache-idle" => waiting.idle = value,
                                    _ => {}
                                }
                            }
                            FORMAT_STRING => {
                                let value = string(*property.data.cast::<*const c_char>());
                                if !value.is_empty() {
                                    log::info!("The preview is decoded with: {value}");
                                    // Set in advance, so that the first picture has them already.
                                    let strong = value == "vaapi";
                                    for (name, value) in VAAPI_COLOURS {
                                        let value = if strong { value } else { "0" };
                                        self.command(&["set", name, value], false)?;
                                    }
                                }
                                feed.update(|status| status.decoder = value);
                            }
                            // It has no value at the moment.
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn draw(&mut self, (width, height): (u32, u32)) -> Result<Picture, String> {
        let mut pixels = vec![0; width as usize * height as usize * 4];
        #[cfg(target_os = "linux")]
        if let Some((gpu, _)) = &mut self.gpu {
            let id = gpu.framebuffer((width, height))?;
            let mut target = Framebuffer { id, width: width as c_int, height: height as c_int, format: 0 };
            let mut params = [
                RenderParam { kind: PARAM_FRAMEBUFFER, data: ptr::from_mut(&mut target).cast() },
                RenderParam { kind: PARAM_END, data: ptr::null_mut() },
            ];
            // Safety: the framebuffer has that size, and its context is current on this thread.
            let code = unsafe { (self.mpv.render_context_render)(self.renderer, params.as_mut_ptr()) };
            self.mpv.check(code, "mpv can't draw")?;
            gpu.read(&mut pixels);
            make_opaque(&mut pixels);
            return Ok(Picture { width, height, pixels });
        }
        let mut size = [width as c_int, height as c_int];
        let mut stride = width as usize * 4;
        let mut params = [
            RenderParam { kind: PARAM_SIZE, data: size.as_mut_ptr().cast() },
            RenderParam { kind: PARAM_FORMAT, data: c"bgr0".as_ptr() as *mut c_void },
            RenderParam { kind: PARAM_STRIDE, data: ptr::from_mut(&mut stride).cast() },
            RenderParam { kind: PARAM_PIXELS, data: pixels.as_mut_ptr().cast() },
            RenderParam { kind: PARAM_END, data: ptr::null_mut() },
        ];
        // Safety: the buffer has room for `height` lines of `stride` bytes.
        let code = unsafe { (self.mpv.render_context_render)(self.renderer, params.as_mut_ptr()) };
        self.mpv.check(code, "mpv can't draw")?;
        make_opaque(&mut pixels);
        Ok(Picture { width, height, pixels })
    }
}

/// Up to where a video is loaded, from the last picture there is and whether mpv has stopped loading.
fn loaded_until(last: f64, idle: bool, duration: f64) -> f64 {
    // It also stops when enough is loaded for now, which is only close to the end by chance.
    let rest = if idle { 5. } else { 0.5 };
    if duration > 0. && last > duration - rest {
        duration
    } else {
        last
    }
}

#[derive(Default)]
struct Waiting {
    opening: bool,
    /// There has been one.
    pictures: bool,
    for_data: bool,
    seeking: bool,
    /// The cache may have grown.
    loaded_more: bool,
    /// The last picture that is loaded, in seconds.
    last_loaded: f64,
    /// mpv isn't loading.
    idle: bool,
    /// The first error mpv has reported.
    problem: Option<String>,
}

impl Waiting {
    fn any(&self) -> bool {
        self.opening || self.for_data || self.seeking
    }
}

fn c_string(text: &str) -> Result<CString, String> {
    CString::new(text).map_err(|_| "a text contains a zero byte".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::player::Status;
    use crate::sidecar::mpv_libraries;
    use std::path::Path;
    use std::time::Duration;

    #[test]
    fn only_the_fourth_bytes_are_made_opaque() {
        for (from, pixels) in (0..20).flat_map(|from| [0, 1, 3, 4, 9].map(|pixels| (from, pixels))) {
            let mut bytes = vec![7; from + pixels * 4];
            make_opaque(&mut bytes[from..]);
            assert!(bytes[..from].iter().all(|byte| *byte == 7));
            assert!(bytes[from..].chunks(4).all(|pixel| pixel == [7, 7, 7, 255]), "{from} {pixels}");
        }
    }

    /// mpv reports the start of the last picture, and the sound may go on after it.
    #[test]
    fn everything_is_loaded_up_to_the_very_end() {
        assert_eq!(loaded_until(11.97, false, 12.), 12.);
        assert_eq!(loaded_until(9., true, 12.), 12.);
        assert_eq!(loaded_until(9., false, 12.), 9., "still loading");
        assert_eq!(loaded_until(120., true, 600.), 120., "enough for now");
        assert_eq!(loaded_until(3., true, 0.), 3., "the duration is not known");
    }

    #[test]
    fn a_missing_library_is_an_error() {
        let error = Mpv::load(&["/nowhere/libmpv.so".into()]).err();
        // Another test may have loaded it already.
        assert!(error.is_none_or(|e| e.starts_with("mpv could not be loaded: ")));
    }

    /// `close` them at the end of a test: the process crashes if it ends while a player still closes.
    fn previews() -> Previews {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/target/test-previews");
        let cache = target.join(format!("{}-{count}", std::process::id()));
        Previews::new(mpv_libraries(Path::new("/nowhere")), cache)
    }

    /// Generated by mpv, so no file or network is needed.
    fn test_video(previews: &Previews, seconds: u32) -> Box<dyn Player> {
        let url = format!("av://lavfi:testsrc=size=320x240:rate=30:duration={seconds}");
        previews.start(url, vec![("ao", "null".into())], vec![]).unwrap()
    }

    /// Needs `npm run download` for FFmpeg. The file is there as long as its folder.
    fn video_file(picture: &str) -> (tempfile::TempDir, String) {
        let folder = tempfile::tempdir().unwrap();
        let video = folder.path().join("video.mp4").to_string_lossy().into_owned();
        let binaries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
        let ffmpeg = std::fs::read_dir(binaries).unwrap().flatten().map(|entry| entry.path());
        let ffmpeg = ffmpeg.into_iter().find(|path| path.file_name().unwrap().to_string_lossy().starts_with("ffmpeg-"));
        let made = std::process::Command::new(ffmpeg.expect("FFmpeg is missing: npm run download"))
            .args(["-v", "error", "-f", "lavfi", "-i", picture])
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "30", "-pix_fmt", "yuv420p", "-colorspace", "bt709"])
            .arg(&video)
            .status();
        assert!(made.unwrap().success());
        (folder, video)
    }

    async fn wait(player: &dyn Player, what: &str, until: impl Fn(&Option<Picture>, &Status) -> bool) -> Option<Picture> {
        let feed = player.feed();
        let search = async {
            loop {
                let (picture, status) = feed.next().await;
                if until(&picture, &status) {
                    return picture;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(10), search).await.unwrap_or_else(|_| panic!("never: {what}"))
    }

    /// Needs mpv's library: `cargo test -p neodlp-core --lib e2e -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn e2e_a_video_plays_pauses_and_seeks() {
        let previews = previews();
        let player = test_video(&previews, 60);
        let picture = wait(&*player, "a picture", |picture, _| picture.is_some()).await.unwrap();
        assert_eq!(picture.pixels.len(), 854 * 480 * 4);
        assert!(picture.pixels.chunks_exact(4).all(|pixel| pixel[3] == 255));
        assert!(picture.pixels.chunks_exact(4).any(|pixel| pixel[..3] != [0, 0, 0]));
        wait(&*player, "it plays", |_, status| status.time > 0.5 && !status.loading && !status.paused).await;
        player.set_volume(0.5);
        player.set_paused(true);
        wait(&*player, "it pauses", |_, status| status.paused).await;
        player.seek(30.);
        wait(&*player, "it seeks while paused", |_, status| status.time >= 29.9 && !status.loading).await;
        let sized = |width| move |picture: &Option<Picture>, _: &Status| picture.as_ref().is_some_and(|p| p.width == width);
        player.set_size(1920, 1080);
        wait(&*player, "it is drawn larger while paused", sized(1920)).await;
        player.set_paused(false);
        wait(&*player, "it goes on", |_, status| status.time > 30.2 && !status.paused).await;
        assert!(previews.close(), "it was still playing");
        assert!(!previews.close(), "nothing is left");
        player.seek(1.);
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_the_end_can_be_left_again() {
        // Not generated by mpv, as it can't go back in that.
        let (_folder, video) = video_file("testsrc=size=320x240:rate=30:duration=2");
        let previews = previews();
        let player = previews.start(video, vec![("ao", "null".into())], vec![]).unwrap();
        wait(&*player, "it ends", |_, status| status.ended).await;
        player.seek(0.);
        player.set_paused(false);
        wait(&*player, "it starts over", |_, status| !status.ended && status.time < 0.9).await;
        wait(&*player, "it plays", |_, status| status.time > 1. && status.time < 1.9 && !status.paused).await;
        previews.close();
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_a_broken_stream_is_reported() {
        let source = Source { url: "http://127.0.0.1:9/x,y:z".into(), audio: None, headers: vec![], cookies: vec![] };
        let previews = previews();
        let player = previews.open(&source, None).unwrap();
        wait(&*player, "an error", |_, status| status.error.is_some() && !status.loading).await;
        previews.close();
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_sound_alone_is_played() {
        let options = vec![("ao", "null".into())];
        let previews = previews();
        let player = previews.start("av://lavfi:sine=duration=20".into(), options, vec![]).unwrap();
        wait(&*player, "it plays", |picture, status| {
            assert!(picture.is_none());
            status.time > 0.3 && !status.loading
        })
        .await;
        previews.close();
    }

    /// Many videos are louder than what a sound card can play, and so is 5.1 sound made stereo.
    #[tokio::test]
    #[ignore]
    async fn e2e_loud_sound_is_not_distorted() {
        let folder = tempfile::tempdir().unwrap();
        let tone = "1.4*sin(440*2*PI*t)";
        for (name, channels, layout) in [("stereo", 2, "stereo"), ("surround", 6, "5.1")] {
            let file = folder.path().join(name);
            let options = vec![
                ("ao", "pcm".into()),
                ("ao-pcm-file", file.to_string_lossy().into_owned()),
                ("audio-format", "float".into()),
                ("audio-channels", "stereo".into()),
            ];
            let tones = vec![tone; channels].join("|");
            let url = format!("av://lavfi:aevalsrc='{tones}':channel_layout={layout}:duration=2");
            let previews = previews();
            let player = previews.start(url, options, vec![]).unwrap();
            player.set_volume(1.);
            wait(&*player, "it plays", |_, status| status.time > 1.).await;
            previews.close();
            let wave = std::fs::read(file).unwrap();
            let start = wave.windows(4).position(|name| name == b"data").unwrap() + 8;
            let samples = wave[start..].chunks_exact(4).map(|s| f32::from_le_bytes(s.try_into().unwrap()));
            let peak = samples.fold(0f32, |peak, sample| peak.max(sample.abs()));
            println!("{name}: {peak}");
            assert!((0.5..0.95).contains(&peak), "{name}: {peak}");
        }
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_headers_and_cookies_reach_the_site() {
        // As in versions with and without curl.
        for curl in ["yes", "no"] {
            headers_and_cookies(curl).await;
        }
    }

    async fn headers_and_cookies(curl: &str) {
        use tokio::io::AsyncReadExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let source = Source {
            url: format!("http://127.0.0.1:{port}/v.mp4"),
            audio: None,
            headers: vec![("X-One".into(), "b, c: d".into()), ("User-Agent".into(), "Test/1".into())],
            cookies: [("a", "1", "127.0.0.1"), ("b", "2,3", "127.0.0.1"), ("c", "4", ".x.com")]
                .map(|(name, value, domain)| Cookie {
                    name: name.into(),
                    value: value.into(),
                    domain: domain.into(),
                    path: "/".into(),
                    secure: false,
                })
                .into(),
        };
        let (url, mut options, lists) = arguments(&source, None);
        options.push(("curl-enabled", curl.into()));
        let previews = previews();
        let _player = previews.start(url, options, lists).unwrap();
        let mut request = vec![0; 4096];
        let (mut socket, _) = listener.accept().await.unwrap();
        let length = socket.read(&mut request).await.unwrap();
        let request = String::from_utf8_lossy(&request[..length]).into_owned();
        println!("{request}");
        assert!(request.contains("X-One: b, c: d\r\n") && request.contains("User-Agent: Test/1\r\n"));
        assert!(request.contains("a=1") && request.contains("b=2,3"));
        assert!(!request.contains("c=4"), "it belongs to another site");
        previews.close();
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_nothing_goes_around_the_proxy() {
        use tokio::io::AsyncReadExt;
        let previews = previews();
        for (url, expected) in [("http://x.invalid/v.mp4", "GET http://x.invalid"), ("https://x.invalid/v.m3u8", "CONNECT x.invalid:443 ")] {
            for curl in ["yes", "no"] {
                let proxy = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let address = format!("http://{}", proxy.local_addr().unwrap());
                let source = Source { url: url.into(), audio: None, headers: vec![], cookies: vec![] };
                let (url, mut options, lists) = arguments(&source, Some(&address));
                options.push(("curl-enabled", curl.into()));
                let _player = previews.start(url, options, lists).unwrap();
                let accepted = tokio::time::timeout(Duration::from_secs(5), proxy.accept()).await;
                let (mut socket, _) = accepted.expect("the proxy isn't used").unwrap();
                let mut request = vec![0; 1024];
                let length = socket.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                assert!(request.starts_with(expected), "curl={curl}: {request}");
            }
        }
        previews.close();
    }

    /// Answers every request with the file of that name in `folder`, or the asked part of it.
    async fn serve(mut socket: tokio::net::TcpStream, folder: std::path::PathBuf) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let Ok(byte) = socket.read_u8().await else { return };
            request.push(byte);
        }
        let request = String::from_utf8_lossy(&request).into_owned();
        let path = request.split(' ').nth(1).unwrap().trim_start_matches('/').to_owned();
        let file = std::fs::read(folder.join(path)).unwrap();
        let range = request.lines().find_map(|line| line.to_lowercase().strip_prefix("range: bytes=").map(str::to_owned));
        let from = range.and_then(|range| range.split('-').next().unwrap().parse::<usize>().ok());
        let (code, from) = from.map_or((200, 0), |from| (206, from.min(file.len())));
        let (part, all) = (&file[from..], file.len());
        let head = format!(
            "HTTP/1.1 {code} OK\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{all}\r\n\
             Accept-Ranges: bytes\r\nConnection: close\r\n\r\n",
            part.len(),
            all - 1,
        );
        let _ = socket.write_all(head.as_bytes()).await;
        // 40 MB/s: faster than a site, but not so fast that a large file is there at once.
        for some in part.chunks(1 << 20) {
            if socket.write_all(some).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Takes the request to a SOCKS proxy off the connection, and returns the name of the site.
    async fn socks(socket: &mut tokio::net::TcpStream) -> std::io::Result<String> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut start = [0; 2];
        socket.read_exact(&mut start).await?;
        socket.read_exact(&mut vec![0; start[1] as usize]).await?;
        socket.write_all(&[5, 0]).await?;
        let mut request = [0; 5];
        socket.read_exact(&mut request).await?;
        assert_eq!(request[3], 3, "the proxy has to look up the name");
        let mut name = vec![0; request[4] as usize];
        socket.read_exact(&mut name).await?;
        socket.read_exact(&mut [0; 2]).await?;
        socket.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
        Ok(String::from_utf8(name).unwrap())
    }

    /// A site with a video too large for a small buffer. Returns its address, and the number of
    /// requests it gets.
    async fn large_video() -> (tempfile::TempDir, String, Arc<std::sync::atomic::AtomicUsize>) {
        let (folder, _) = video_file("testsrc2=size=1280x720:rate=30:duration=12,noise=alls=60:allf=t");
        let size = std::fs::metadata(folder.path().join("video.mp4")).unwrap().len();
        assert!(size > 90 << 20, "only {size} bytes");
        let site = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/video.mp4", site.local_addr().unwrap());
        let requests = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (files, count) = (folder.path().to_owned(), requests.clone());
        tokio::spawn(async move {
            while let Ok((socket, _)) = site.accept().await {
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                tokio::spawn(serve(socket, files.clone()));
            }
        });
        (folder, url, requests)
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_what_was_loaded_is_not_loaded_again() {
        let (_folder, url, requests) = large_video().await;
        let previews = previews();
        let player = previews.start(url, vec![("ao", "null".into())], vec![]).unwrap();
        wait(&*player, "all of it is loaded", |_, status| status.duration > 0. && status.buffered == status.duration).await;
        // mpv only seeks in a part once it knows where that ends, here with the file.
        tokio::time::sleep(Duration::from_millis(500)).await;
        let before = requests.load(std::sync::atomic::Ordering::SeqCst);
        for time in [10., 0., 6., 2.] {
            player.seek(time);
            wait(&*player, "it is there", |_, status| (status.time - time).abs() < 0.5 && !status.loading).await;
        }
        assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), before);
        let folder = previews.cache.clone();
        let files = || std::fs::read_dir(&folder).map_or(0, |files| files.count());
        assert_eq!(files(), 1, "in {}", folder.display());
        previews.close();
        assert_eq!(files(), 0, "it is gone with the player");
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_the_buffer_cannot_fill_the_disk() {
        let (_folder, url, _) = large_video().await;
        let previews = Previews { cache_limit: 50 << 20, ..previews() };
        let player = previews.start(url, vec![("ao", "null".into())], vec![]).unwrap();
        // It starts over with an empty one, at the same place.
        let last = std::cell::Cell::new(0.);
        let emptied = std::cell::Cell::new(false);
        wait(&*player, "it goes on with a new buffer", |_, status| {
            assert_eq!(status.error, None);
            assert!(status.time > last.get() - 0.5, "{} after {}", status.time, last.get());
            last.set(status.time.max(last.get()));
            emptied.set(emptied.get() || (status.loading && status.time > 1.));
            emptied.get() && !status.loading && status.time > 5.
        })
        .await;
        previews.close();
    }

    /// The site can only be reached through the proxy. A playlist, as its parts are loaded separately.
    #[tokio::test]
    #[ignore]
    async fn e2e_a_playlist_plays_through_a_socks_proxy() {
        let (folder, video) = video_file("testsrc=size=320x240:rate=30:duration=6");
        let binaries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries");
        let mut programs = std::fs::read_dir(binaries).unwrap().flatten().map(|entry| entry.path());
        let ffmpeg = programs.find(|path| path.file_name().unwrap().to_string_lossy().starts_with("ffmpeg-")).unwrap();
        let split = ["-c", "copy", "-hls_time", "2", "-hls_list_size", "0", "list.m3u8"];
        let made = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-i", &video])
            .args(split)
            .current_dir(folder.path())
            .status();
        assert!(made.unwrap().success());

        let proxy = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("socks5h://{}", proxy.local_addr().unwrap());
        let files = folder.path().to_owned();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = proxy.accept().await {
                let files = files.clone();
                tokio::spawn(async move {
                    if socks(&mut socket).await.is_ok_and(|name| name == "x.invalid") {
                        serve(socket, files).await;
                    }
                });
            }
        });
        let source = Source { url: "http://x.invalid/list.m3u8".into(), audio: None, headers: vec![], cookies: vec![] };
        let previews = previews();
        let player = previews.open(&source, Some(&address)).unwrap();
        wait(&*player, "it plays", |_, status| {
            assert_eq!(status.error, None);
            status.time > 0.5
        })
        .await;
        previews.close();
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_a_proxy_that_does_not_work_is_not_left_out() {
        for scheme in ["http", "https", "socks4", "socks5", "socks5h"] {
            for (curl, file) in [("yes", "v.mp4"), ("yes", "v.m3u8"), ("no", "v.mp4"), ("no", "v.m3u8")] {
                let site = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let url = format!("http://{}/{file}", site.local_addr().unwrap());
                let source = Source { url, audio: None, headers: vec![], cookies: vec![] };
                // Nothing listens there.
                let (url, mut options, lists) = arguments(&source, Some(&format!("{scheme}://127.0.0.1:9")));
                options.push(("curl-enabled", curl.into()));
                let previews = previews();
                let player = previews.start(url, options, lists).unwrap();
                tokio::select! {
                    _ = site.accept() => panic!("{scheme} {curl} {file}: it went around the proxy"),
                    _ = wait(&*player, "an error", |_, status| status.error.is_some()) => {}
                }
                previews.close();
            }
        }
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_the_reason_of_a_failure_is_told() {
        let source = Source { url: "http://127.0.0.1:9/v.mp4".into(), audio: None, headers: vec![], cookies: vec![] };
        let previews = previews();
        let player = previews.open(&source, None).unwrap();
        let reason = Mutex::new(String::new());
        wait(&*player, "an error", |_, status| {
            *reason.lock().unwrap() = status.error.clone().unwrap_or_default();
            status.error.is_some()
        })
        .await;
        let reason = reason.into_inner().unwrap();
        println!("{reason}");
        assert!(reason.to_lowercase().contains("connect"), "{reason}");
        previews.close();
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_players_can_be_opened_and_closed_quickly() {
        let previews = previews();
        for _ in 0..30 {
            drop(test_video(&previews, 5));
        }
        previews.close();
    }

    /// Needs an Intel or AMD card.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore]
    async fn e2e_the_graphics_card_decodes_and_draws_the_same_picture_in_stronger_colours() {
        let (_folder, video) = video_file("testsrc2=size=1280x720:rate=30:duration=20,hue=s=0.4");
        let on_card = previews();
        assert!(on_card.card.is_some(), "there is no Intel or AMD card");
        let in_memory = Previews { card: None, ..previews() };
        let mut pictures = Vec::new();
        for (previews, on_card) in [(&on_card, true), (&in_memory, false)] {
            let options = vec![("ao", "null".into()), ("pause", "yes".into())];
            let player = previews.start(video.clone(), options, vec![]).unwrap();
            // Not the shape of the video, so there are bars.
            player.set_size(640, 480);
            let decoder = Mutex::new(String::new());
            let shown = Mutex::new(None);
            wait(&*player, "a picture", |picture, status| {
                *decoder.lock().unwrap() = status.decoder.clone();
                let mut shown = shown.lock().unwrap();
                if let Some(picture) = picture.as_ref().filter(|picture| picture.width == 640) {
                    *shown = Some(picture.clone());
                }
                shown.is_some() && !status.decoder.is_empty()
            })
            .await;
            pictures.push(shown.into_inner().unwrap().unwrap());
            assert_eq!(*decoder.lock().unwrap() == "vaapi", on_card, "{decoder:?}");
            player.set_paused(false);
            wait(&*player, "it plays", |_, status| status.time > 0.5).await;
        }
        assert!(on_card.close() | in_memory.close());
        let [card, memory] = pictures.try_into().unwrap();
        assert!(card.pixels.chunks_exact(4).all(|pixel| pixel[3] == 255));
        assert_eq!(card.pixels[..3], [0, 0, 0], "the bar at the top");
        // How far the colours are from grey.
        let colourful = |picture: &Picture| {
            let spread = |pixel: &[u8]| (pixel[..3].iter().max().unwrap() - pixel[..3].iter().min().unwrap()) as u64;
            picture.pixels.chunks_exact(4).map(spread).sum::<u64>() as f64
        };
        let more = colourful(&card) / colourful(&memory);
        let apart = card.pixels.iter().zip(&memory.pixels).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>();
        let apart = apart as f64 / card.pixels.len() as f64;
        println!("{more} times as colourful, {apart} apart");
        assert!(more > 1.05, "the card's colours aren't stronger: {more}");
        // Still the same picture, the right way up and with the right colours.
        assert!(apart < 25., "{apart}");
    }

    /// The generated video can't be decoded by a card.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore]
    async fn e2e_other_decoders_keep_the_normal_colours() {
        let on_card = previews();
        assert!(on_card.card.is_some(), "there is no Intel or AMD card");
        let in_memory = Previews { card: None, ..previews() };
        let mut pictures = Vec::new();
        for previews in [&on_card, &in_memory] {
            let options = vec![("ao", "null".into()), ("pause", "yes".into())];
            let url = "av://lavfi:color=c=0xB05040:size=320x240:duration=9,format=yuv420p".into();
            let player = previews.start(url, options, vec![]).unwrap();
            wait(&*player, "a picture", |picture, _| picture.is_some()).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            player.set_size(320, 240);
            let sized = |picture: &Option<Picture>, _: &Status| picture.as_ref().is_some_and(|p| p.width == 320);
            pictures.push(wait(&*player, "the picture once more", sized).await.unwrap());
        }
        assert!(on_card.close() | in_memory.close());
        let middle = |picture: &Picture| picture.pixels[320 * 4 * 120 + 160 * 4..][..3].to_vec();
        let (card, memory) = (middle(&pictures[0]), middle(&pictures[1]));
        assert!(card.iter().zip(&memory).all(|(a, b)| a.abs_diff(*b) < 6), "{card:?} {memory:?}");
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_a_card_that_cannot_be_used_is_no_problem() {
        let previews = Previews { card: Some("/dev/dri/nothing".into()), ..previews() };
        let player = test_video(&previews, 20);
        wait(&*player, "a picture", |picture, _| picture.is_some()).await;
        previews.close();
    }
}
