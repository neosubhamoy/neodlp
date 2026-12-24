//! The player: mpv's library, loaded when it is first needed. Its software renderer draws into
//! memory, on a thread of its own.
//!
//! Rules learned the hard way:
//! - The library is never unloaded.
//! - Before the app ends, every player's thread must have ended ([`Previews::close`]), or it crashes.

use super::player::{Feed, Picture, Player, PreviewError};
use super::source::Source;
use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::ptr;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// The size of the pictures. Videos of another shape get black bars.
const WIDTH: u32 = 854;
const HEIGHT: u32 = 480;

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

// From mpv/client.h and mpv/render.h.
const EVENT_NONE: c_int = 0;
const EVENT_SHUTDOWN: c_int = 1;
const EVENT_LOG: c_int = 2;
const EVENT_END_FILE: c_int = 7;
const EVENT_PROPERTY: c_int = 22;
const END_FILE_ERROR: c_int = 4;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const PARAM_END: c_int = 0;
const PARAM_API: c_int = 1;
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
    /// `None` once the app is closing.
    running: Arc<Mutex<Option<Running>>>,
}

impl Previews {
    /// `libraries` is where mpv's may be, best first.
    pub fn new(libraries: Vec<PathBuf>) -> Self {
        Self { libraries: libraries.into(), running: Arc::new(Mutex::new(Some(Vec::new()))) }
    }

    /// Starts playing. Problems with the stream itself are reported through the feed.
    pub fn open(&self, source: &Source, proxy: Option<&str>) -> Result<Box<dyn Player>, PreviewError> {
        let mut lists = Vec::new();
        for (name, value) in &source.headers {
            lists.push(("http-header-fields", format!("{name}: {value}")));
        }
        if let Some(audio) = &source.audio {
            lists.push(("audio-files", audio.clone()));
        }
        let options = proxy.map(|proxy| ("http-proxy", proxy.to_owned()));
        self.start(source.video.clone(), options.into_iter().collect(), lists)
    }

    /// `lists` are options with several values, each given as it is.
    fn start(
        &self,
        url: String,
        options: Vec<(&'static str, String)>,
        lists: Vec<(&'static str, String)>,
    ) -> Result<Box<dyn Player>, PreviewError> {
        let mut running = self.running.lock().unwrap();
        let running = running.as_mut().ok_or_else(|| "The app is closing".to_string())?;
        let mpv = Mpv::load(&self.libraries).map_err(PreviewError::NoLibrary)?;
        let feed = Arc::new(Feed::default());
        feed.update(|status| status.loading = true);
        let (messages, inbox) = channel();
        let player = MpvPlayer { feed: feed.clone(), messages: messages.clone() };
        let waker = messages.clone();
        let play = move || {
            let result = Session::new(mpv, waker).and_then(|mut session| {
                session.open(&url, &options, &lists)?;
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
        running.retain(|(_, thread)| !thread.is_finished());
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
        Ok(Self { mpv, handle, renderer: ptr::null_mut(), waker })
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

    fn open(&mut self, url: &str, options: &[(&str, String)], lists: &[(&str, String)]) -> Result<(), String> {
        let fixed = [
            ("vo", "libmpv"),
            // The address comes from yt-dlp already.
            ("ytdl", "no"),
            // It would only save little for such small videos, and graphics drivers can crash.
            ("hwdec", "no"),
            ("keep-open", "yes"),
            ("audio-client-name", "NeoDLP"),
            ("audio-fallback-to-null", "yes"),
            ("demuxer-max-bytes", "32MiB"),
            ("demuxer-max-back-bytes", "16MiB"),
            ("network-timeout", "20"),
            ("sub", "no"),
        ];
        for (name, value) in fixed {
            self.set(name, value)?;
        }
        for (name, value) in options {
            self.set(name, value)?;
        }
        // Safety: the handle is valid and strings are constant. The callback's context lives as
        // long as the handle.
        unsafe {
            self.mpv.check((self.mpv.initialize)(self.handle), "mpv could not be started")?;
            (self.mpv.request_log_messages)(self.handle, c"warn".as_ptr());
            for (name, format) in [
                (c"time-pos", FORMAT_DOUBLE),
                (c"duration", FORMAT_DOUBLE),
                (c"pause", FORMAT_FLAG),
                (c"paused-for-cache", FORMAT_FLAG),
                (c"seeking", FORMAT_FLAG),
                (c"eof-reached", FORMAT_FLAG),
            ] {
                (self.mpv.observe_property)(self.handle, 0, name.as_ptr(), format);
            }
            (self.mpv.set_wakeup_callback)(self.handle, Some(wake), self.waker.cast());

            let mut params = [
                RenderParam { kind: PARAM_API, data: c"sw".as_ptr() as *mut c_void },
                RenderParam { kind: PARAM_END, data: ptr::null_mut() },
            ];
            let code = (self.mpv.render_context_create)(&mut self.renderer, self.handle, params.as_mut_ptr());
            self.mpv.check(code, "mpv can't draw")?;
            (self.mpv.render_context_set_update_callback)(self.renderer, Some(wake), self.waker.cast());
        }
        for (name, value) in lists {
            // Unlike in an option, commas and colons have no meaning here.
            self.command(&["change-list", name, "append", value], true)?;
        }
        self.command(&["loadfile", url], true)
    }

    fn play(&mut self, inbox: &Receiver<Message>, feed: &Feed) -> Result<(), String> {
        // What keeps it from playing right now.
        let mut waiting = Waiting { opening: true, ..Default::default() };
        while let Ok(first) = inbox.recv() {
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
                    Message::Stop => return Ok(()),
                }
            }
            if !self.handle_events(feed, &mut waiting)? {
                return Ok(());
            }
            // Safety: the renderer is valid.
            if unsafe { (self.mpv.render_context_update)(self.renderer) } & UPDATE_FRAME != 0 {
                feed.show(self.draw()?);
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
                        log::info!("mpv {}: {}", string(line.prefix), string(line.text).trim_end());
                    }
                    EVENT_END_FILE => {
                        let end = &*event.data.cast::<EventEndFile>();
                        if end.reason == END_FILE_ERROR {
                            return Err(self.mpv.describe(end.error));
                        }
                    }
                    EVENT_PROPERTY => {
                        let property = &*event.data.cast::<EventProperty>();
                        let name = string(property.name);
                        match property.format {
                            FORMAT_DOUBLE => {
                                let value = *property.data.cast::<f64>();
                                feed.update(|status| match name.as_str() {
                                    "time-pos" => status.time = value.max(0.),
                                    "duration" => status.duration = value,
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
                                    _ => {}
                                }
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

    fn draw(&self) -> Result<Picture, String> {
        let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
        let mut size = [WIDTH as c_int, HEIGHT as c_int];
        let mut stride = WIDTH as usize * 4;
        let mut params = [
            RenderParam { kind: PARAM_SIZE, data: size.as_mut_ptr().cast() },
            RenderParam { kind: PARAM_FORMAT, data: c"bgr0".as_ptr() as *mut c_void },
            RenderParam { kind: PARAM_STRIDE, data: ptr::from_mut(&mut stride).cast() },
            RenderParam { kind: PARAM_PIXELS, data: pixels.as_mut_ptr().cast() },
            RenderParam { kind: PARAM_END, data: ptr::null_mut() },
        ];
        // Safety: the buffer has room for `HEIGHT` lines of `stride` bytes.
        let code = unsafe { (self.mpv.render_context_render)(self.renderer, params.as_mut_ptr()) };
        self.mpv.check(code, "mpv can't draw")?;
        // mpv leaves the fourth byte undefined.
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Ok(Picture { width: WIDTH, height: HEIGHT, pixels })
    }
}

#[derive(Default)]
struct Waiting {
    opening: bool,
    for_data: bool,
    seeking: bool,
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
    fn a_missing_library_is_an_error() {
        let error = Mpv::load(&["/nowhere/libmpv.so".into()]).err();
        // Another test may have loaded it already.
        assert!(error.is_none_or(|e| e.starts_with("mpv could not be loaded: ")));
    }

    fn previews() -> Previews {
        Previews::new(mpv_libraries(Path::new("/nowhere")))
    }

    /// Generated by mpv, so no file or network is needed.
    fn test_video(previews: &Previews, seconds: u32) -> Box<dyn Player> {
        let url = format!("av://lavfi:testsrc=size=320x240:rate=30:duration={seconds}");
        previews.start(url, vec![("ao", "null".into())], vec![]).unwrap()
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
        player.set_paused(false);
        wait(&*player, "it goes on", |_, status| status.time > 30.2 && !status.paused).await;
        assert!(previews.close(), "it was still playing");
        assert!(!previews.close(), "nothing is left");
        player.seek(1.);
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_the_end_can_be_left_again() {
        let player = test_video(&previews(), 1);
        wait(&*player, "it ends", |_, status| status.ended).await;
        player.seek(0.);
        wait(&*player, "it starts over", |_, status| !status.ended && status.time < 0.9).await;
    }

    #[tokio::test]
    #[ignore]
    async fn e2e_a_broken_stream_is_reported() {
        let source = Source { video: "http://127.0.0.1:9/x,y:z".into(), audio: None, headers: vec![("A".into(), "b, c: d".into())] };
        let player = previews().open(&source, None).unwrap();
        wait(&*player, "an error", |_, status| status.error.is_some() && !status.loading).await;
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
}
