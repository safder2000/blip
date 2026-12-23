//! macOS: a transparent, borderless window whose content view shows the pet as a CGImage on its
//! layer. Clicks on see-through pixels are let through by toggling "ignores mouse events" depending
//! on what is under the cursor. Coordinates are physical pixels like winit's (points x backing scale).
//!
//! Not run on a real Mac yet: built and smoke-tested by CI only.

use blip_pet::body::Rect;
use core_graphics::base::{kCGBitmapByteOrder32Little, kCGImageAlphaPremultipliedFirst, kCGRenderingIntentDefault};
use core_graphics::color_space::CGColorSpace;
use core_graphics::data_provider::CGDataProvider;
use core_graphics::image::CGImage;
use foreign_types::ForeignType;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::msg_send;
use objc2_app_kit::{NSEvent, NSScreen, NSView};
use objc2_foundation::{MainThreadMarker, NSString};
use std::sync::Arc;

pub struct Surface {
    view: Retained<NSView>,
    window: Arc<winit::window::Window>,
    scale: f64,
    passthrough: bool,
    pub no_activate: bool,
    /// what's on screen: (x, y, w, h, scale), and when its place was last set
    last: Option<(i32, i32, i32, i32, f64)>,
    placed: std::time::Instant,
    /// the picture `present_cells` showed last
    #[allow(dead_code)] // (only games use it, not Blip)
    cells: Vec<u32>,
}

impl Surface {
    pub fn new(window: &Arc<winit::window::Window>) -> Surface {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let view = match window.window_handle().expect("window handle").as_raw() {
            RawWindowHandle::AppKit(h) => unsafe { Retained::retain(h.ns_view.as_ptr() as *mut NSView).expect("view") },
            _ => unreachable!("not an AppKit window"),
        };
        unsafe {
            view.setWantsLayer(true);
            let ns_window: *mut AnyObject = msg_send![&*view, window];
            if !ns_window.is_null() {
                let _: () = msg_send![ns_window, setHasShadow: false];
            }
        }
        Surface { view, window: window.clone(), scale: window.scale_factor(), passthrough: false, no_activate: false, last: None, placed: std::time::Instant::now(), cells: vec![] }
    }

    /// Make it visible (Blip is an accessory app, so this never activates it).
    pub fn show(&mut self, window: &winit::window::Window) -> bool {
        window.set_visible(true);
        true
    }

    pub fn hide(&mut self, window: &winit::window::Window) {
        window.set_visible(false);
    }

    /// The picture stays the same, w x h: just move the window if it should be elsewhere. False if
    /// the picture has to be sent again (never shown yet, or now on a screen with another scale).
    pub fn place(&mut self, w: i32, h: i32, x: i32, y: i32) -> bool {
        let scale = self.window.scale_factor();
        let Some(last) = self.last.as_mut() else { return false };
        if (last.2, last.3, last.4) != (w, h, scale) {
            return false;
        }
        // set again every couple of seconds anyway: macOS moves windows itself when screens change
        if (last.0, last.1) != (x, y) || self.placed.elapsed().as_secs() >= 2 {
            (last.0, last.1) = (x, y);
            self.placed = std::time::Instant::now();
            self.window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        }
        true
    }

    /// Show `pixels` (premultiplied 0xAARRGGBB, w x h physical) with the top-left at (x, y) physical.
    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, x: i32, y: i32) {
        self.put(pixels, w, h, 1, x, y);
    }

    /// Show a small picture big: w x h `cells` (rows `stride` apart), each p x p physical pixels.
    /// macOS blows it up. Nothing's sent when it's still the same.
    #[allow(dead_code)] // (only games use it, not Blip)
    #[allow(clippy::too_many_arguments)]
    pub fn present_cells(&mut self, cells: &[u32], stride: i32, w: i32, h: i32, p: i32, x: i32, y: i32) {
        let (w1, stride) = (w as usize, stride as usize);
        let same = self.cells.len() == w1 * h as usize && self.cells.chunks_exact(w1).enumerate().all(|(y, old)| *old == cells[y * stride..y * stride + w1]);
        if same && self.place(w * p, h * p, x, y) {
            return;
        }
        let mut now = std::mem::take(&mut self.cells);
        now.clear();
        for y in 0..h as usize {
            now.extend_from_slice(&cells[y * stride..y * stride + w1]);
        }
        self.put(&now, w, h, p, x, y);
        self.cells = now;
    }

    fn put(&mut self, pixels: &[u32], w: i32, h: i32, p: i32, x: i32, y: i32) {
        self.scale = self.window.scale_factor();
        self.last = Some((x, y, w * p, h * p, self.scale));
        self.placed = std::time::Instant::now();
        let _ = self.window.request_inner_size(winit::dpi::PhysicalSize::new((w * p) as u32, (h * p) as u32));
        self.window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        let bytes: Vec<u8> = pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
        let provider = CGDataProvider::from_buffer(Arc::new(bytes));
        let image = CGImage::new(
            w as usize,
            h as usize,
            8,
            32,
            w as usize * 4,
            &CGColorSpace::create_device_rgb(),
            kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst,
            &provider,
            false,
            kCGRenderingIntentDefault,
        );
        unsafe {
            let layer: *mut AnyObject = msg_send![&*self.view, layer];
            if !layer.is_null() {
                if p > 1 {
                    // the layer stretches the picture over the window: keep its pixels square
                    let nearest = NSString::from_str("nearest"); // kCAFilterNearest
                    let _: () = msg_send![layer, setMagnificationFilter: &*nearest];
                }
                let contents = image.as_ptr() as *mut AnyObject;
                let _: () = msg_send![layer, setContents: contents];
                let _: () = msg_send![layer, setContentsScale: self.scale];
            }
        }
    }

    /// Let clicks through when the cursor is over a see-through part of the window.
    pub fn set_click_through_at_cursor(&mut self, over_pet: bool) {
        let want = !over_pet;
        if want != self.passthrough {
            self.passthrough = want;
            let _ = self.window.set_cursor_hittest(over_pet);
        }
    }
}

/// One of the screens: all of it, the part without the menu bar and the Dock, and its scale.
#[allow(dead_code)] // (only games use it, not Blip)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub full: Rect,
    pub work: Rect,
    pub scale: f64,
}

/// Every screen there is. (Screens with different scales don't line up in physical pixels: a game
/// then takes them as not touching.)
#[allow(dead_code)] // (only games use it, not Blip)
pub fn screens() -> Vec<Screen> {
    let Some(mtm) = MainThreadMarker::new() else { return vec![] };
    let list = NSScreen::screens(mtm);
    let main_h = unsafe { list.firstObject() }.map(|s| s.frame().size.height).unwrap_or(900.0);
    list.iter()
        .map(|s| {
            let scale = s.backingScaleFactor();
            let rect = |f: objc2_foundation::NSRect| Rect {
                left: f.origin.x * scale,
                top: (main_h - f.origin.y - f.size.height) * scale,
                right: (f.origin.x + f.size.width) * scale,
                bottom: (main_h - f.origin.y) * scale,
            };
            Screen { full: rect(s.frame()), work: rect(s.visibleFrame()), scale }
        })
        .collect()
}

fn areas() -> Vec<(f64, Rect, f64)> {
    // (backing scale, visible frame in top-left physical coords, main screen height)
    let Some(mtm) = MainThreadMarker::new() else { return vec![] };
    let list = NSScreen::screens(mtm);
    let main_h = unsafe { list.firstObject() }.map(|s| s.frame().size.height).unwrap_or(900.0);
    list.iter()
        .map(|s| {
            let scale = s.backingScaleFactor();
            let v = s.visibleFrame();
            let top = main_h - (v.origin.y + v.size.height);
            (
                scale,
                Rect {
                    left: v.origin.x * scale,
                    top: top * scale,
                    right: (v.origin.x + v.size.width) * scale,
                    bottom: (top + v.size.height) * scale,
                },
                main_h,
            )
        })
        .collect()
}

pub fn work_area_at(x: f64, y: f64) -> (Rect, f64) {
    let mut best: Option<(f64, Rect, f64)> = None;
    for (scale, r, _) in areas() {
        let d = (if x < r.left { r.left - x } else if x > r.right { x - r.right } else { 0.0 })
            + (if y < r.top { r.top - y } else if y > r.bottom { y - r.bottom } else { 0.0 });
        if best.map_or(true, |b| d < b.0) {
            best = Some((d, r, scale));
        }
    }
    best.map(|(_, r, s)| (r, s)).unwrap_or((Rect { left: 0.0, top: 25.0, right: 1440.0, bottom: 900.0 }, 1.0))
}

pub fn cursor() -> (f64, f64) {
    let p = unsafe { NSEvent::mouseLocation() };
    let list = areas();
    let (scale, main_h) = list.first().map(|(s, _, h)| (*s, *h)).unwrap_or((1.0, 900.0));
    (p.x * scale, (main_h - p.y) * scale)
}

pub fn left_button_down() -> bool {
    unsafe { NSEvent::pressedMouseButtons() & 1 != 0 }
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
}

/// Seconds since the last keyboard or mouse input anywhere (to tell whether someone is at the Mac).
pub fn idle_secs() -> f64 {
    // combined session state, any input event
    unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) }
}

/// A fullscreen app or presentation is in front. Not detected on the Mac yet.
pub fn fullscreen_busy() -> bool {
    false
}

/// Any mouse button held right now, anywhere on screen (to close the menu on an outside click).
pub fn any_button_down() -> bool {
    unsafe { NSEvent::pressedMouseButtons() != 0 }
}

/// Press a media key ("prev", "play" or "next") for whatever is playing music: the same
/// system-defined events the keyboard's media keys send.
pub fn media_key(which: &str) {
    use objc2_foundation::NSPoint;
    extern "C" {
        fn sel_registerName(name: *const std::os::raw::c_char) -> *const std::ffi::c_void;
        fn objc_msgSend();
        fn CGEventPost(tap: u32, event: *mut std::ffi::c_void);
    }
    // NX_KEYTYPE_PLAY / NEXT / PREVIOUS
    let key: isize = match which {
        "next" => 17,
        "prev" => 18,
        _ => 16,
    };
    for down in [true, false] {
        let state: isize = if down { 0xa } else { 0xb };
        let data1 = (key << 16) | (state << 8);
        unsafe {
            let ev: *mut AnyObject = msg_send![
                objc2::class!(NSEvent),
                otherEventWithType: 14usize,
                location: NSPoint::new(0.0, 0.0),
                modifierFlags: (state << 8) as usize,
                timestamp: 0.0f64,
                windowNumber: 0isize,
                context: std::ptr::null_mut::<AnyObject>(),
                subtype: 8i16,
                data1: data1,
                data2: -1isize
            ];
            if ev.is_null() {
                continue;
            }
            let send: unsafe extern "C" fn(*mut AnyObject, *const std::ffi::c_void) -> *mut std::ffi::c_void = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let cg = send(ev, sel_registerName(c"CGEvent".as_ptr()));
            if !cg.is_null() {
                CGEventPost(0, cg);
            }
        }
    }
}

pub fn data_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
        .join("Library/Application Support/Blip")
}

/// macOS set to dark mode.
pub fn system_dark() -> bool {
    std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("dark"))
        .unwrap_or(true)
}

/// The login name, as a default display name.
pub fn user_name() -> String {
    std::env::var("USER").unwrap_or_default()
}

fn agent_path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
        .join("Library/LaunchAgents/com.safder2000.blip.plist")
}

/// The Blip.app this binary runs from, if any.
pub fn app_bundle() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().map_or(false, |e| e == "app")).map(|p| p.to_path_buf())
}

/// "Open at login" is on.
pub fn startup_enabled() -> bool {
    agent_path().exists()
}

pub fn set_startup(on: bool) {
    let path = agent_path();
    if !on {
        let _ = std::fs::remove_file(path);
        return;
    }
    let args: Vec<String> = match app_bundle() {
        Some(b) => vec!["/usr/bin/open".into(), b.display().to_string()],
        None => vec![std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()],
    };
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let items: String = args.iter().map(|a| format!("<string>{}</string>", esc(a))).collect();
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\
         <key>Label</key><string>com.safder2000.blip</string><key>ProgramArguments</key><array>{items}</array>\
         <key>RunAtLoad</key><true/></dict></plist>\n"
    );
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, plist);
}

/// The signed-in person's display name, or "".
pub fn full_name() -> String {
    std::process::Command::new("id")
        .arg("-F")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn open_path(path: &std::path::Path) {
    let _ = std::process::Command::new("open").arg(path).spawn();
}

/// Show or hide Blip's Dock icon (and app menu) while running.
pub fn show_in_dock(show: bool) {
    unsafe {
        let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
        if !app.is_null() {
            let policy: isize = if show { 0 } else { 1 }; // Regular / Accessory
            let _: bool = msg_send![app, setActivationPolicy: policy];
            if show {
                let _: () = msg_send![app, activateIgnoringOtherApps: true];
            }
        }
    }
}


/// False if another Blip already runs (flock on the same file as the Python version).
pub fn single_instance(name: &str) -> bool {
    static LOCK: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let Ok(f) = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(dir.join(format!("{name}.lock"))) else {
        return true;
    };
    if f.try_lock().is_err() {
        return false;
    }
    let _ = LOCK.set(f);
    true
}

/// Put a window in front of other apps (an accessory app has to activate itself first).
pub fn bring_to_front(window: &winit::window::Window) {
    unsafe {
        let app: *mut AnyObject = msg_send![objc2::class!(NSApplication), sharedApplication];
        if !app.is_null() {
            let _: () = msg_send![app, activateIgnoringOtherApps: true];
        }
    }
    window.focus_window();
}
