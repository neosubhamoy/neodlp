//! Drawing a preview on an Intel or AMD graphics card, for Linux. The card decodes the video, makes
//! it as small as the player and converts its colours. Only the finished picture is copied to
//! memory, which is far less work than copying every picture in the size of the video. NVIDIA's cards
//! are left asleep where there is another one: they need the copy anyway.

use libloading::Library;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::fs::File;
use std::mem::{transmute_copy, ManuallyDrop};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;

const INTEL: &str = "0x8086";
const AMD: &str = "0x1002";

/// The card to draw on, as `/dev/dri/renderD…`. `cards` is `/sys/class/drm`. If there are several,
/// it is the one the computer starts with, which is the built-in one in laptops.
pub fn render_node(cards: &Path) -> Option<PathBuf> {
    let read = |file: PathBuf| std::fs::read_to_string(file).unwrap_or_default().trim().to_owned();
    let nodes = std::fs::read_dir(cards).ok()?.flatten().filter(|entry| {
        let vendor = read(entry.path().join("device/vendor"));
        entry.file_name().as_bytes().starts_with(b"renderD") && [INTEL, AMD].contains(&vendor.as_str())
    });
    let best = nodes.min_by_key(|entry| (read(entry.path().join("device/boot_vga")) != "1", entry.file_name()))?;
    Some(Path::new("/dev/dri").join(best.file_name()))
}

type Display = *mut c_void;
type Context = *mut c_void;
type GetAddress = unsafe extern "C" fn(*const c_char) -> *mut c_void;

// From EGL/egl.h, EGL/eglext.h and GL/gl.h.
const EGL_NONE: c_int = 0x3038;
const EGL_OPENGL_API: c_uint = 0x30A2;
const EGL_PLATFORM_GBM: c_uint = 0x31D7;
const GL_BGRA: c_uint = 0x80E1;
const GL_COLOR_ATTACHMENT0: c_uint = 0x8CE0;
const GL_FRAMEBUFFER: c_uint = 0x8D40;
const GL_FRAMEBUFFER_COMPLETE: c_uint = 0x8CD5;
const GL_RENDERBUFFER: c_uint = 0x8D41;
const GL_RGBA8: c_uint = 0x8058;
const GL_UNSIGNED_BYTE: c_uint = 0x1401;

macro_rules! functions {
    ($($field:ident = $name:literal: fn($($arg:ty),*) $(-> $result:ty)?;)*) => {
        struct Functions {
            $($field: unsafe extern "C" fn($($arg),*) $(-> $result)?,)*
        }

        impl Functions {
            /// Safety: `address` is `eglGetProcAddress`.
            unsafe fn load(address: GetAddress) -> Result<Self, String> {
                Ok(Self { $($field: {
                    let found = address($name.as_ptr());
                    if found.is_null() {
                        return Err(format!("{} is missing", $name.to_string_lossy()));
                    }
                    // The types are those of the headers.
                    transmute_copy(&found)
                },)* })
            }
        }
    };
}

functions! {
    get_platform_display = c"eglGetPlatformDisplayEXT": fn(c_uint, *mut c_void, *const c_int) -> Display;
    initialize = c"eglInitialize": fn(Display, *mut c_int, *mut c_int) -> c_uint;
    terminate = c"eglTerminate": fn(Display) -> c_uint;
    bind_api = c"eglBindAPI": fn(c_uint) -> c_uint;
    create_context = c"eglCreateContext": fn(Display, *mut c_void, Context, *const c_int) -> Context;
    make_current = c"eglMakeCurrent": fn(Display, *mut c_void, *mut c_void, Context) -> c_uint;
    destroy_context = c"eglDestroyContext": fn(Display, Context) -> c_uint;
    release_thread = c"eglReleaseThread": fn() -> c_uint;
    gen_framebuffers = c"glGenFramebuffers": fn(c_int, *mut c_uint);
    bind_framebuffer = c"glBindFramebuffer": fn(c_uint, c_uint);
    check_framebuffer = c"glCheckFramebufferStatus": fn(c_uint) -> c_uint;
    attach = c"glFramebufferRenderbuffer": fn(c_uint, c_uint, c_uint, c_uint);
    gen_renderbuffers = c"glGenRenderbuffers": fn(c_int, *mut c_uint);
    bind_renderbuffer = c"glBindRenderbuffer": fn(c_uint, c_uint);
    renderbuffer_storage = c"glRenderbufferStorage": fn(c_uint, c_uint, c_int, c_int);
    read_pixels = c"glReadPixels": fn(c_int, c_int, c_int, c_int, c_uint, c_uint, *mut c_void);
}

/// A place to draw on a graphics card that isn't on the screen. It belongs to the thread that made
/// it, and is freed after everything that draws there.
pub struct Gpu {
    gl: Functions,
    address: GetAddress,
    /// `device` uses it until it is destroyed.
    _own_card: File,
    device: *mut c_void,
    destroy_device: unsafe extern "C" fn(*mut c_void),
    display: Display,
    context: Context,
    framebuffer: c_uint,
    size: (u32, u32),
    /// The card itself, through which mpv decodes.
    pub card: File,
}

impl Gpu {
    pub fn new(node: &Path) -> Result<Self, String> {
        // One for drawing and one for decoding: they would mix up each other's pictures in the same.
        let open = || File::options().read(true).write(true).open(node).map_err(|e| e.to_string());
        let (own_card, card) = (open()?, open()?);
        // Safety: the types are those of the headers, and every pointer lives until its call
        // returns. The libraries are never unloaded, as drivers don't expect that.
        unsafe {
            let load = |name| Library::new(name).map(ManuallyDrop::new).map_err(|e| e.to_string());
            let (egl, gbm) = (load("libEGL.so.1")?, load("libgbm.so.1")?);
            let address: GetAddress = *egl.get(b"eglGetProcAddress").map_err(|e| e.to_string())?;
            let gl = Functions::load(address)?;
            let create_device: unsafe extern "C" fn(c_int) -> *mut c_void =
                *gbm.get(b"gbm_create_device").map_err(|e| e.to_string())?;
            let destroy_device = *gbm.get(b"gbm_device_destroy").map_err(|e| e.to_string())?;

            // Not by asking OpenGL for all cards, as that wakes NVIDIA's.
            let device = create_device(own_card.as_raw_fd());
            if device.is_null() {
                return Err("the card can't be opened".into());
            }
            let display = (gl.get_platform_display)(EGL_PLATFORM_GBM, device, ptr::null());
            // From here on, dropping it frees what there is.
            let context = ptr::null_mut();
            let mut gpu = Self {
                gl,
                address,
                _own_card: own_card,
                device,
                destroy_device,
                display,
                context,
                framebuffer: 0,
                size: (0, 0),
                card,
            };
            if display.is_null() || (gpu.gl.initialize)(display, ptr::null_mut(), ptr::null_mut()) == 0 {
                return Err("the card has no OpenGL driver".into());
            }
            (gpu.gl.bind_api)(EGL_OPENGL_API);
            gpu.context = (gpu.gl.create_context)(display, ptr::null_mut(), ptr::null_mut(), [EGL_NONE].as_ptr());
            if gpu.context.is_null() {
                return Err("the card has no OpenGL".into());
            }
            if (gpu.gl.make_current)(display, ptr::null_mut(), ptr::null_mut(), gpu.context) == 0 {
                return Err("the card can't draw without a window".into());
            }
            let mut renderbuffer = 0;
            (gpu.gl.gen_framebuffers)(1, &mut gpu.framebuffer);
            (gpu.gl.gen_renderbuffers)(1, &mut renderbuffer);
            // Nothing else uses one, so it stays bound.
            (gpu.gl.bind_renderbuffer)(GL_RENDERBUFFER, renderbuffer);
            (gpu.gl.bind_framebuffer)(GL_FRAMEBUFFER, gpu.framebuffer);
            (gpu.gl.attach)(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, renderbuffer);
            Ok(gpu)
        }
    }

    /// Where mpv finds OpenGL's functions.
    ///
    /// Safety: `context` is a [`Gpu`] and `name` ends with a zero byte.
    pub unsafe extern "C" fn function(context: *mut c_void, name: *const c_char) -> *mut c_void {
        ((*context.cast::<Self>()).address)(name)
    }

    /// The framebuffer to draw to, in this size.
    pub fn framebuffer(&mut self, (width, height): (u32, u32)) -> Result<c_int, String> {
        if self.size != (width, height) {
            // Safety: the context is current on this thread.
            let complete = unsafe {
                (self.gl.renderbuffer_storage)(GL_RENDERBUFFER, GL_RGBA8, width as c_int, height as c_int);
                (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, self.framebuffer);
                (self.gl.check_framebuffer)(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE
            };
            if !complete {
                return Err(format!("the card can't draw {width}x{height}"));
            }
            self.size = (width, height);
        }
        Ok(self.framebuffer as c_int)
    }

    /// Copies what was drawn, as blue, green, red and alpha.
    pub fn read(&self, pixels: &mut [u8]) {
        let (width, height) = self.size;
        assert_eq!(pixels.len(), width as usize * height as usize * 4);
        // Safety: the buffer has room for all of it, and the context is current on this thread.
        unsafe {
            (self.gl.bind_framebuffer)(GL_FRAMEBUFFER, self.framebuffer);
            let to = pixels.as_mut_ptr().cast();
            (self.gl.read_pixels)(0, 0, width as c_int, height as c_int, GL_BGRA, GL_UNSIGNED_BYTE, to);
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // Safety: nothing uses them any more. What was made in the context goes with it.
        unsafe {
            if !self.display.is_null() {
                (self.gl.make_current)(self.display, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
                if !self.context.is_null() {
                    (self.gl.destroy_context)(self.display, self.context);
                }
                (self.gl.terminate)(self.display);
                (self.gl.release_thread)();
            }
            (self.destroy_device)(self.device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each card is its name, its manufacturer and whether the computer starts with it.
    fn found(cards: &[(&str, &str, &str)]) -> Option<String> {
        let folder = tempfile::tempdir().unwrap();
        for (name, vendor, first) in cards {
            let device = folder.path().join(name).join("device");
            std::fs::create_dir_all(&device).unwrap();
            std::fs::write(device.join("vendor"), format!("{vendor}\n")).unwrap();
            if !first.is_empty() {
                std::fs::write(device.join("boot_vga"), format!("{first}\n")).unwrap();
            }
        }
        render_node(folder.path()).map(|node| node.to_string_lossy().into_owned())
    }

    #[test]
    fn intel_and_amd_are_used_and_nvidia_is_not() {
        const NVIDIA: &str = "0x10de";
        assert_eq!(found(&[]), None);
        assert_eq!(found(&[("renderD128", NVIDIA, "1")]), None);
        // As screens have entries of their own.
        assert_eq!(found(&[("card1", INTEL, "1")]), None);
        for vendor in [INTEL, AMD] {
            assert_eq!(found(&[("renderD128", vendor, "")]).unwrap(), "/dev/dri/renderD128");
            let both = [("renderD128", NVIDIA, "1"), ("renderD129", vendor, "0")];
            assert_eq!(found(&both).unwrap(), "/dev/dri/renderD129");
        }
        assert_eq!(render_node(Path::new("/nowhere")), None);
    }

    #[test]
    fn the_card_the_computer_starts_with_comes_first() {
        let cards = [("renderD129", INTEL, "0"), ("renderD128", AMD, "0"), ("renderD130", INTEL, "1")];
        assert_eq!(found(&cards).unwrap(), "/dev/dri/renderD130");
        assert_eq!(found(&cards[..2]).unwrap(), "/dev/dri/renderD128");
    }
}
