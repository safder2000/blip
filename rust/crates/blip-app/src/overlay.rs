//! A borderless, always-on-top, see-through window that shows a [`Canvas`]: used for the pet, its
//! menu, cards and poops. Pixels that aren't drawn stay transparent (and let clicks through).

use std::sync::Arc;

use blip_ui::Canvas;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId, WindowLevel};

use crate::platform;

pub struct Overlay {
    pub window: Arc<Window>,
    surface: platform::Surface,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    shown: bool,
    /// let clicks through see-through pixels (pet, poop) or catch them all (menu, cards)
    pub click_through: bool,
    /// let every click through, wherever it's drawn
    ghost: bool,
}

pub fn attrs(w: i32, h: i32, x: i32, y: i32) -> winit::window::WindowAttributes {
    let a = Window::default_attributes()
        .with_title("Blip")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_transparent(cfg!(target_os = "macos"))
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_inner_size(winit::dpi::PhysicalSize::new(w.max(1) as u32, h.max(1) as u32))
        .with_position(winit::dpi::PhysicalPosition::new(x, y));
    #[cfg(windows)]
    let a = {
        use winit::platform::windows::WindowAttributesExtWindows;
        a.with_skip_taskbar(true)
    };
    #[cfg(target_os = "macos")]
    let a = {
        use winit::platform::macos::WindowAttributesExtMacOS;
        a.with_has_shadow(false)
    };
    a
}

impl Overlay {
    pub fn new(el: &ActiveEventLoop, w: i32, h: i32, x: i32, y: i32, click_through: bool) -> Option<Overlay> {
        let window = Arc::new(el.create_window(attrs(w, h, x, y)).ok()?);
        let mut surface = platform::Surface::new(&window);
        // the pet and its poops never take focus (only the menu and cards ask for it)
        surface.no_activate = click_through;
        Some(Overlay { window, surface, x, y, w, h, shown: false, click_through, ghost: false })
    }

    /// Cards: shown and clicked without taking focus from your app.
    pub fn set_no_activate(&mut self, on: bool) {
        self.surface.no_activate = on;
    }

    /// Only for looking at: every click goes to what's behind it.
    #[allow(dead_code)] // (only games use it, not Blip)
    pub fn never_catch_clicks(&mut self) {
        self.ghost = true;
        let _ = self.window.set_cursor_hittest(false);
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Show `cv` with the top-left at (x, y).
    pub fn present(&mut self, cv: &Canvas, x: i32, y: i32) {
        self.x = x;
        self.y = y;
        self.w = cv.w;
        self.h = cv.h;
        if !self.shown {
            self.shown = self.surface.show(&self.window);
        }
        self.surface.present(&cv.px, cv.w, cv.h, x, y);
        self.pass_clicks(cv, x, y);
    }

    /// Show a small picture big: every pixel of `cv` as p x p. Only what changed is sent, so it
    /// suits a big window that moves all the time (a game's). Catches every click.
    #[allow(dead_code)] // (only games use it, not Blip)
    pub fn present_cells(&mut self, cv: &Canvas, p: i32, x: i32, y: i32) {
        self.present_part(cv, (0, 0, cv.w, cv.h), p, x, y);
    }

    /// The same for a part of `cv`: (x, y, w, h).
    #[allow(dead_code)] // (only games use it, not Blip)
    pub fn present_part(&mut self, cv: &Canvas, part: (i32, i32, i32, i32), p: i32, x: i32, y: i32) {
        let (px, py, w, h) = part;
        (self.x, self.y, self.w, self.h) = (x, y, w * p, h * p);
        if !self.shown {
            self.shown = self.surface.show(&self.window);
        }
        self.surface.present_cells(&cv.px[(py * cv.w + px) as usize..], cv.w, w, h, p, x, y);
        if !self.ghost {
            self.surface.set_click_through_at_cursor(true);
        }
    }

    /// Like `present` for a picture that's on screen already: only its place may have changed.
    /// Much cheaper, for the many frames where a pet just sits or walks.
    pub fn place(&mut self, cv: &Canvas, x: i32, y: i32) {
        if !self.shown || !self.surface.place(cv.w, cv.h, x, y) {
            self.present(cv, x, y);
            return;
        }
        self.x = x;
        self.y = y;
        self.pass_clicks(cv, x, y);
    }

    /// Mac: let clicks through when the mouse is over a see-through part (Windows does it itself).
    fn pass_clicks(&mut self, cv: &Canvas, x: i32, y: i32) {
        if cfg!(windows) {
            return;
        }
        let over = if self.click_through {
            let (mx, my) = platform::cursor();
            let (lx, ly) = (mx as i32 - x, my as i32 - y);
            lx >= 0 && ly >= 0 && lx < cv.w && ly < cv.h && cv.px[(ly * cv.w + lx) as usize] >> 24 != 0
        } else {
            true
        };
        self.surface.set_click_through_at_cursor(over);
    }

    pub fn hide(&mut self) {
        if self.shown {
            self.surface.hide(&self.window);
        }
        self.shown = false;
    }

    /// Screen point inside this window?
    pub fn contains(&self, sx: f64, sy: f64, margin: i32) -> bool {
        sx >= (self.x - margin) as f64 && sx <= (self.x + self.w + margin) as f64 && sy >= (self.y - margin) as f64 && sy <= (self.y + self.h + margin) as f64
    }
}
