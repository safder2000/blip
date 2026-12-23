//! Windows: the pet is a layered window. UpdateLayeredWindow gives it real per-pixel transparency,
//! and Windows itself sends clicks on see-through pixels to whatever is behind the pet.
//! Coordinates are physical pixels (winit makes the process per-monitor DPI aware).

use std::ptr::null_mut;

use blip_pet::body::Rect;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, MonitorFromPoint, ReleaseDC,
    SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    GetMonitorInfoW, HBITMAP, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, UpdateLayeredWindow, UpdateLayeredWindowIndirect, GWL_EXSTYLE, SW_HIDE, SW_SHOWNOACTIVATE,
    ULW_ALPHA, UPDATELAYEREDWINDOWINFO, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

pub struct Surface {
    hwnd: HWND,
    pub failures: u64,
    /// never take focus (the pet, poops, cards): clicking them leaves your app active
    pub no_activate: bool,
    /// what was last handed to Windows: (x, y, w, h, hash of the pixels)
    last: Option<(i32, i32, i32, i32, u64)>,
    /// where the window is (moved with SetWindowPos, not UpdateLayeredWindow)
    at: Option<(i32, i32)>,
    /// the picture kept between frames, for `present_cells`
    #[allow(dead_code)] // (only games use it, not Blip)
    cells: Option<Cells>,
}

const BLEND: BLENDFUNCTION = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };

/// A w x h bitmap for a window's picture, top row first; its pixels are at the pointer.
unsafe fn bitmap(dc: HDC, w: i32, h: i32) -> (HBITMAP, *mut u32) {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h, // top-down rows
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    let mut bits: *mut core::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    (bmp, bits as *mut u32)
}

/// A small picture shown big (every pixel p x p), kept between frames so that only the part that
/// changed is blown up and sent to the screen.
#[allow(dead_code)] // (only games use it, not Blip)
struct Cells {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
    p: i32,
    last: Vec<u32>,
}

#[allow(dead_code)] // (only games use it, not Blip)
impl Cells {
    fn new(w: i32, h: i32, p: i32) -> Option<Cells> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let (bmp, bits) = bitmap(dc, w * p, h * p);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Cells { dc, bmp, old, bits, w, h, p, last: vec![0; (w * h) as usize] })
        }
    }

    /// Bring the big picture up to date with `cells` (rows `stride` apart). The parts that changed,
    /// in screen pixels: a few rectangles, so that two small things far apart stay cheap.
    fn draw(&mut self, cells: &[u32], stride: usize) -> Vec<RECT> {
        const TILE: usize = 16;
        let (w, p) = (self.w as usize, self.p as usize);
        let wide = w * p;
        // (its pixels: w*p x h*p of them, made in `new`, and nobody else's)
        let bits = unsafe { std::slice::from_raw_parts_mut(self.bits, wide * self.h as usize * p) };
        // changed: x0, x1, y0, y1, in cells
        let mut parts: Vec<[usize; 4]> = vec![];
        for (y, old) in self.last.chunks_exact_mut(w).enumerate() {
            let new = &cells[y * stride..y * stride + w];
            if new == old {
                continue;
            }
            let mut x = 0;
            while x < w {
                let to = (x + TILE).min(w);
                if new[x..to] == old[x..to] {
                    x = to;
                    continue;
                }
                // this one and those after it that changed as well
                let mut end = to;
                while end < w && new[end..(end + TILE).min(w)] != old[end..(end + TILE).min(w)] {
                    end = (end + TILE).min(w);
                }
                old[x..end].copy_from_slice(&new[x..end]);
                let top = y * p * wide;
                for (big, c) in bits[top + x * p..top + end * p].chunks_exact_mut(p).zip(&new[x..end]) {
                    big.fill(*c);
                }
                for i in 1..p {
                    bits.copy_within(top + x * p..top + end * p, top + i * wide + x * p);
                }
                // with what's right above it, or a part of its own
                match parts.iter_mut().find(|r| r[0] < end + TILE && x < r[1] + TILE && r[3] + TILE > y) {
                    Some(r) => *r = [r[0].min(x), r[1].max(end), r[2], y + 1],
                    None => parts.push([x, end, y, y + 1]),
                }
                x = end;
            }
        }
        // (too many little ones cost more than one big one)
        while parts.len() > 6 {
            let b = parts.pop().unwrap_or_default();
            if let Some(a) = parts.last_mut() {
                *a = [a[0].min(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].max(b[3])];
            }
        }
        parts.iter().map(|r| RECT { left: (r[0] * p) as i32, top: (r[2] * p) as i32, right: (r[1] * p) as i32, bottom: (r[3] * p) as i32 }).collect()
    }
}

impl Drop for Cells {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

impl Surface {
    pub fn new(window: &std::sync::Arc<winit::window::Window>) -> Surface {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let hwnd = match window.window_handle().expect("window handle").as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get() as HWND,
            _ => unreachable!("not a Win32 window"),
        };
        let s = Surface { hwnd, failures: 0, no_activate: false, last: None, at: None, cells: None };
        s.ensure_layered();
        s
    }

    /// Layered: per-pixel alpha; tool window: no taskbar button, no Alt-Tab entry.
    /// winit rewrites the window style when it changes visibility and such, dropping these,
    /// so this is checked before every frame (it's one cheap call).
    fn ensure_layered(&self) {
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let mut want = (WS_EX_LAYERED | WS_EX_TOOLWINDOW) as isize;
            if self.no_activate {
                want |= WS_EX_NOACTIVATE as isize;
            }
            if ex & want != want {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex | want);
            }
        }
    }

    /// The picture stays the same, w x h: just move the window if it should be elsewhere. False if
    /// the picture has to be sent again (never shown yet, or Windows resized the window).
    pub fn place(&mut self, w: i32, h: i32, x: i32, y: i32) -> bool {
        self.ensure_layered();
        let Some(last) = self.last.as_mut() else { return false };
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        if (last.2, last.3) != (w, h) || unsafe { GetWindowRect(self.hwnd, &mut rect) } == 0 || rect.right - rect.left != w || rect.bottom - rect.top != h {
            return false;
        }
        if self.at != Some((x, y)) {
            (last.0, last.1) = (x, y);
            self.at = Some((x, y));
            unsafe { SetWindowPos(self.hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE) };
        }
        true
    }

    /// Show `pixels` (premultiplied 0xAARRGGBB, w x h) with the window's top-left at (x, y).
    pub fn present(&mut self, pixels: &[u32], w: i32, h: i32, x: i32, y: i32) {
        self.ensure_layered();
        // Only touch the window when the picture or its place changed. Re-sending the same frame
        // dozens of times a second makes Windows drop real mouse clicks on the window now and then.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for &p in pixels {
            hash = (hash ^ p as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
        // Moving to a screen with a different scale makes Windows resize the window on its own;
        // a layered window then shows its picture cropped or stretched until it's sent again.
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let resized = unsafe { GetWindowRect(self.hwnd, &mut rect) } != 0 && (rect.right - rect.left != w || rect.bottom - rect.top != h);
        if self.last == Some((x, y, w, h, hash)) && !resized {
            return;
        }
        let same_picture = !resized && self.last.map_or(false, |l| (l.2, l.3, l.4) == (w, h, hash));
        let size_changed = self.last.map_or(true, |l| (l.2, l.3) != (w, h)) || resized;
        self.last = Some((x, y, w, h, hash));
        // Move the window the ordinary way. Moving it through UpdateLayeredWindow (as the pet walks)
        // leaves Windows routing real mouse clicks past it until something else takes the
        // foreground - the "pet can't be clicked until I click the taskbar" bug.
        if self.at != Some((x, y)) || size_changed {
            unsafe {
                // the size goes through here too: after a scale change Windows only shows as much of a
                // layered window as its last SetWindowPos size, whatever UpdateLayeredWindow says
                let flags = if size_changed { 0 } else { SWP_NOSIZE };
                SetWindowPos(self.hwnd, null_mut(), x, y, w, h, flags | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE);
            }
            self.at = Some((x, y));
        }
        if same_picture {
            return;
        }
        unsafe {
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            let (bmp, bits) = bitmap(dc, w, h);
            if !bmp.is_null() && !bits.is_null() {
                // u32 0xAARRGGBB is B,G,R,A in memory: exactly what a 32-bit DIB wants
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits, (w * h) as usize);
                let old = SelectObject(dc, bmp);
                let _ = (x, y);
                let size = SIZE { cx: w, cy: h };
                let src = POINT { x: 0, y: 0 };
                if UpdateLayeredWindow(self.hwnd, screen, std::ptr::null(), &size, dc, &src, 0, &BLEND, ULW_ALPHA) == 0 {
                    self.failures += 1;
                }
                if std::env::var_os("BLIP_DEBUG_ULW").is_some() {
                    let mut r: RECT = std::mem::zeroed();
                    GetWindowRect(self.hwnd, &mut r);
                    crate::log(&format!("ULW {w}x{h} at {x},{y} resized={resized} failures={} rect={}x{}", self.failures, r.right - r.left, r.bottom - r.top));
                }
                SelectObject(dc, old);
                DeleteObject(bmp);
            }
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
        }
    }

    /// Show a small picture big: w x h `cells` (colours like `present`, rows `stride` apart), each
    /// p x p pixels. Only what changed since the last time is sent, so a big lively picture stays
    /// cheap.
    #[allow(dead_code)] // (only games use it, not Blip)
    #[allow(clippy::too_many_arguments)]
    pub fn present_cells(&mut self, cells: &[u32], stride: i32, w: i32, h: i32, p: i32, x: i32, y: i32) {
        self.ensure_layered();
        let (bw, bh) = (w * p, h * p);
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        let resized = unsafe { GetWindowRect(self.hwnd, &mut rect) } != 0 && (rect.right - rect.left != bw || rect.bottom - rect.top != bh);
        let new = self.cells.as_ref().map_or(true, |c| (c.w, c.h, c.p) != (w, h, p));
        if new {
            self.cells = Cells::new(w, h, p);
        }
        let Some(c) = &mut self.cells else { return };
        // (moved and sized the ordinary way: see `present`)
        if self.at != Some((x, y)) || new || resized {
            let flags = if new || resized { 0 } else { SWP_NOSIZE };
            unsafe { SetWindowPos(self.hwnd, null_mut(), x, y, bw, bh, flags | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE) };
            self.at = Some((x, y));
        }
        self.last = Some((x, y, bw, bh, 0));
        let mut dirty = c.draw(cells, stride as usize);
        if new || resized {
            dirty = vec![RECT { left: 0, top: 0, right: bw, bottom: bh }];
        }
        let (size, src) = (SIZE { cx: bw, cy: bh }, POINT { x: 0, y: 0 });
        for part in &dirty {
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: std::ptr::null(),
                psize: &size,
                hdcSrc: c.dc,
                pptSrc: &src,
                crKey: 0,
                pblend: &BLEND,
                dwFlags: ULW_ALPHA,
                prcDirty: part,
            };
            if unsafe { UpdateLayeredWindowIndirect(self.hwnd, &info) } == 0 {
                // (sent whole the next time)
                self.failures += 1;
                self.cells = None;
                return;
            }
        }
    }

    /// Make it visible. Windows that never take focus are shown without activating them,
    /// so a card or the pet appearing never steals the keyboard from what you're typing in.
    pub fn show(&mut self, window: &winit::window::Window) -> bool {
        self.ensure_layered();
        if self.no_activate {
            unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            return true;
        }
        window.set_visible(true);
        true
    }

    /// Hide it. Windows shown with `show` above never told winit they're visible, so winit's own
    /// set_visible(false) would do nothing for them: hide the window directly too.
    pub fn hide(&mut self, window: &winit::window::Window) {
        window.set_visible(false);
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// Windows already lets clicks through see-through pixels of a layered window.
    pub fn set_click_through_at_cursor(&mut self, _over_pet: bool) {}
}

/// Usable desktop (without the taskbar) of the screen nearest (x, y), and its scale (1.0 = 100%).
pub fn work_area_at(x: f64, y: f64) -> (Rect, f64) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut rect = Rect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1040.0 };
        if GetMonitorInfoW(mon, &mut mi) != 0 {
            let r = mi.rcWork;
            rect = Rect { left: r.left as f64, top: r.top as f64, right: r.right as f64, bottom: r.bottom as f64 };
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        let scale = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 { dx as f64 / 96.0 } else { 1.0 };
        (rect, scale)
    }
}

/// One of the screens: all of it, the part without the taskbar, and its scale.
#[allow(dead_code)] // (only games use it, not Blip)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub full: Rect,
    pub work: Rect,
    pub scale: f64,
}

/// Every screen there is.
#[allow(dead_code)] // (only games use it, not Blip)
pub fn screens() -> Vec<Screen> {
    use windows_sys::Win32::Foundation::LPARAM;
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HMONITOR};
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, list: LPARAM) -> windows_sys::Win32::Foundation::BOOL {
        let r = *r;
        let full = Rect { left: r.left as f64, top: r.top as f64, right: r.right as f64, bottom: r.bottom as f64 };
        let (work, scale) = work_area_at((full.left + full.right) / 2.0, (full.top + full.bottom) / 2.0);
        (*(list as *mut Vec<Screen>)).push(Screen { full, work, scale });
        1
    }
    let mut list: Vec<Screen> = vec![];
    unsafe { EnumDisplayMonitors(null_mut(), std::ptr::null(), Some(each), &mut list as *mut Vec<Screen> as LPARAM) };
    list
}

/// Mouse position on screen, physical pixels.
pub fn cursor() -> (f64, f64) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x as f64, p.y as f64)
}

pub fn left_button_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
}

/// Seconds since the last keyboard or mouse input anywhere (to tell whether someone is at the PC).
pub fn idle_secs() -> f64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut li) == 0 {
            return 0.0;
        }
        GetTickCount().wrapping_sub(li.dwTime) as f64 / 1000.0
    }
}

/// A fullscreen app, game or presentation is in front (Windows' own "quiet time" signal).
pub fn fullscreen_busy() -> bool {
    use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
    unsafe {
        let mut s = 0;
        SHQueryUserNotificationState(&mut s) >= 0 && (s == QUNS_BUSY || s == QUNS_PRESENTATION_MODE || s == QUNS_RUNNING_D3D_FULL_SCREEN)
    }
}

/// Any mouse button held right now, anywhere on screen (to close the menu on an outside click).
pub fn any_button_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { (GetAsyncKeyState(*k as i32) as u16 & 0x8000) != 0 })
}

/// Press a media key ("prev", "play" or "next") for whatever is playing music.
pub fn media_key(which: &str) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
        VK_MEDIA_PREV_TRACK,
    };
    let vk = match which {
        "next" => VK_MEDIA_NEXT_TRACK,
        "prev" => VK_MEDIA_PREV_TRACK,
        _ => VK_MEDIA_PLAY_PAUSE,
    };
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let ins = [key(KEYEVENTF_EXTENDEDKEY), key(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)];
    unsafe { SendInput(ins.len() as u32, ins.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

pub fn data_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("Blip")
}

/// Windows set to dark mode for apps.
pub fn system_dark() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0".encode_utf16().collect();
    let name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut v: u32 = 1;
    let mut size = 4u32;
    let ok = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, null_mut(),
                     &mut v as *mut u32 as *mut _, &mut size)
    } == 0;
    ok && v == 0
}

/// The login name, as a default display name.
pub fn user_name() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "BlipPet"; // same entry the Python version used

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// "Start with Windows" is on.
pub fn startup_enabled() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let mut size = 0u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), &mut size) == 0
    }
}

pub fn set_startup(on: bool) {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
    };
    let mut key: HKEY = null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, KEY_SET_VALUE, &mut key) != 0 {
            return;
        }
        if on {
            let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let val = wide(&format!("\"{exe}\""));
            RegSetValueExW(key, wide(RUN_NAME).as_ptr(), 0, REG_SZ, val.as_ptr() as *const u8, (val.len() * 2) as u32);
        } else {
            RegDeleteValueW(key, wide(RUN_NAME).as_ptr());
        }
        RegCloseKey(key);
    }
}

/// The signed-in person's display name ("Safder Ali"), or "".
pub fn full_name() -> String {
    use windows_sys::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
    let mut size = 0u32;
    unsafe {
        GetUserNameExW(NameDisplay, null_mut(), &mut size);
        if size == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; size as usize + 1];
        if GetUserNameExW(NameDisplay, buf.as_mut_ptr(), &mut size) == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..size as usize]).trim().to_string()
    }
}

pub fn open_path(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

/// macOS only (the Dock icon); nothing to do on Windows.
pub fn show_in_dock(_show: bool) {}


/// False if another Blip already runs (a named mutex, like the Python version).
pub fn single_instance(name: &str) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let n = wide(&format!("Local\\{name}"));
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, n.as_ptr());
        let err = GetLastError();
        // the handle is kept open for the life of the process
        h.is_null() || err != ERROR_ALREADY_EXISTS
    }
}

/// Put a window in front of other apps and give it the keyboard. Windows refuses a plain
/// SetForegroundWindow from a background app, so: restore it, lift it above everything for a
/// moment, then ask for the foreground while attached to the foreground thread's input.
pub fn bring_to_front(window: &winit::window::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetForegroundWindow, HWND_NOTOPMOST,
        HWND_TOPMOST, SWP_NOMOVE, SWP_SHOWWINDOW, SW_RESTORE,
    };
    let Ok(h) = window.window_handle() else { return };
    let RawWindowHandle::Win32(h) = h.as_raw() else { return };
    let hwnd = h.hwnd.get() as HWND;
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, null_mut());
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        if attached {
            AttachThreadInput(me, fg_thread, 0);
        }
    }
}
