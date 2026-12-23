//! The running app: the pet window, its life and needs, the menu, cards, poops, sound, timers and
//! reminders, and the tray / menu-bar icon. Windows (Settings, Notes...) live in `windows.rs`.

use std::sync::Arc;
use std::time::Instant;

use blip_core::config::Config;
use blip_core::cry::cry;
use blip_core::notes::{self, Notes};
use blip_core::food;
use blip_core::pet::{BodyCmd, Ev, Nag, Pet, EGG_TIME};
use blip_core::timers::{self, Timers};
use blip_core::{clock, store};
use blip_pet::body::{Action, Body, Geo, Gesture, Landing, Look, Rect, ANIM, STEP};
use blip_pet::sprites::Stage;
use blip_ui::menu::{CareButton, FoodTile, Item, Menu, PetCard, Tool};

use blip_ui::scene::{self, Bit, Frame, Particle};
use blip_ui::text::Fonts;
use blip_ui::theme::{self, Theme};
use blip_ui::Canvas;
use serde_json::{json, Value};
use tray_icon::menu::{CheckMenuItem, Menu as TrayMenu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton as TrayButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::WindowId;

use crate::cards::{CardOut, CardStack, ShowCard};
use crate::overlay::Overlay;
use crate::platform;
use crate::sound::Sound;

/// The open right-click menu.
struct MenuWin {
    win: Overlay,
    menu: Menu,
    canvas: Canvas,
    had_focus: bool,
    opened: f64,
    away_since: Option<f64>,
    dirty: bool,
    sticky: bool,
    /// a mouse button was down at the last tick (so a new click outside closes the menu)
    btn_was: bool,
}

/// A coin lying on the taskbar.
struct CoinWin {
    win: Overlay,
    /// centre, screen x
    x: f64,
    uid: u64,
    /// the pet goes for it after this (app time)
    pick_at: f64,
    gone_at: Option<f64>,
}

/// The coin's little window: `t` 0 = lying there, up to 1 = lifting and fading as it's picked up.
fn coin_canvas(p: i32, t: f64) -> Canvas {
    let mut cv = Canvas::new(8 * p, 8 * p);
    let lift = (t * 3.0 * p as f64) as i32;
    for (y, row) in blip_pet::sprites::COIN.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let Some(c) = blip_pet::sprites::coin_color(ch) else { continue };
            let h = ((x * 37 + y * 61 + 11) % 97) as f64 / 97.0;
            if h < t * 1.4 {
                continue;
            }
            let (cx, cy) = ((x as i32 + 1) * p, (y as i32 + 2) * p - lift);
            cv.rect(cx, cy, cx + p, cy + p, c);
        }
    }
    if t > 0.0 {
        let k = if t < 0.5 { t * 2.0 } else { 2.0 - t * 2.0 };
        if k > 0.3 {
            for (sx, sy) in [(0, 1), (7, 2)] {
                cv.rect(sx * p, sy * p, sx * p + p, sy * p + p, 0xfff1a8);
            }
        }
    }
    cv
}

struct PoopWin {
    win: Overlay,
    x: f64,
    /// picked up at (app time): dissolves with a sparkle, then goes
    gone_at: Option<f64>,
}

struct Tray {
    _icon: TrayIcon,
    open: MenuItem,
    show: CheckMenuItem,
    settings: MenuItem,
    quit: MenuItem,
}

pub struct App {
    pub office: crate::office::Office,
    pub bc: crate::basecamp::Basecamp,
    pub updater: crate::updater::Updater,
    pub voice: crate::voice::Voice,
    next_theme: f64,
    pub cfg: Config,
    pub pet: Pet,
    pub body: Body,
    pub timers: Timers,
    pub notes: Notes,
    pub geo: Geo,
    pub work: Rect,
    pet_win: Option<Overlay>,
    canvas: Canvas,
    menu: Option<MenuWin>,
    pub cards: CardStack,
    poops: Vec<PoopWin>,
    coins_floor: Vec<CoinWin>,
    /// the basket from the shop, when it's out on the taskbar
    pub basket: Option<crate::basket::Basket>,
    /// food lying, flying or dangling about
    pub pantry: crate::food::Pantry,
    /// Settings -> Keep to an area: its editor, while open
    pub gizmo: Option<crate::area::Gizmo>,
    pub addons: crate::addons::Addons,
    /// a game running (its own process), and one waiting for its download
    game: Option<std::process::Child>,
    /// which one it is
    game_id: &'static str,
    /// lines the game prints ({"coin":1} per coin, {"score":..} at the end), read on a thread
    game_rx: Option<std::sync::mpsc::Receiver<String>>,
    /// how loud it may be: the last it heard, and where to say it (a thread writes it)
    game_sound: (u32, Option<std::sync::mpsc::Sender<u32>>),
    /// coins this game paid, and where its pet ended up
    game_coins: u64,
    game_end: Option<(u64, f64, f64)>,
    game_wanted: Option<&'static str>,
    next_coin_uid: u64,
    /// the coin the pet is walking over to
    walking_to: Option<u64>,
    /// coins (and a find) waiting for the dig animation to finish
    pending_dig: Option<(u64, Option<&'static str>)>,
    /// (next check, a fullscreen app / presentation is in front)
    busy_check: (f64, bool),
    parts: Vec<Particle>,
    /// mud, water, crumbs: pixels flying off the pet
    bits: Vec<Bit>,
    /// a sneeze or a scratch under way, and when it ends; and when the next one is due
    fit: Option<(&'static str, f64)>,
    next_fit: f64,
    /// how the pet is being shaken in the hand, sideways and up-down
    shake: [Shake; 2],
    shakes: u32,
    /// where the pet was one physics step ago, and when the last step was: drawn in between
    prev: (f64, f64),
    stepped: f64,
    /// what the picture on screen was drawn from
    pic: u64,
    bubble: Option<(String, Option<&'static str>, f64)>,
    board: Option<(String, f64)>,
    food: Option<(&'static str, f64)>,
    board_rect: Option<(i32, i32, i32, i32)>,
    sign_rect: Option<(i32, i32, i32, i32)>,
    top_row: i32,
    alerts: Vec<(String, &'static str)>,
    temp_shown: bool,
    pub sound: Sound,
    pub fonts: Fonts,
    pub theme: Theme,
    tray: Option<Tray>,
    t0: Instant,
    next_step: f64,
    next_anim: f64,
    next_sim: f64,
    next_work: f64,
    last_save: f64,
    last_nag: f64,
    /// how long until it asks again: longer each time while the same need goes on
    nag_gap: f64,
    pressed: bool,
    modifiers: ModifiersState,
    pub quit: bool,
    demo: Option<String>,
    /// windows the user asked for (Settings, Notes...), opened by the windows module
    pub want_window: Vec<String>,
    /// test steps for the newest window (BLIP_DEMO "ui:click:x,y" ...)
    pub ui_script: Vec<String>,
    later: Vec<String>,
    timed: Vec<(f64, String)>,
    /// something changed that the open windows show: redraw them now
    pub windows_dirty: bool,
    pub startup_on: bool,
    /// (kind, text) for Settings -> Updates: idle | checking | ok | new | installing | error
    pub update_state: Option<(&'static str, String)>,
}

/// Mouse movement along one way while the pet is held, to notice shaking.
#[derive(Default)]
struct Shake {
    at: f64,
    dir: f64,
    travel: f64,
    turned: f64,
}

/// First asked for again after this many seconds, then twice as long each time, up to NAG_MAX.
const NAG_FIRST: f64 = 30.0;
const NAG_MAX: f64 = 20.0 * 60.0;

/// The pet's size setting (Settings -> Size): 0.5 to 2, 1 = normal.
fn size_of(cfg: &Config) -> f64 {
    let v = cfg.f64("size");
    if v <= 0.0 { 1.0 } else { v.clamp(0.5, 2.0) }
}

fn look_of(pet: &Pet) -> Look {
    let stage = match pet.stage() {
        "child" => Stage::Child,
        "adult" => Stage::Adult,
        _ => Stage::Baby,
    };
    Look { species: pet.species().to_string(), palette: pet.palette(), stage, wear: pet.wearing(), pick: pet.pick(), mud: pet.mud(), ill: match pet.ill() {
        "cold" => "cold",
        "tummy" => "tummy",
        "itchy" => "itchy",
        _ => "",
    } }
}

impl App {
    pub fn new() -> App {
        let dir = store::data_dir();
        let wall = blip_core::now();
        let cfg = Config::load(dir.join("config.json"), &platform::user_name());
        let mut pet = Pet::load(dir.join("state.json"), wall);
        if pet.stage() == "egg" {
            pet.surprise_look();
        }
        let saved_x = pet.st.get("x").and_then(Value::as_f64);
        let (work, scale) = platform::work_area_at(saved_x.unwrap_or(f64::MAX), 500.0);
        let geo = Geo::new(scale.max(1.0) * size_of(&cfg));
        let x = saved_x.unwrap_or(work.right - geo.w as f64 - 140.0 * scale);
        let mut body = Body::new(x, Body::ground(&geo, &work), blip_core::Rng::new().f().to_bits());
        body.wander = pet.st.get("wander").and_then(Value::as_bool).unwrap_or(true);
        body.scale_hint = geo.s;
        let fonts = Fonts::system().expect("a system font (Segoe UI / SF)");
        let theme = theme::pick(cfg.str("theme"), platform::system_dark());
        let mut app = App {
            office: crate::office::Office::load(&dir),
            bc: Default::default(),
            updater: Default::default(),
            voice: Default::default(),
            next_theme: 0.0,
            cfg,
            timers: Timers::load(dir.join("timers.json")),
            notes: Notes::load(dir.join("notes.json")),
            pet,
            body,
            geo,
            work,
            pet_win: None,
            canvas: Canvas::new(1, 1),
            menu: None,
            cards: CardStack::default(),
            poops: vec![],
            coins_floor: vec![],
            basket: None,
            pantry: Default::default(),
            gizmo: None,
            addons: crate::addons::Addons::new(&dir),
            game: None,
            game_id: "",
            game_rx: None,
            game_sound: (0, None),
            game_coins: 0,
            game_end: None,
            game_wanted: None,
            next_coin_uid: 0,
            walking_to: None,
            pending_dig: None,
            busy_check: (0.0, false),
            parts: vec![],
            bits: vec![],
            fit: None,
            next_fit: 0.0,
            shake: Default::default(),
            shakes: 0,
            prev: (f64::NAN, f64::NAN),
            stepped: 0.0,
            pic: 0,
            bubble: None,
            board: None,
            food: None,
            board_rect: None,
            sign_rect: None,
            top_row: 14,
            alerts: vec![],
            temp_shown: false,
            sound: Sound::new(),
            fonts,
            theme,
            tray: None,
            t0: Instant::now(),
            next_step: 0.0,
            next_anim: 0.0,
            next_sim: 1.0,
            next_work: 0.0,
            last_save: 0.0,
            last_nag: 0.0,
            nag_gap: NAG_FIRST,
            pressed: false,
            modifiers: ModifiersState::empty(),
            quit: false,
            demo: std::env::var("BLIP_DEMO").ok().or_else(|| std::env::var("BLIP_DEMO_MENU").ok().map(|_| "menu".into())),
            want_window: vec![],
            ui_script: vec![],
            later: vec![],
            timed: vec![],
            windows_dirty: false,
            startup_on: platform::startup_enabled(),
            update_state: None,
        };
        app.cards.size = app.size();
        if app.pet.gone() {
            app.body.set(Action::Gone, 1e18, 0.0);
        } else if app.pet.asleep() {
            app.body.set(Action::Sleep, 1e18, 0.0);
        }
        app
    }

    pub fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    // ------------------------------------------------ size (Settings -> Size)
    pub fn size(&self) -> f64 {
        size_of(&self.cfg)
    }

    /// Sizes for a screen with scale `monitor_scale`, at the size setting.
    pub fn geo_for(&self, monitor_scale: f64) -> Geo {
        Geo::new(monitor_scale.max(1.0) * self.size())
    }

    pub fn set_size(&mut self, v: f64) {
        self.cfg.set("size", json!((v.clamp(0.5, 2.0) * 100.0).round() / 100.0));
        let (cx, cy) = (self.body.x + self.geo.w as f64 / 2.0, self.body.y + self.geo.h as f64 - 2.0);
        let g = self.geo_for(platform::work_area_at(cx, cy).1);
        self.refit(g);
        self.cards.size = self.size();
        self.menu = None;
    }

    /// Switch to new sizes, keeping the pet standing where it was.
    pub fn refit(&mut self, g: Geo) {
        let old = self.geo;
        self.body.x += (old.w - g.w) as f64 / 2.0;
        self.body.y += (old.h - g.h) as f64;
        self.geo = g;
        self.body.scale_hint = g.s;
        self.redraw_floor();
        crate::basket::refit(self);
    }

    /// Poops and coins on the taskbar, drawn again at the current size.
    fn redraw_floor(&mut self) {
        let p = self.geo.p;
        for pw in self.poops.iter_mut().filter(|w| w.gone_at.is_none()) {
            let cv = scene::poop(p);
            let (work, _) = platform::work_area_at(pw.x, pw.win.y as f64 + pw.win.h as f64 - 2.0);
            pw.win.present(&cv, (pw.x - cv.w as f64 / 2.0) as i32, work.bottom as i32 - cv.h);
        }
        for c in self.coins_floor.iter_mut().filter(|c| c.gone_at.is_none()) {
            let cv = coin_canvas(p, 0.0);
            let bottom = c.win.y + c.win.h;
            c.win.present(&cv, (c.x - cv.w as f64 / 2.0) as i32, bottom - cv.h);
        }
    }

    pub fn visible_pub(&self) -> bool {
        self.visible()
    }

    pub fn gone(&self) -> bool {
        self.pet.gone()
    }

    pub fn spawn_pub(&mut self, kind: &'static str, n: u32) {
        self.spawn(kind, n);
    }

    pub fn face_pub(&self, now: f64) -> &'static str {
        self.face(now)
    }

    pub fn close_menu(&mut self) {
        self.menu = None;
    }

    fn visible(&self) -> bool {
        self.pet.st.get("visible").and_then(Value::as_bool).unwrap_or(true) || self.temp_shown
    }

    pub fn start(&mut self, el: &ActiveEventLoop) {
        let (x, y) = (self.body.x as i32, self.body.y as i32);
        self.pet_win = Overlay::new(el, self.geo.w, self.geo.h, x, y, true);
        crate::log(&format!("start: pet window at {x},{y} size {}x{} scale {} work {:?}", self.geo.w, self.geo.h, self.geo.s, self.work));
        let poops = self.pet.poops();
        for px in poops {
            self.poop_window(el, px);
        }
        self.make_tray();
        self.next_step = self.now();
        if self.pet.stage() == "egg" {
            self.board("A new egg!", 5.0);
        }
        if !self.cfg.bool("named") {
            self.want_window.push("welcome".into());
        }
        crate::office::start(self);
        if self.cfg.bool("mac_dock") {
            platform::show_in_dock(true);
        }
    }

    // ------------------------------------------------ used by the windows
    /// Where windows open: (pet centre x, pet top y, that screen's work area), physical pixels.
    pub fn window_anchor(&self) -> (f64, f64, Rect) {
        let (cx, top) = (self.body.x + self.geo.w as f64 / 2.0, self.body.y + self.geo.h as f64 * 0.3);
        let (work, _) = platform::work_area_at(cx, top);
        (cx, top, work)
    }

    pub fn look(&self) -> Look {
        look_of(&self.pet)
    }

    pub fn volume(&self) -> f64 {
        if self.cfg.v.contains_key("volume") {
            self.cfg.f64("volume")
        } else {
            60.0
        }
    }

    pub fn set_look(&mut self, species: Option<&str>, color: Option<&str>) {
        self.pet.set("look_chosen", json!(true));
        if let Some(s) = species {
            self.pet.set("species", json!(s));
        }
        if let Some(c) = color {
            self.pet.set("color", json!(c));
        }
        if let Some(t) = &self.tray {
            let _ = t._icon.set_icon(Some(crate::tray_image(&look_of(&self.pet))));
        }
        self.save();
        self.run_later("net:rescan");
    }

    /// A command to run on the next tick (when there is no event loop handle at hand).
    pub fn run_later(&mut self, cmd: &str) {
        self.later.push(cmd.to_string());
    }

    pub fn apply_theme(&mut self, name: &str) {
        self.cfg.set("theme", json!(name));
        self.cfg.set("theme_chosen", json!(true));
        self.theme = theme::pick(name, platform::system_dark());
        self.menu = None;
        self.windows_dirty = true;
    }

    pub fn update_line(&self) -> (&'static str, String) {
        if let Some((k, t)) = &self.update_state {
            return (k, t.clone());
        }
        let last = self.cfg.f64("last_update_check");
        if last > 0.0 && blip_core::now() - last < 2.0 * 86400.0 {
            ("ok", format!("You're up to date  \u{b7}  checked {}", crate::windows::ago(last)))
        } else {
            ("idle", "Checks for updates every few hours".into())
        }
    }

    pub fn start_timer(&mut self, secs: f64, label: &str) {
        self.timers.add_timer(secs, label, blip_core::now());
        self.board(&format!("Timer {}", clock::fmt_clock(secs, true)), 3.0);
        self.play_sound("pop", false);
    }

    pub fn start_stopwatch(&mut self, label: &str) {
        self.timers.add_stopwatch(label, blip_core::now());
        self.board("Stopwatch on", 3.0);
        self.play_sound("pop", false);
    }

    pub fn add_alarm(&mut self, hh: u32, mm: u32, days: &[u32], label: &str) {
        self.timers.add_alarm(hh, mm, days, label, blip_core::now());
        self.board(&format!("Alarm {hh:02}:{mm:02} {}", clock::describe_days(days)), 4.0);
        self.play_sound("pop", false);
    }

    pub fn save(&mut self) {
        self.pet.set("x", json!(self.body.x.round()));
        self.pet.set("wall", json!(blip_core::now()));
        self.pet.set("wander", json!(self.body.wander));
        self.pet.save();
        self.last_save = self.now();
    }

    // ------------------------------------------------ speech
    pub fn chirp(&mut self, mood: &'static str, icon: Option<&'static str>, secs: f64) {
        if self.pet.gone() {
            self.bubble = Some(("...".into(), None, self.now() + secs));
        } else if self.pet.stage() != "egg" {
            let species = self.pet.species().to_string();
            let text = cry(&species, mood, &mut self.pet.rng);
            self.bubble = Some((text, icon, self.now() + secs));
        }
    }

    pub fn board(&mut self, text: &str, secs: f64) {
        self.board = Some((text.to_string(), self.now() + secs));
    }

    fn spawn(&mut self, kind: &'static str, n: u32) {
        let rng = &mut self.pet.rng;
        scene::spawn(&mut self.parts, kind, n, self.top_row, &mut || rng.f());
    }

    pub fn play_sound(&mut self, name: &str, looped: bool) {
        let (on, vol) = (self.cfg.bool("sound"), self.cfg.f64("volume"));
        self.sound.play(name, looped, on, if self.cfg.v.contains_key("volume") { vol } else { 60.0 });
    }

    /// How loud a game may be right now: like Blip, and silent when somebody rings or talks, or
    /// on Do-not-disturb.
    fn game_volume(&self) -> u32 {
        blip_core::games::volume(self.cfg.bool("sound"), self.volume(), self.cfg.bool("dnd") || self.busy_with_people())
    }

    // ------------------------------------------------ the loop
    pub fn tick(&mut self, el: &ActiveEventLoop) {
        let now = self.now();
        if let Some(d) = self.demo.clone() {
            if now > 2.0 {
                self.demo = None;
                self.run_demo(el, &d);
            }
        }
        if now >= self.next_work && self.body.action != Action::Held {
            let (cx, cy) = (self.body.x + self.geo.w as f64 / 2.0, self.body.y + self.geo.h as f64 - 2.0);
            let (work, scale) = platform::work_area_at(cx, cy);
            self.work = work;
            let g = self.geo_for(scale);
            if (g.s - self.geo.s).abs() > 0.01 {
                self.refit(g);
            }
            self.next_work = now + 0.5;
        }
        let mut steps = 0;
        while self.next_step <= now && steps < 10 {
            self.prev = (self.body.x, self.body.y);
            self.physics_step(el, self.next_step);
            self.stepped = self.next_step;
            self.next_step += STEP;
            steps += 1;
        }
        self.follow_hand(now);
        if self.next_step < now {
            self.next_step = now + STEP;
        }
        if now >= self.next_anim {
            self.anim(now);
            self.flush_events(el); // e.g. finished eating: love bubble and hearts right away
            self.next_anim = now + ANIM;
        }
        if now >= self.next_sim {
            self.update_earn_ok(now);
            self.sim(el, now);
            self.next_sim = now + 1.0;
        }
        crate::basket::arrived(self);
        crate::basket::tick(self, el);
        crate::area::tick(self);
        crate::food::tick(self, el);
        self.draw_pet(now);
        self.poop_tick(now);
        self.coin_tick(now);
        self.game_tick();
        self.menu_tick(now);
        let anchor = (
            self.body.ring_target.unwrap_or(self.body.x) + self.geo.w as f64 / 2.0,
            self.body.y + self.geo.bub_h as f64 * 0.3,
        );
        let work = (self.work.left, self.work.top, self.work.right, self.work.bottom);
        let outs = self.cards.layout(&self.theme, &mut self.fonts, anchor.0, anchor.1, work, now);
        for CardOut::Run(cmd) in outs {
            self.run(el, &cmd);
        }
        self.tray_events(el);
        crate::office::tick(self, el);
        crate::voice::tick(self, el);
        crate::basecamp::tick(self, el);
        crate::updater::tick(self, el);
        if now >= self.next_theme {
            // "Match system": follow the OS when it switches between light and dark
            self.next_theme = now + 5.0;
            let setting = self.cfg.str("theme").to_string();
            if setting.is_empty() || setting == "system" {
                let t = theme::pick(&setting, platform::system_dark());
                if t.dark != self.theme.dark {
                    self.theme = t;
                    self.menu = None;
                    self.windows_dirty = true;
                }
            }
        }
        if !self.timed.is_empty() {
            let due: Vec<String> = self.timed.iter().filter(|(t, _)| *t <= now).map(|(_, c)| c.clone()).collect();
            self.timed.retain(|(t, _)| *t > now);
            for c in due {
                self.run_demo(el, &c);
            }
        }
        for cmd in std::mem::take(&mut self.later) {
            self.run(el, &cmd);
        }
    }

    /// Seconds until the next tick is worth it: every frame while anything moves fast, every physics
    /// step on a stroll (each move of a window costs Windows most of a millisecond), ten times a
    /// second while the pet just sits there (a click or key wakes it at once either way).
    pub fn wake_in(&self) -> f64 {
        const FRAME: f64 = 0.015;
        let moving = self.pressed
            || (self.body.lively() && !self.body.strolling())
            || self.menu.is_some()
            || self.pantry.lively()
            || crate::basket::lively(self)
            || self.gizmo.is_some()
            || self.game.is_some()
            || self.fit.is_some()
            || !self.bits.is_empty()
            || self.poops.iter().any(|p| p.gone_at.is_some())
            || self.coins_floor.iter().any(|c| c.gone_at.is_some())
            || self.busy_with_people()
            || !self.ui_script.is_empty()
            || self.windows_dirty;
        if moving {
            return FRAME;
        }
        if self.body.strolling() {
            return (self.next_step - self.now()).clamp(0.002, STEP);
        }
        // the Mac has to keep an eye on the mouse to let clicks through around the pet
        let idle = if cfg!(target_os = "macos") { 0.04 } else { 0.1 };
        (self.next_anim.min(self.next_sim) - self.now()).clamp(0.005, idle)
    }

    /// The pet in the hand follows the mouse every frame (not just every physics step), and being
    /// shaken about gets it clean.
    fn follow_hand(&mut self, now: f64) {
        if !self.pressed || self.body.action != Action::Held {
            self.shakes = 0;
            self.shake.iter_mut().for_each(|sh| sh.at = f64::NAN); // no movement yet
            return;
        }
        let (mx, my) = platform::cursor();
        if !platform::left_button_down() {
            return; // let go: the next physics step sees to it
        }
        self.body.drag(mx, my, now);
        for (k, at) in [mx, my].into_iter().enumerate() {
            let sh = &mut self.shake[k];
            let d = at - std::mem::replace(&mut sh.at, at);
            if !(d.abs() >= 1.0) {
                continue; // still, or just picked up
            }
            if d.signum() != sh.dir {
                let quick = sh.travel > 26.0 * self.geo.s && now - sh.turned < 0.4;
                (sh.dir, sh.travel, sh.turned) = (d.signum(), 0.0, now);
                if quick {
                    self.shaken(d.signum() * if k == 0 { 1.0 } else { 0.2 });
                }
            }
            self.shake[k].travel += d.abs();
        }
    }

    /// One good shake: dirt flies off the way it was just going; a clean pet only gets dizzy.
    fn shaken(&mut self, dir: f64) {
        self.shakes += 1;
        if let Some(what) = self.pet.shaken() {
            let colors: &[u32] = if what == "mud" { &[0x74512f, 0x5a3d26, 0x8b5a2b] } else { &[0x9fd8ff, 0xd8f0ff] };
            let rng = &mut self.pet.rng;
            scene::fling(&mut self.bits, 6, (16.0, 18.0), (-dir * 34.0, -14.0), 16.0, colors, &mut || rng.f());
        } else if self.shakes >= 10 {
            self.body.dizzy = true;
        }
    }

    fn physics_step(&mut self, el: &ActiveEventLoop, t: f64) {
        if !self.bits.is_empty() {
            let p = self.geo.p as f64;
            let drag = if self.body.action == Action::Held { ((self.body.x - self.prev.0) / p, (self.body.y - self.prev.1) / p) } else { (0.0, 0.0) };
            scene::fly(&mut self.bits, STEP, drag);
        }
        if self.pressed {
            let (mx, my) = platform::cursor();
            if platform::left_button_down() {
                let was_held = self.body.action == Action::Held;
                if self.body.drag(mx, my, t) && !was_held && self.body.action == Action::Held {
                    self.pet.woken_by_drag();
                    self.food = None;
                    self.flush_events(el);
                }
            } else {
                self.pressed = false;
                let g = self.body.release(&self.geo, t);
                crate::log(&format!("pet release -> {g:?}"));
                match g {
                    Some(Gesture::Pat) => {
                        if self.alerts.is_empty() {
                            self.pet.pat(blip_core::now());
                            self.flush_events(el);
                        }
                    }
                    Some(Gesture::Thrown { ball }) => {
                        self.pet.tossed(ball, blip_core::now());
                        self.flush_events(el);
                        self.work = platform::work_area_at(mx, my).0;
                        if !self.alerts.is_empty() {
                            self.body.ring_target = None;
                        }
                    }
                    Some(Gesture::Menu) | None => {}
                }
            }
        }
        self.body.slow = self.pet.b("sick");
        let before = self.body.action;
        if !crate::basket::pet_inside(self) {
            self.body.step(&self.geo, &self.work, t);
        }
        if self.pending_dig.is_some() && self.body.action != Action::Dig {
            self.finish_dig();
        }
        if before != Action::Unfold && self.body.action == Action::Unfold {
            crate::log(&format!("landing {:?} for {}", self.body.landing, self.pet.species()));
            // the proud one pops out of its ball its species' way; the others have their own bits
            let own: Option<&[(&'static str, u32)]> = match self.body.landing {
                Landing::Proud => None,
                Landing::Dizzy => Some(&[("star", 3)]),
                Landing::Shake | Landing::Flop => Some(&[("dust", 2)]),
                Landing::Wiggle => Some(&[("note", 1)]),
                _ => Some(&[]),
            };
            let burst: &[(&'static str, u32)] = if let Some(b) = own { b } else { match self.pet.species() {
                "kitty" => &[("heart", 2)],
                "bunny" => &[("spark", 4)],
                "bear" => &[("heart", 1), ("spark", 2)],
                "pup" => &[("note", 2)],
                "chick" => &[("note", 3)],
                "bot" => &[("spark", 6)],
                _ => &[("spark", 3)],
            } };
            for (k, n) in burst {
                self.spawn(k, *n);
            }
        }
        if self.body.take_menu() {
            let (mx, my) = platform::cursor();
            self.open_menu(el, mx, my);
        }
    }

    fn anim(&mut self, now: f64) {
        let was = self.body.action;
        self.body.anim(now);
        match was {
            Action::Eat if now >= self.body.until() => {
                let food = self.food.take().map(|f| f.0).unwrap_or("meal");
                self.body.set(Action::Idle, 2.0, now);
                self.pet.finished_eating(food);
            }
            Action::Unfold if self.body.action == Action::Idle && self.pet.hatched() => {
                // say something only some of the time, and fitting the reaction
                let r = self.pet.rng.f();
                let say: Option<&'static str> = match self.body.landing {
                    Landing::Dizzy => Some("dizzy"),
                    Landing::Proud if r < 0.6 => Some("wow"),
                    Landing::Hop if r < 0.4 => Some("happy"),
                    Landing::Wiggle if r < 0.5 => Some("music"),
                    Landing::Look if r < 0.5 => Some("ask"),
                    Landing::Shake | Landing::Flop if r < 0.35 => Some("oops"),
                    _ => None,
                };
                if let Some(m) = say {
                    self.chirp(m, None, 2.0);
                }
            }
            Action::Unfold if self.body.landing == Landing::Dizzy && self.body.frame % 2 == 0 => self.spawn("star", 1),
            _ => {}
        }
        if self.pet.asleep() && !self.pet.gone() && self.body.frame % 5 == 0 {
            self.spawn("z", 1);
        }
        if let (Action::Eat, Some((id, _))) = (self.body.action, self.food) {
            // crumbs
            let colors: Vec<u32> = blip_pet::sprites::food(id).iter().filter(|c| !c.3 && c.2 != blip_pet::sprites::col::OUT).map(|c| c.2).collect();
            if id != "pill" && !colors.is_empty() {
                let side = self.body.dir as f64;
                let rng = &mut self.pet.rng;
                let from = (rng.f() * colors.len() as f64) as usize;
                scene::fling(&mut self.bits, 2, (16.0 + side * 11.0, 23.0), (side * 3.0, -12.0), 9.0, &colors[from.min(colors.len() - 1)..], &mut || rng.f());
            }
        }
        self.fits(now);
        if self.body.action == Action::Ring && self.body.frame % 2 == 0 {
            self.spawn("bang", 1);
        }
        scene::age(&mut self.parts, self.body.frame);
    }

    /// What an ailment makes it do now and then: sneeze itself backwards, burp, scratch.
    fn fits(&mut self, now: f64) {
        if let Some((kind, end)) = self.fit {
            if now >= end {
                self.fit = None;
                if kind == "sneeze" && matches!(self.body.action, Action::Idle | Action::Walk) {
                    self.sneeze();
                }
            }
            return;
        }
        let ill = self.pet.ill();
        let still = matches!(self.body.action, Action::Idle | Action::Walk) && !self.body.airborne && !crate::basket::pet_inside(self) && self.body.goal.is_none();
        if ill.is_empty() || self.pet.asleep() || self.pet.gone() || !still {
            self.next_fit = self.next_fit.max(now + 3.0);
            return;
        }
        if now < self.next_fit {
            return;
        }
        let (kind, lo, hi) = match ill {
            "cold" => ("sneeze", 25.0, 75.0),
            "tummy" => ("burp", 20.0, 50.0),
            _ => ("scratch", 12.0, 35.0),
        };
        self.next_fit = now + lo + self.pet.rng.f() * (hi - lo);
        match kind {
            "sneeze" => {
                self.chirp("aah", None, 1.1);
                self.fit = Some((kind, now + 1.0));
                self.body.set(Action::Idle, 2.5, now);
            }
            "scratch" => {
                self.chirp("itch", None, 1.4);
                self.fit = Some((kind, now + 1.4));
                self.body.set(Action::Idle, 1.6, now);
            }
            _ => self.spawn("burp", 1),
        }
    }

    fn sneeze(&mut self) {
        self.chirp("sneeze", None, 1.6);
        let (dir, s) = (self.body.dir as f64, self.geo.s);
        self.body.vx = -dir * 6.5 * s; // the recoil slides it back
        self.body.vy = -3.0 * s;
        self.body.airborne = true;
        let rng = &mut self.pet.rng;
        scene::fling(&mut self.bits, 12, (16.0 + dir * 9.0, 19.0), (dir * 38.0, -9.0), 13.0, &[0xd8f0ff, 0xa9d8ff, 0xffffff], &mut || rng.f());
        crate::log("sneeze");
    }

    fn sim(&mut self, el: &ActiveEventLoop, now: f64) {
        let wall = blip_core::now();
        let gap = (wall - self.pet.f("wall")).max(0.0);
        self.pet.set("wall", json!(wall));
        let idle = matches!(self.body.action, Action::Idle | Action::Walk);
        let cmd = if gap > 120.0 { self.pet.catch_up(gap) } else { self.pet.step(gap, idle) };
        if let Some(c) = cmd {
            self.body_cmd(c, now);
        }
        for it in self.timers.tick(wall) {
            self.timer_fired(el, &it);
        }
        for n in self.notes.due(wall) {
            self.reminder_fired(el, &n);
        }
        self.flush_events(el);
        let quiet = self.bubble.as_ref().map_or(true, |b| now >= b.2) && self.alerts.is_empty();
        if !self.pet.needy() {
            self.nag_gap = NAG_FIRST;
        }
        if quiet && now - self.last_nag > self.nag_gap {
            match self.pet.nag() {
                Nag::Quiet => {}
                Nag::Hum => self.last_nag = now,
                Nag::Need => {
                    self.last_nag = now;
                    self.nag_gap = (self.nag_gap * 2.0).min(NAG_MAX);
                }
            }
            self.flush_events(el);
        }
        if now - self.last_save > 30.0 {
            self.save();
        }
    }

    pub fn body_cmd(&mut self, c: BodyCmd, now: f64) {
        match c {
            BodyCmd::Eat { food, secs } => {
                self.food = Some((food, now));
                self.body.set(Action::Eat, secs, now);
            }
            BodyCmd::Play { secs } => {
                crate::basket::hop_out(self);
                self.body.set(Action::Play, secs, now);
                self.body.jump();
            }
            BodyCmd::Sleep => self.body.set(Action::Sleep, 1e18, now),
            BodyCmd::Wake => self.body.set(Action::Idle, 0.0, now),
            BodyCmd::Idle(s) => self.body.set(Action::Idle, s, now),
        }
    }

    /// Show what the pet's model said happened.
    pub fn flush_events(&mut self, el: &ActiveEventLoop) {
        let now = self.now();
        for ev in std::mem::take(&mut self.pet.events) {
            match ev {
                Ev::Chirp { mood, icon, secs } => self.chirp(mood, icon, secs),
                Ev::Board(t, secs) => self.board(&t, secs),
                Ev::Spawn(k, n) => self.spawn(k, n),
                Ev::Sound(name) => self.play_sound(name, false),
                Ev::Happy(secs) => self.body.happy_until = now + secs,
                Ev::Poop => {
                    let p = self.geo.p as f64;
                    let px = (self.body.x + self.geo.w as f64 / 2.0 - self.body.dir as f64 * 10.0 * p)
                        .clamp(self.work.left + 6.0 * p, self.work.right - 6.0 * p);
                    self.pet.place_poop(px);
                    self.poop_window(el, px);
                }
                Ev::PoopsGone => {
                    let now = self.now();
                    for p in self.poops.iter_mut() {
                        p.gone_at.get_or_insert(now);
                    }
                }
                Ev::Asleep(true) => self.body.set(Action::Sleep, 1e18, now),
                Ev::Asleep(false) => self.body.set(Action::Idle, 0.0, now),
                Ev::Left => {
                    self.body.set(Action::Gone, 1e18, now);
                    self.bubble = Some(("...".into(), None, now + 12.0));
                    let name = self.pet.s("name").to_string();
                    self.show_card(el, ShowCard {
                        key: "goodbye",
                        title: "Goodbye",
                        body: &format!("{name} floated off to the pet planet. Right-click and hatch a new egg any time."),
                        kind: "info",
                        icon: Some("heart"),
                        buttons: vec![("New egg".into(), "new-egg".into()), ("OK".into(), String::new())],
                        timeout: None,
                        on_close: "",
                        slider: None,
                    });
                }
                Ev::Hatched => self.body.set(Action::Idle, 2.0, now),
                Ev::CoinFound => self.coin_found(el),
                Ev::Dig { coins, find } => self.start_dig(coins, find, now),
                Ev::Grew => {}
            }
        }
    }

    // ------------------------------------------------ drawing the pet
    fn draw_pet(&mut self, now: f64) {
        // hidden while it's off playing a game (it's the ball there)
        if !self.visible() || self.game.is_some() {
            if let Some(w) = self.pet_win.as_mut() {
                w.hide();
            }
            self.pic = 0;
            return;
        }
        let (x, y) = self.drawn_at(now);
        let key = self.pet_key(now);
        if key == self.pic {
            // nothing about it changed: at most it moved
            if let Some(w) = self.pet_win.as_mut() {
                w.place(&self.canvas, x, y);
            }
            return;
        }
        let egg = (self.pet.stage() == "egg" && !self.pet.gone()).then(|| (self.pet.f("age") / EGG_TIME).min(1.0));
        let mood = self.face(now);
        let look = look_of(&self.pet);
        let mut g = self.body.sprite_as(&look, &self.geo, mood, egg);
        self.top_row = g.keys().map(|c| c.1).min().unwrap_or(14);
        if let (Some((food, t0)), Action::Eat) = (self.food, self.body.action) {
            scene::add_food(&mut g, food, (now - t0) / 2.2, self.body.dir > 0);
        }
        scene::add_particles(&mut g, &self.parts);
        scene::add_bits(&mut g, &self.bits);
        let geo = self.geo;
        if self.canvas.w != geo.w || self.canvas.h != geo.h {
            self.canvas = Canvas::new(geo.w, geo.h);
        } else {
            self.canvas.clear();
        }
        if crate::basket::pet_inside(self) {
            if !crate::basket::calm(self) {
                if let Some(w) = self.pet_win.as_mut() {
                    w.hide();
                }
                self.pic = 0;
                return;
            }
            // the basket draws the pet; just its particles, bubbles and signs here
            let mut only: blip_pet::sprites::Sprite = Default::default();
            scene::add_particles(&mut only, &self.parts);
            self.canvas.sprite(&only, geo.ox, geo.bub_h, geo.p);
        } else {
            self.canvas.sprite(&g, geo.ox, geo.bub_h, geo.p);
        }
        let f = Frame { w: geo.w, ox: geo.ox, bub_h: geo.bub_h, p: geo.p, s: geo.s, top_row: self.top_row };
        self.board_rect = None;
        self.sign_rect = None;
        if let Some((t, until)) = self.board.clone().filter(|b| now < b.1) {
            let _ = until;
            self.board_rect = Some(scene::board(&mut self.canvas, &f, &t));
        } else if let Some((t, icon, _)) = self.bubble.clone().filter(|b| now < b.2) {
            scene::bubble(&mut self.canvas, &mut self.fonts, &f, &t, icon);
        } else if let Some((icon, text, iid)) = self.timers.display(blip_core::now()) {
            let it = self.timers.get(&iid).cloned().unwrap_or_default();
            let paused = (timers::kind(&it) == "timer" && it.get("left").map_or(false, |v| !v.is_null()))
                || (timers::kind(&it) == "stopwatch" && !it.get("running").and_then(Value::as_bool).unwrap_or(true));
            let urgent = timers::kind(&it) == "timer" && !paused && Timers::remaining(&it, blip_core::now()) <= 10.0;
            let more = self.timers.active_count().saturating_sub(1);
            self.sign_rect = Some(scene::sign(&mut self.canvas, &f, icon, &text, more, if paused { 1 } else if urgent { 2 } else { 0 }, self.body.frame));
        }
        self.pic = key;
        if let Some(w) = self.pet_win.as_mut() {
            w.present(&self.canvas, x, y);
        }
        crate::shot::canvas_every("pet", &self.canvas, 2.0);
        crate::shot::canvas_seq("petseq", &self.canvas);
    }

    /// Where to draw the pet: between its last two physics steps (28 a second), so it glides
    /// instead of moving in little jumps. In the hand it's exactly where the mouse is, and a
    /// stroll is slow enough to do without.
    fn drawn_at(&self, now: f64) -> (i32, i32) {
        let (mut x, mut y) = (self.body.x, self.body.y);
        let (dx, dy) = (x - self.prev.0, y - self.prev.1);
        let far = 90.0 * self.geo.s; // put somewhere else (a game, a basket), not moving there
        if self.body.action != Action::Held && !self.body.strolling() && dx.abs() < far && dy.abs() < far {
            let back = 1.0 - ((now - self.stepped) / STEP).clamp(0.0, 1.0);
            (x, y) = (x - dx * back, y - dy * back);
        }
        let scratch = if matches!(self.fit, Some(("scratch", _))) { (if (now * 18.0) as i64 % 2 == 0 { 1.2 } else { -1.2 }) * self.geo.s } else { 0.0 };
        ((x + self.body.jitter + scratch).round() as i32, y.round() as i32)
    }

    /// Everything the pet's picture is drawn from, as a number: same number, same picture.
    pub fn pet_key(&self, now: f64) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.body.pic_key(&mut h);
        self.face(now).hash(&mut h);
        let l = look_of(&self.pet);
        (l.species, l.palette, l.stage as u8, l.wear, l.pick, l.mud, l.ill).hash(&mut h);
        if self.pet.stage() == "egg" {
            self.pet.f("age").min(EGG_TIME).to_bits().hash(&mut h);
        }
        (self.geo.w, self.geo.h, self.geo.p, self.geo.bub_h).hash(&mut h);
        (crate::basket::pet_inside(self), crate::basket::calm(self)).hash(&mut h);
        if let (Some((id, t0)), Action::Eat) = (self.food, self.body.action) {
            (id, ((now - t0) * 12.0) as i32).hash(&mut h);
        }
        for p in &self.parts {
            (p.kind, p.x, p.y).hash(&mut h);
        }
        for b in &self.bits {
            (b.x.round() as i32, b.y.round() as i32, b.c).hash(&mut h);
        }
        if let Some((t, _)) = self.board.as_ref().filter(|b| now < b.1) {
            (1, t).hash(&mut h);
        } else if let Some((t, icon, _)) = self.bubble.as_ref().filter(|b| now < b.2) {
            (2, t, icon).hash(&mut h);
        } else if let Some((icon, text, _)) = self.timers.display(blip_core::now()) {
            (3, icon, text, self.timers.active_count()).hash(&mut h);
        }
        h.finish() | 1 // never 0, which means "draw it"
    }

    // ------------------------------------------------ asked by the food and the basket
    /// The mouse has hold of it (or is about to).
    pub fn holding_pet(&self) -> bool {
        self.pressed
    }
    pub fn ringing(&self) -> bool {
        !self.alerts.is_empty()
    }
    /// It's away playing a game.
    pub fn playing(&self) -> bool {
        self.game.is_some()
    }
    /// Forget the coin or basket it was walking to.
    pub fn drop_errands(&mut self) {
        self.walking_to = None;
        if let Some(b) = self.basket.as_mut() {
            b.walking = false;
        }
    }

    /// The face to draw (`mood()` in app.py).
    fn face(&self, now: f64) -> &'static str {
        if self.pet.gone() {
            return "normal";
        }
        match self.body.action {
            Action::Held => return "held",
            Action::Unfold => return self.body.mood(now),
            Action::Fall if self.body.airborne => return if self.body.chute > 0 { "happy" } else { "held" },
            Action::Ring => return "alert",
            _ => {}
        }
        if self.pet.asleep() {
            return "sleep";
        }
        if self.body.action == Action::Eat {
            return "eat";
        }
        match self.fit {
            // "ah... ah..." with its mouth open, then eyes shut tight
            Some(("sneeze", end)) => return if end - now > 0.3 { "alert" } else { "held" },
            Some(_) => return "held",
            None => {}
        }
        if self.pet.ill() != "tummy" && (self.body.action == Action::Play || now < self.body.happy_until) {
            return "happy";
        }
        self.pet.mood()
    }

    // ------------------------------------------------ poops
    fn poop_window(&mut self, el: &ActiveEventLoop, px: f64) {
        let cv = scene::poop(self.geo.p);
        let (work, _) = platform::work_area_at(px, self.work.bottom - 2.0);
        let (x, y) = ((px - cv.w as f64 / 2.0) as i32, (work.bottom as i32) - cv.h);
        if let Some(mut w) = Overlay::new(el, cv.w, cv.h, x, y, true) {
            if self.visible() {
                w.present(&cv, x, y);
            }
            self.poops.push(PoopWin { win: w, x: px, gone_at: None });
        }
    }

    /// The game that's being played right now.
    pub fn game_on(&self) -> Option<&'static str> {
        self.game.as_ref().map(|_| self.game_id)
    }

    // ------------------------------------------------ games (add-ons, see addons.rs)
    /// Start a game: download it first if needed (it plays as soon as it's here).
    pub fn play_game(&mut self, id: &str) {
        let Some(id) = blip_core::games::game(id).map(|g| g.id) else { return };
        if !self.pet.owns(id) || self.game.is_some() || !self.pet.hatched() || self.pet.gone() {
            return;
        }
        match self.addons.state(id) {
            crate::addons::State::Ready => self.launch_game(id),
            crate::addons::State::Downloading => self.game_wanted = Some(id),
            _ => {
                self.addons.fetch(id);
                self.game_wanted = Some(id);
            }
        }
    }

    fn launch_game(&mut self, id: &'static str) {
        crate::basket::hop_out(self);
        let path = self.addons.path(id);
        // the pet's feet: the game's pet starts right there and walks over to the slingshot
        let (x, y) = (self.body.x + self.geo.w as f64 / 2.0, self.body.y + self.geo.h as f64 - 4.0);
        let left = self.pet.game_coins_left(blip_core::now());
        let sound = self.game_volume();
        let stage = if self.pet.stage() == "egg" { "baby".to_string() } else { self.pet.stage().to_string() };
        let mut c = std::process::Command::new(&path);
        c.args(["--species", self.pet.species(), "--palette", &self.pet.palette(), "--stage", &stage])
            .args(["--wear", &self.pet.wearing().join(","), "--best", &self.pet.best(id).to_string(), "--at", &format!("{x:.0},{y:.0}")])
            .args(["--coins-left", &left.to_string(), "--coins-hour", &blip_core::coins::GAME_COINS_PER_HOUR.to_string()])
            .args(["--size", &self.size().to_string(), "--keep", &self.pet.game_kept(id), "--sound", &sound.to_string()])
            .stdout(std::process::Stdio::piped())
            .stdin(std::process::Stdio::piped());
        // what's been bought for it
        let have = self.pet.parts(id);
        if !have.is_empty() {
            c.args(["--have", &have.join(",")]);
        }
        if id == "hoops" {
            c.args(["--power", &format!("{:.2}", self.cfg.v.get("hoops_power").and_then(Value::as_f64).unwrap_or(0.5))]);
        }
        if let Ok(extra) = std::env::var(format!("BLIP_{}_ARGS", id.to_uppercase())) {
            c.args(extra.split_whitespace()); // tests: --auto
        }
        match c.spawn() {
            Ok(mut ch) => {
                crate::log(&format!("{id} started"));
                let (tx, rx) = std::sync::mpsc::channel();
                if let Some(out) = ch.stdout.take() {
                    std::thread::spawn(move || {
                        use std::io::BufRead;
                        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                            if tx.send(line).is_err() {
                                break;
                            }
                        }
                    });
                }
                self.game_rx = Some(rx);
                self.game_sound = (sound, ch.stdin.take().map(blip_core::games::tell));
                self.game_coins = 0;
                self.game_end = None;
                self.game = Some(ch);
                self.game_id = id;
                self.menu = None;
            }
            Err(e) => {
                crate::log(&format!("{id} didn't start: {e}"));
                self.addons.remove(id);
            }
        }
    }

    /// What the game said: every coin as it's earned, how far it has got (to hand back the next
    /// time), and its score at the end. Once it has ended
    /// (`last`), wait for the very last of it, so no coin is lost.
    fn game_lines(&mut self, last: bool) {
        let Some(rx) = self.game_rx.as_ref() else { return };
        let mut lines: Vec<String> = rx.try_iter().collect();
        if last {
            while let Ok(l) = rx.recv_timeout(std::time::Duration::from_millis(300)) {
                lines.push(l);
            }
        }
        for l in lines {
            let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
            let coins = blip_core::games::coins_in(&v);
            if coins > 0 {
                self.game_coins += self.pet.game_coins(coins, blip_core::now());
            } else if let Some(what) = v.get("keep").and_then(Value::as_str) {
                self.pet.game_keep(self.game_id, what);
            } else if let Some(score) = v.get("score").and_then(Value::as_u64) {
                let f = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
                self.game_end = Some((score.min(9999), f("x"), f("y")));
                if let (Some(pw), "hoops") = (v.get("power").and_then(Value::as_f64), self.game_id) {
                    self.cfg.set("hoops_power", json!((pw.clamp(0.0, 1.0) * 100.0).round() / 100.0));
                }
            }
        }
    }

    /// Start a wanted game once it's downloaded; when one ends, pay out and bring the pet back.
    fn game_tick(&mut self) {
        if let Some(id) = self.game_wanted {
            match self.addons.state(id) {
                crate::addons::State::Ready => {
                    self.game_wanted = None;
                    if self.game.is_none() {
                        self.launch_game(id);
                    }
                }
                crate::addons::State::Failed(_) => self.game_wanted = None,
                _ => {}
            }
        }
        if self.game.is_none() {
            return;
        }
        self.game_lines(false);
        // a call, Do-not-disturb or the sound's own switch, in the middle of a game
        let sound = self.game_volume();
        if std::mem::replace(&mut self.game_sound.0, sound) != sound {
            if let Some(tx) = &self.game_sound.1 {
                let _ = tx.send(sound);
            }
        }
        let Some(ch) = self.game.as_mut() else { return };
        if matches!(ch.try_wait(), Ok(None)) {
            return;
        }
        // it ended: whatever it said last, then the pet comes back where the game left it
        self.game_lines(true);
        self.game = None;
        self.game_rx = None;
        self.game_sound.1 = None;
        let (score, x, y) = self.game_end.take().unwrap_or((0, f64::NAN, f64::NAN));
        let id = self.game_id;
        let best = self.pet.game_best(id, score);
        crate::log(&format!("{id} over: score {score}, +{} coins, best {}", self.game_coins, self.pet.best(id)));
        if x.is_finite() && y.is_finite() {
            let (work, scale) = platform::work_area_at(x, y);
            self.work = work;
            let g = self.geo_for(scale);
            if (g.s - self.geo.s).abs() > 0.01 {
                self.geo = g;
                self.body.scale_hint = g.s;
                self.redraw_floor();
            }
            self.body.x = x - self.geo.w as f64 / 2.0;
            self.body.y = Body::ground(&self.geo, &work);
            self.body.vx = 0.0;
            self.body.vy = 0.0;
            self.body.airborne = false;
            self.body.goal = None;
            self.body.set(Action::Idle, 1.5, self.now());
        }
        if best && score > 0 {
            self.chirp("wow", None, 3.0);
        } else if score > 0 {
            self.chirp("happy", None, 2.5);
        }
        if self.game_coins > 0 {
            self.spawn("coin", self.game_coins.min(3) as u32);
        }
        self.windows_dirty = true;
    }

    // ------------------------------------------------ coins (docs/coins.md)
    /// Coins can come right now: the feature is on, someone is at the PC, nothing fullscreen,
    /// no call, not on do-not-disturb. Checked once a second, before the pet's simulation.
    fn update_earn_ok(&mut self, now: f64) {
        if now >= self.busy_check.0 {
            self.busy_check = (now + 5.0, platform::fullscreen_busy());
        }
        let idle = platform::idle_secs();
        let away = idle > 300.0;
        self.pet.away = idle > 900.0;
        self.pet.earn_ok = self.coins_on() && self.game.is_none() && !crate::basket::pet_inside(self) && !away && !self.busy_check.1 && !self.cfg.bool("dnd") && !crate::office::in_call(self);
    }

    pub fn coins_on(&self) -> bool {
        self.cfg.v.get("coins").and_then(Value::as_bool).unwrap_or(true)
    }

    /// The pet found a coin: it lands on the taskbar next to it (at most 2 lie around; more go
    /// straight to the wallet).
    fn coin_found(&mut self, el: &ActiveEventLoop) {
        if !self.coins_on() {
            return;
        }
        if self.coins_floor.iter().filter(|c| c.gone_at.is_none()).count() >= 2 || !self.visible() {
            self.pet.add_coins(1);
            self.spawn("coin", 1);
            return;
        }
        let s = self.geo.s;
        let center = self.body.x + self.geo.w as f64 / 2.0;
        let off = (18.0 + self.pet.rng.f() * 16.0) * s;
        let side = if self.pet.rng.f() < 0.5 { -1.0 } else { 1.0 };
        let (work, _) = platform::work_area_at(center, self.work.bottom - 2.0);
        let x = (center + side * off).clamp(work.left + 24.0 * s, work.right - 24.0 * s);
        let cv = coin_canvas(self.geo.p, 0.0);
        let (wx, wy) = ((x - cv.w as f64 / 2.0) as i32, work.bottom as i32 - cv.h);
        if let Some(mut w) = Overlay::new(el, cv.w, cv.h, wx, wy, true) {
            w.present(&cv, wx, wy);
            let now = self.now();
            self.next_coin_uid += 1;
            let pick_at = now + 20.0 + self.pet.rng.f() * 40.0;
            crate::log(&format!("coin dropped at {x:.0}"));
            self.coins_floor.push(CoinWin { win: w, x, uid: self.next_coin_uid, pick_at, gone_at: None });
        }
    }

    /// A coin on the taskbar is picked up (by the pet walking over, or a click).
    fn collect_coin(&mut self, i: usize, by_pet: bool) {
        if self.coins_floor[i].gone_at.is_some() {
            return;
        }
        let now = self.now();
        self.coins_floor[i].gone_at = Some(now);
        self.pet.add_coins(1);
        crate::log(&format!("coin collected by {}", if by_pet { "pet" } else { "click" }));
        if by_pet {
            self.spawn("coin", 1);
        } else {
            self.play_sound("pop", false);
        }
        self.menu_dirty();
    }

    /// Coins on the taskbar: the pet wanders over to pick them up; picked-up ones lift and fade.
    fn coin_tick(&mut self, now: f64) {
        // off (or hidden): whatever lies around goes to the wallet quietly
        if !self.coins_on() || !self.visible() {
            let n = self.coins_floor.iter().filter(|c| c.gone_at.is_none()).count() as u64;
            if n > 0 {
                self.pet.add_coins(n);
            }
            self.coins_floor.clear();
            self.walking_to = None;
            return;
        }
        // arrived at a coin
        if std::mem::take(&mut self.body.arrived) {
            if let Some(uid) = self.walking_to.take() {
                if let Some(i) = self.coins_floor.iter().position(|c| c.uid == uid) {
                    self.collect_coin(i, true);
                }
            }
        }
        // the walk got interrupted (grabbed, eating, asleep...)
        if self.walking_to.is_some() && self.body.action != Action::Walk {
            self.walking_to = None;
            self.body.goal = None;
        }
        // go and pick one up
        let free = matches!(self.body.action, Action::Idle | Action::Walk) && !self.body.airborne && self.body.goal.is_none() && !crate::basket::pet_inside(self);
        if self.walking_to.is_none() && free && self.pet.hatched() && !self.pet.asleep() && !self.pet.gone() {
            if let Some(c) = self.coins_floor.iter().find(|c| c.gone_at.is_none() && now >= c.pick_at) {
                let (lo, hi) = Body::bounds(&self.geo, &self.work);
                self.body.goal = Some((c.x - self.geo.w as f64 / 2.0).clamp(lo, hi));
                self.walking_to = Some(c.uid);
                self.body.set(Action::Walk, 30.0, now);
            }
        }
        // picked-up coins: rise and fade for a moment, then go
        const DUR: f64 = 0.5;
        let p = self.geo.p;
        let mut i = 0;
        while i < self.coins_floor.len() {
            let Some(t0) = self.coins_floor[i].gone_at else {
                i += 1;
                continue;
            };
            let t = (now - t0) / DUR;
            if t >= 1.0 {
                self.coins_floor.remove(i);
                continue;
            }
            let cv = coin_canvas(p, t);
            let c = &mut self.coins_floor[i];
            let (x, y) = (c.win.x, c.win.y);
            c.win.present(&cv, x, y);
            i += 1;
        }
    }

    /// Time to dig: swing the pickaxe for a few seconds where it stands, then the coins go to
    /// the wallet. If it can't dig right now (in the air, eating...), they go in quietly.
    fn start_dig(&mut self, coins: u64, find: Option<&'static str>, now: f64) {
        if !self.coins_on() {
            return;
        }
        let can = matches!(self.body.action, Action::Idle | Action::Walk) && !self.body.airborne && self.visible() && self.walking_to.is_none();
        self.pending_dig = Some((coins, find));
        if can {
            self.body.goal = None;
            self.body.set(Action::Dig, 3.0, now);
            crate::log(&format!("dig starts: {coins} coins, find {find:?}"));
        } else {
            crate::log(&format!("dig without the swing: action {:?} airborne {}", self.body.action, self.body.airborne));
            self.finish_dig();
        }
    }

    fn finish_dig(&mut self) {
        let Some((coins, find)) = self.pending_dig.take() else { return };
        self.pet.add_coins(coins);
        self.spawn("coin", (1 + coins / 3).min(3) as u32);
        crate::log(&format!("dig done: +{coins}, wallet {}", self.pet.coins()));
        if let Some(f) = find {
            self.pet.add_find(f);
            self.board(&format!("Found: {}!", blip_core::coins::find_name(f)), 4.0);
            self.chirp("wow", None, 2.5);
        }
        self.menu_dirty();
    }

    fn menu_dirty(&mut self) {
        self.windows_dirty = true;
    }

    /// Poops being picked up: rise, dissolve and sparkle for half a second, then go.
    fn poop_tick(&mut self, now: f64) {
        const DUR: f64 = 0.55;
        let p = self.geo.p;
        let mut i = 0;
        while i < self.poops.len() {
            let Some(t0) = self.poops[i].gone_at else {
                i += 1;
                continue;
            };
            let t = (now - t0) / DUR;
            if t >= 1.0 {
                self.poops.remove(i);
                continue;
            }
            let base = scene::poop(p);
            let mut cv = blip_ui::Canvas::new(base.w, base.h);
            let lift = (t * 2.0 * p as f64) as i32;
            for (y, row) in blip_pet::sprites::POOP.iter().enumerate() {
                for (x, ch) in row.chars().enumerate() {
                    let c = match ch {
                        'o' => blip_pet::sprites::col::OUT,
                        'b' => blip_pet::sprites::col::POOP,
                        _ => continue,
                    };
                    // each cell vanishes at its own moment
                    let h = ((x * 37 + y * 61 + 11) % 97) as f64 / 97.0;
                    if h < t * 1.3 {
                        continue;
                    }
                    let (cx, cy) = (x as i32 * p, y as i32 * p - lift);
                    cv.rect(cx, cy, cx + p, cy + p, c);
                }
            }
            // sparkles at the corners, growing then fading
            let k = if t < 0.5 { t * 2.0 } else { 2.0 - t * 2.0 };
            let arm = ((k * 1.5).round() as i32).max(0);
            for (sx, sy) in [(1, 1), (6, 0), (0, 4), (7, 3)] {
                let (cx, cy) = (sx * p, sy * p);
                cv.rect(cx, cy, cx + p, cy + p, 0xfff1a8);
                for d in 1..=arm {
                    for (dx, dy) in [(d, 0), (-d, 0), (0, d), (0, -d)] {
                        let (x, y) = (cx + dx * p / 2, cy + dy * p / 2);
                        cv.rect(x, y, x + (p / 2).max(1), y + (p / 2).max(1), 0xffffff);
                    }
                }
            }
            crate::shot::canvas_every("poop-vanish", &cv, 0.15);
            let pw = &mut self.poops[i];
            let (x, y) = (pw.win.x, pw.win.y);
            pw.win.present(&cv, x, y);
            i += 1;
        }
    }

    // ------------------------------------------------ ringing
    pub fn start_alert(&mut self, key: &str, sound: &'static str, dash: bool) {
        crate::basket::hop_out(self); // something's ringing: out it comes to tell you
        self.alerts.retain(|(k, _)| k != key);
        self.alerts.push((key.to_string(), sound));
        self.play_sound(sound, true);
        if !self.pet.st.get("visible").and_then(Value::as_bool).unwrap_or(true) {
            self.temp_shown = true; // hidden pets pop out while something rings
        }
        if self.pet.asleep() && !self.pet.gone() {
            self.pet.set("asleep", json!(false));
        }
        if dash {
            self.body.ring_target = Some((self.work.left + self.work.right) / 2.0 - self.geo.w as f64 / 2.0);
        }
        if self.pet.hatched() && self.body.action != Action::Held {
            self.food = None;
            let now = self.now();
            self.body.set(Action::Ring, 1e18, now);
            self.body.jump();
        }
    }

    pub fn stop_alert(&mut self, key: &str) {
        let before = self.alerts.len();
        self.alerts.retain(|(k, _)| k != key);
        if self.alerts.len() == before {
            return;
        }
        if let Some((_, s)) = self.alerts.last().cloned() {
            self.play_sound(s, true);
        } else {
            self.sound.stop();
            self.body.ring_target = None;
            if self.body.action == Action::Ring {
                let now = self.now();
                self.body.set(Action::Idle, 1.0, now);
            }
            self.temp_shown = false;
        }
    }

    pub fn show_card(&mut self, el: &ActiveEventLoop, c: ShowCard) {
        let now = self.now();
        self.cards.show(el, &mut self.fonts, self.geo.s, now, c);
    }

    fn timer_fired(&mut self, el: &ActiveEventLoop, it: &timers::Item) {
        let iid = timers::id(it).to_string();
        let key = format!("tm:{iid}");
        let label = timers::label(it).to_string();
        let (title, icon, body, buttons, kind) = if timers::kind(it) == "timer" {
            let dur = it.get("dur").and_then(Value::as_f64).unwrap_or(0.0);
            (
                "Time's up!",
                "hourglass",
                format!("{}Your {} timer is done.", if label.is_empty() { String::new() } else { format!("{label}\n") }, clock::fmt_clock(dur, true)),
                vec![("Stop".into(), String::new()), ("+5 min".into(), format!("timer:300:{label}"))],
                "timer",
            )
        } else {
            let (hh, mm) = (it.get("hh").and_then(Value::as_u64).unwrap_or(0), it.get("mm").and_then(Value::as_u64).unwrap_or(0));
            (
                "Alarm",
                "bell",
                format!("{}It's {hh:02}:{mm:02}.", if label.is_empty() { String::new() } else { format!("{label}\n") }),
                vec![("Stop".into(), String::new()), ("Snooze 5".into(), format!("snooze:{iid}:5")), ("Snooze 10".into(), format!("snooze:{iid}:10"))],
                "alarm",
            )
        };
        self.start_alert(&key, "alarm", false);
        let close = format!("stop-alert:{key}");
        self.show_card(el, ShowCard { key: &key, title, body: &body, kind, icon: Some(icon), buttons, timeout: Some(180.0), on_close: &close, slider: None });
    }

    fn reminder_fired(&mut self, el: &ActiveEventLoop, n: &notes::Note) {
        let nid = notes::id(n).to_string();
        let key = format!("note:{nid}");
        self.start_alert(&key, "alarm", false);
        self.board("Reminder!", 6.0);
        let close = format!("stop-alert:{key}");
        self.show_card(el, ShowCard {
            key: &key,
            title: "Reminder",
            body: notes::text(n),
            kind: "task",
            icon: Some("bell"),
            buttons: vec![
                ("Done".into(), format!("note-done:{nid}")),
                ("10 min".into(), format!("note-snooze:{nid}:10")),
                ("1 hour".into(), format!("note-snooze:{nid}:60")),
            ],
            timeout: Some(300.0),
            on_close: &close,
            slider: None,
        });
    }

    // ------------------------------------------------ the menu
    fn build_menu(&self, kind: &str) -> Menu {
        let now = self.now();
        let s = self.geo.s;
        if kind == "feed" {
            let tiles = |treat: bool| -> Item {
                Item::Foods(
                    food::FOODS
                        .iter()
                        .filter(|f| f.treat == treat)
                        .map(|f| FoodTile {
                            id: f.id,
                            label: f.name.into(),
                            cmd: format!("food:{}", f.id),
                            mark: match self.pet.known_taste(f.id) {
                                Some(food::Taste::Love) => "heart",
                                Some(food::Taste::Yuck) => "x",
                                _ => "",
                            },
                        })
                        .collect(),
                )
            };
            let title = |t: &str| Item::Section { title: t.into(), badge: None, link: None };
            return Menu::new(None, vec![], vec![title("Meals"), tiles(false), title("Treats"), tiles(true)], s);
        }
        if kind == "timer" {
            let n = self.timers.active_count();
            let mut items: Vec<Item> = [1, 5, 10, 15, 25, 30, 45, 60]
                .iter()
                .map(|m| Item::row("hourglass", &if *m == 1 { "1 minute".to_string() } else { format!("{m} minutes") }, &format!("timer:{}:", m * 60)))
                .collect();
            items.push(Item::row("plus", "Other\u{2026}", "window:timers"));
            items.push(Item::Sep);
            items.push(Item::Row {
                icon: "gear",
                label: "All timers & alarms".into(),
                hint: if n > 0 { n.to_string() } else { String::new() },
                check: None,
                cmd: "window:timers".into(),
                enabled: true,
            });
            return Menu::new(None, vec![], items, s);
        }
        let pet = &self.pet;
        let (alive, hatched) = (!pet.gone(), pet.hatched());
        let card = PetCard {
            name: pet.s("name").to_string(),
            status: format!("{}  \u{b7}  {}", pet.stage_name(), pet.mood_word()),
            species: pet.species().to_string(),
            palette: pet.palette(),
            stage: if pet.stage() == "egg" && !pet.gone() { "egg".into() } else if pet.stage() == "egg" { "baby".into() } else { pet.stage().to_string() },
            mood: match self.face(now) {
                m @ ("happy" | "sad" | "sleep" | "sick") => m.to_string(),
                _ => "normal".into(),
            },
            bars: vec![("meal", pet.stat("full"), 0xf0a020), ("play", pet.stat("happy"), 0xef5b8b), ("moon", pet.stat("energy"), 0x6b7fd7)],
            wear: if pet.stage() == "egg" { vec![] } else { pet.wearing() },
            coins: self.coins_on().then(|| pet.coins()),
        };
        let mut care = vec![];
        if self.cfg.menu_on("care") {
            let n = pet.poops().len();
            let b = |icon: &'static str, label: String, cmd: &str, enabled: bool| CareButton { icon, label, cmd: cmd.into(), enabled };
            care = vec![
                b("meal", "Feed".into(), "menu:feed", hatched),
                b("clean", if n > 0 { format!("Clean ({n})") } else { "Clean".into() }, "care:clean", alive),
                b("moon", if pet.asleep() { "Wake".into() } else { "Sleep".into() }, "care:sleep", hatched),
            ];
            if pet.b("sick") {
                care.insert(2, b("pill", "Meds".into(), "care:meds", hatched));
            }
            // playing is throwing and petting it for real; the Play button's place is the shop
            if self.coins_on() {
                care.push(b("shop", "Shop".into(), "window:shop", true));
            }
        }
        let mut items = vec![];
        if self.cfg.menu_on("notes") {
            let pending = self.notes.pending();
            let open = self.notes.items.iter().filter(|n| !notes::done(n)).count();
            items.push(Item::Row {
                icon: "note",
                label: "Notes".into(),
                hint: if pending > 0 { format!("{pending} reminder{}", if pending == 1 { "" } else { "s" }) } else if open > 0 { open.to_string() } else { String::new() },
                check: None,
                cmd: "window:notes".into(),
                enabled: true,
            });
        }
        if self.cfg.menu_on("focus") {
            let n = self.timers.active_count();
            items.push(Item::Tools(vec![
                Tool { icon: "hourglass", label: "Timer".into(), cmd: "menu:timer".into(), badge: if n > 0 { n.to_string() } else { String::new() } },
                Tool { icon: "bell", label: "Alarm".into(), cmd: "window:alarm".into(), badge: String::new() },
                Tool { icon: "stopwatch", label: "Stopwatch".into(), cmd: "stopwatch".into(), badge: String::new() },
            ]));
        }
        let mut extra = self.office_items();
        if self.cfg.menu_on("basecamp") && crate::basecamp::connected(self) {
            let due = self.bc.items.len();
            extra.push(Item::Row {
                icon: "task",
                label: "Basecamp tasks".into(),
                hint: if due > 0 { due.to_string() } else { String::new() },
                check: None,
                cmd: "window:tasks".into(),
                enabled: true,
            });
        }
        if self.cfg.menu_on("dnd") {
            extra.push(Item::toggle("dnd", "Do not disturb", self.cfg.bool("dnd"), "dnd"));
        }
        if self.cfg.menu_on("wander") {
            extra.push(Item::toggle("walk", "Wander around", self.body.wander, "wander"));
        }
        if self.coins_on() {
            for g in blip_core::games::GAMES.iter().filter(|g| pet.owns(g.id)) {
                extra.push(Item::row(g.icon, blip_core::coins::item(g.id).map_or(g.id, |i| i.name), &format!("game:{}", g.id)));
            }
        }
        if self.cfg.menu_on("music") {
            let b = |icon: &'static str, label: &str, cmd: &str| Tool { icon, label: label.into(), cmd: cmd.into(), badge: String::new() };
            extra.push(Item::Media(vec![b("prev", "Previous", "media:prev"), b("playpause", "Play / pause", "media:play"), b("next", "Next", "media:next")]));
        }
        if self.basket.is_some() && hatched {
            if crate::basket::pet_inside(self) {
                extra.push(Item::row("basket", "Out of the basket", "basket:out"));
            } else {
                extra.push(Item::row("basket", "Into the basket", "basket:in"));
            }
        }
        if !extra.is_empty() {
            if !items.is_empty() {
                items.push(Item::Sep);
            }
            items.extend(extra);
        }
        if !items.is_empty() {
            items.push(Item::Sep);
        }
        items.push(Item::row("gear", "Settings", "window:settings"));
        if pet.gone() {
            items.push(Item::row("heart", "Hatch a new egg", "new-egg"));
        }
        items.push(Item::row("power", "Quit Blip", "quit"));
        let mut m = Menu::new(Some(card), care, items, s);
        m.card_cmd = "window:settings:pet".into();
        m
    }

    /// Colleagues on the office network / server (filled in by the network step).
    fn office_items(&self) -> Vec<Item> {
        crate::office::menu_items(self)
    }

    /// Current size of one of the app's own pop-up windows.
    pub fn overlay_size(&self, id: WindowId) -> Option<winit::dpi::PhysicalSize<u32>> {
        let w = self
            .pet_win
            .iter()
            .chain(self.menu.as_ref().map(|m| &m.win))
            .chain(self.poops.iter().map(|p| &p.win))
            .find(|w| w.id() == id)
            .map(|w| w.window.clone())
            .or_else(|| self.cards.window(id))?;
        Some(w.inner_size())
    }

    /// Run the pet's queued events that don't need the event loop (sounds, chirps, sparkles).
    pub fn flush_pet_events(&mut self) {
        let now = self.now();
        for ev in std::mem::take(&mut self.pet.events) {
            match ev {
                Ev::Chirp { mood, icon, secs } => self.chirp(mood, icon, secs),
                Ev::Spawn(k, n) => self.spawn(k, n),
                Ev::Sound(name) => self.play_sound(name, false),
                Ev::Happy(secs) => self.body.happy_until = now + secs,
                other => self.pet.events.push(other),
            }
        }
    }

    pub fn open_menu(&mut self, el: &ActiveEventLoop, at_x: f64, at_y: f64) {
        crate::log(&format!("menu opens at {at_x},{at_y}"));
        self.open_menu_kind(el, at_x, at_y, "main");
    }

    fn open_menu_kind(&mut self, el: &ActiveEventLoop, at_x: f64, at_y: f64, kind: &str) {
        self.menu = None;
        let menu = self.build_menu(kind);
        let (w, h) = menu.size();
        let (work, _) = platform::work_area_at(at_x, at_y);
        let x = ((at_x + 4.0).min(work.right - w as f64 - 4.0)).max(work.left + 4.0) as i32;
        let y = ((at_y - 20.0).min(work.bottom - h as f64 - 4.0)).max(work.top + 4.0) as i32;
        let Some(mut win) = Overlay::new(el, w, h, x, y, false) else { return };
        win.x = x;
        win.y = y;
        win.window.focus_window();
        self.menu = Some(MenuWin { win, menu, canvas: Canvas::new(w, h), had_focus: false, opened: self.now(), away_since: None, dirty: true, sticky: false, btn_was: platform::any_button_down() });
    }

    fn menu_tick(&mut self, now: f64) {
        let Some(m) = self.menu.as_mut() else { return };
        // A click anywhere outside the menu closes it. The menu often can't take focus (the pet
        // never does), so losing focus alone isn't enough: watch the mouse buttons directly.
        let down = platform::any_button_down();
        let fresh = down && !m.btn_was;
        m.btn_was = down;
        if fresh && now - m.opened > 0.15 {
            let (mx, my) = platform::cursor();
            if !m.win.contains(mx, my, 0) {
                crate::log("menu closed: click outside");
                self.menu = None;
                return;
            }
        }
        if m.sticky {
            if now - m.opened > 15.0 {
                self.menu = None;
            }
        } else if !m.had_focus {
            // Borderless windows often don't get focus on macOS: close once the pointer has
            // stayed away from the menu for a while instead.
            let (mx, my) = platform::cursor();
            if m.win.contains(mx, my, 12) {
                m.away_since = None;
            } else if m.away_since.is_none() {
                m.away_since = Some(now);
            } else if now - m.away_since.unwrap_or(now) > 3.0 && now - m.opened > 1.0 {
                self.menu = None;
                return;
            }
        }
        if let Some(m) = self.menu.as_mut() {
            if m.dirty {
                m.menu.draw(&mut m.canvas, &self.theme, &mut self.fonts);
                crate::shot::canvas("menu", &m.canvas);
                let (x, y) = (m.win.x, m.win.y);
                m.win.present(&m.canvas, x, y);
                m.dirty = false;
            }
        }
    }

    // ------------------------------------------------ events
    pub fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.menu.as_ref().map(|m| m.win.id()) == Some(id) {
            self.menu_event(el, event);
            return;
        }
        if self.cards.owns(id) {
            let outs = self.cards.event(id, &event);
            for CardOut::Run(cmd) in outs {
                self.run(el, &cmd);
            }
            return;
        }
        if let Some(i) = self.coins_floor.iter().position(|c| c.win.id() == id) {
            if let WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } = event {
                if self.walking_to == Some(self.coins_floor[i].uid) {
                    self.walking_to = None;
                    self.body.goal = None;
                }
                self.collect_coin(i, false);
            }
            return;
        }
        if crate::food::owns(self, id) {
            crate::food::event(self, el, id, &event);
            return;
        }
        if crate::basket::owns(self, id) {
            crate::basket::event(self, el, &event);
            return;
        }
        if crate::area::owns(self, id) {
            crate::area::event(self, id, &event);
            return;
        }
        if let Some(i) = self.poops.iter().position(|p| p.win.id() == id) {
            if let WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } = event {
                if self.poops[i].gone_at.is_none() {
                    let now = self.now();
                    self.poops[i].gone_at = Some(now);
                    let x = self.poops[i].x;
                    self.pet.clean_one(x);
                    self.play_sound("pop", false);
                    self.flush_events(el);
                }
            }
            return;
        }
        if self.pet_win.as_ref().map(|w| w.id()) != Some(id) {
            return;
        }
        match event {
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let (mx, my) = platform::cursor();
                crate::log(&format!("pet left press at {mx},{my} body {},{} action {:?}", self.body.x, self.body.y, self.body.action));
                if self.modifiers.control_key() && cfg!(target_os = "macos") {
                    self.open_menu(el, mx, my); // Control-click = right-click on a Mac
                    return;
                }
                self.menu = None;
                let (lx, ly) = (mx as i32 - self.body.x as i32, my as i32 - self.body.y as i32);
                let inside = |r: Option<(i32, i32, i32, i32)>| r.map_or(false, |r| r.0 <= lx && lx < r.2 && r.1 <= ly && ly < r.3);
                if inside(self.board_rect) {
                    self.board = None;
                    return;
                }
                if inside(self.sign_rect) {
                    self.want_window.push("timers".into());
                    return;
                }
                if crate::basket::pet_inside(self) {
                    return; // the basket takes it
                }
                let now = self.now();
                self.body.press(mx, my, now);
                self.pressed = true;
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                let (mx, my) = platform::cursor();
                self.open_menu(el, mx, my);
            }
            _ => {}
        }
    }

    fn menu_event(&mut self, el: &ActiveEventLoop, event: WindowEvent) {
        let Some(m) = self.menu.as_mut() else { return };
        match event {
            WindowEvent::Focused(true) => m.had_focus = true,
            WindowEvent::Focused(false) => {
                if m.had_focus && !m.sticky {
                    self.menu = None;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let hit = m.menu.hit(position.x as i32, position.y as i32);
                if hit != m.menu.hover {
                    m.menu.hover = hit;
                    m.dirty = true;
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if m.menu.hover.is_some() {
                    m.menu.hover = None;
                    m.dirty = true;
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                if let Some(cmd) = m.menu.hover.and_then(|h| m.menu.command(h)) {
                    if cmd.starts_with("media:") {
                        // music buttons leave the menu open: skip a few tracks in a row
                        self.run(el, &cmd);
                        return;
                    }
                    self.menu = None;
                    if !cmd.is_empty() {
                        self.run(el, &cmd);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.logical_key == Key::Named(NamedKey::Escape) => self.menu = None,
            _ => {}
        }
    }

    // ------------------------------------------------ commands (menu, cards, tray)
    pub fn run(&mut self, el: &ActiveEventLoop, cmd: &str) {
        let now = self.now();
        let wall = blip_core::now();
        let busy = matches!(self.body.action, Action::Eat | Action::Held | Action::Ring);
        let parts: Vec<&str> = cmd.splitn(3, ':').collect();
        match parts.as_slice() {
            ["care", what] => {
                let c = match *what {
                    "meal" | "snack" => {
                        crate::food::serve_any(self, el, *what == "snack");
                        None
                    }
                    "play" => self.pet.play(busy),
                    "meds" => self.pet.medicine(busy),
                    "sleep" => self.pet.toggle_sleep(busy),
                    _ => {
                        self.pet.clean();
                        crate::food::tidy(self);
                        None
                    }
                };
                if let Some(c) = c {
                    self.body_cmd(c, now);
                }
                self.flush_events(el);
                self.save();
            }
            ["food", id] => {
                let at = platform::cursor(); // it pops out where it was picked
                crate::food::serve(self, el, id, Some(at));
            }
            ["timer", secs, label] => {
                let secs: f64 = secs.parse().unwrap_or(300.0);
                self.start_timer(secs, label);
                self.chirp("happy", Some("hourglass"), 2.0);
            }
            ["stopwatch"] => self.start_stopwatch(""),
            ["snooze", iid, mins] => {
                let m: f64 = mins.parse().unwrap_or(5.0);
                self.timers.snooze(iid, m, wall);
            }
            ["note-done", nid] => self.notes.complete(nid, true),
            ["note-snooze", nid, mins] => {
                let m: f64 = mins.parse().unwrap_or(10.0);
                self.notes.snooze(nid, m, wall);
            }
            ["stop-alert", rest @ ..] => {
                let key = rest.join(":");
                self.stop_alert(&key);
            }
            ["menu", kind @ ("timer" | "feed")] => {
                let (mx, my) = platform::cursor();
                self.open_menu_kind(el, mx, my, kind);
            }
            ["window", rest @ ..] => self.want_window.push(rest.join(":")),
            ["dnd"] => {
                let on = !self.cfg.bool("dnd");
                self.cfg.set("dnd", json!(on));
                self.board(if on { "Do not disturb" } else { "DND off" }, 3.0);
                self.windows_dirty = true;
            }
            ["media", which] => {
                if std::env::var_os("BLIP_NO_MEDIA").is_some() {
                    crate::log(&format!("media key {which} (not sent: test)"));
                } else {
                    platform::media_key(which);
                }
            }
            ["basket", "in"] => crate::basket::go_in(self),
            ["basket", "out"] => crate::basket::hop_out(self),
            ["basket", "show"] => crate::basket::set_out(self, true),
            ["basket", "hide"] => crate::basket::set_out(self, false),
            ["area", "edit"] => {
                if self.gizmo.is_some() {
                    crate::area::close(self);
                } else {
                    crate::area::open(self, el);
                }
            }
            ["wander"] => {
                self.body.wander = !self.body.wander;
                if !self.body.wander && self.body.action == Action::Walk {
                    self.body.set(Action::Idle, 3.0, now);
                }
                self.save();
            }
            ["new-egg"] => {
                self.cards.remove("goodbye");
                crate::food::tidy(self);
                self.pet.new_egg(wall);
                self.body.set(Action::Idle, 2.0, now);
                self.flush_events(el);
                // a new pet: let them pick who hatches (the old one's kind doesn't carry over)
                if self.cfg.bool("named") {
                    self.want_window.push("newpet".into());
                }
            }
            ["game", id] => self.play_game(id),
            ["hide"] => self.set_visible(false),
            ["show"] => self.set_visible(true),
            ["quit"] => {
                self.save();
                self.quit = true;
                el.exit();
            }
            _ => {
                if crate::basecamp::run(self, el, cmd) || crate::updater::run(self, el, cmd) || crate::chat::run(self, el, cmd) {
                    return;
                }
                crate::office::run(self, el, cmd)
            }
        }
    }

    /// Run a command `secs` seconds from now.
    pub fn run_at(&mut self, secs: f64, cmd: &str) {
        let t = self.now() + secs;
        self.timed.push((t, cmd.to_string()));
    }

    /// Something got done (a Basecamp to-do): sparkles, a happy hop.
    pub fn cheer_done(&mut self) {
        self.spawn("spark", 6);
        let now = self.now();
        self.body.happy_until = now + 3.0;
        self.board("Done!", 3.0);
        self.chirp("wow", None, 3.0);
        let h = self.pet.stat("happy");
        self.pet.set_stat("happy", h + 5.0);
    }

    /// Ringing, calling or talking: not a good moment to restart for an update.
    pub fn busy_with_people(&self) -> bool {
        !self.alerts.is_empty() || crate::office::in_call(self) || crate::voice::active(self)
    }

    pub fn set_visible(&mut self, on: bool) {
        self.pet.set("visible", json!(on));
        self.temp_shown = false;
        for p in self.poops.iter_mut() {
            if on {
                // redrawn on the next frame
            } else {
                p.win.hide();
            }
        }
        if on {
            let p = self.geo.p;
            for pw in self.poops.iter_mut() {
                let cv = scene::poop(p);
                let (x, y) = (pw.win.x, pw.win.y);
                pw.win.present(&cv, x, y);
            }
            self.chirp("happy", None, 3.0);
        }
        if let Some(t) = &self.tray {
            t.show.set_checked(on);
        }
        self.save();
    }

    // ------------------------------------------------ tray / menu bar
    fn make_tray(&mut self) {
        let open = MenuItem::new("Open Blip menu", true, None);
        let show = CheckMenuItem::new("Show pet on desktop", true, self.visible(), None);
        let settings = MenuItem::new("Settings\u{2026}", true, None);
        let quit = MenuItem::new("Quit Blip", true, None);
        let menu = TrayMenu::new();
        let _ = menu.append_items(&[&open, &show, &settings, &PredefinedMenuItem::separator(), &quit]);
        let built = TrayIconBuilder::new()
            .with_tooltip("Blip")
            .with_icon(crate::tray_image(&look_of(&self.pet)))
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build();
        if let Ok(icon) = built {
            self.tray = Some(Tray { _icon: icon, open, show, settings, quit });
        }
    }

    fn tray_events(&mut self, el: &ActiveEventLoop) {
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button: TrayButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                let (mx, my) = platform::cursor();
                self.open_menu(el, mx, my);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            let Some(t) = &self.tray else { continue };
            if ev.id == *t.open.id() {
                let (mx, my) = platform::cursor();
                self.open_menu(el, mx, my);
            } else if ev.id == *t.show.id() {
                let on = t.show.is_checked();
                self.set_visible(on);
            } else if ev.id == *t.settings.id() {
                self.want_window.push("settings".into());
            } else if ev.id == *t.quit.id() {
                self.run(el, "quit");
            }
        }
    }

    // ------------------------------------------------ testing without a mouse
    fn run_demo(&mut self, el: &ActiveEventLoop, what: &str) {
        if what.contains(';') {
            for w in what.split(';') {
                self.run_demo(el, w.trim());
            }
            return;
        }
        if let Some(rest) = what.strip_prefix("at:") {
            // "at:SECONDS:command" runs the command that many seconds after start
            if let Some((secs, cmd)) = rest.split_once(':') {
                let t: f64 = secs.parse().unwrap_or(0.0);
                self.timed.push((t, cmd.to_string()));
            }
            return;
        }
        if let Some(v) = what.strip_prefix("throw:") {
            // "throw:vx:vy" (px per step), as if flung with the mouse
            let mut it = v.split(':').filter_map(|x| x.parse::<f64>().ok());
            let (vx, vy) = (it.next().unwrap_or(20.0), it.next().unwrap_or(-10.0));
            let now = self.now();
            self.body.y -= 120.0 * self.geo.s;
            if let Gesture::Thrown { ball } = self.body.fling(vx * self.geo.s, vy * self.geo.s, &self.geo, now) {
                self.pet.tossed(ball, blip_core::now());
                crate::log(&format!("thrown ball={ball} fire={} fun={:.1}", self.body.fire, self.pet.stat("happy")));
                self.flush_events(el);
            }
            return;
        }
        if let Some(step) = what.strip_prefix("ui:") {
            self.ui_script.push(step.to_string());
            return;
        }
        let (x, y) = (self.body.x + self.geo.w as f64 / 2.0, self.body.y + self.geo.h as f64 * 0.6);
        match what {
            "menu" | "timer-menu" | "feed-menu" => {
                self.open_menu_kind(el, x, y, match what {
                    "menu" => "main",
                    "feed-menu" => "feed",
                    _ => "timer",
                });
                if let Some(m) = self.menu.as_mut() {
                    m.sticky = true;
                }
            }
            "card" => {
                self.notes.add("Demo: send the invoice to Ravi", Some(blip_core::now() - 1.0), blip_core::now());
            }
            "poop" => {
                self.pet.events.push(Ev::Poop);
                self.flush_events(el);
            }
            "coin" => {
                self.pet.events.push(Ev::CoinFound);
                self.flush_events(el);
            }
            "dig" => {
                self.pet.events.push(Ev::Dig { coins: 5, find: Some("fossil") });
                self.flush_events(el);
            }
            "coins:due" => self.pet.coins_due_now(),
            "shake" => {
                // as if shaken hard once, each way
                self.shaken(1.0);
                self.shaken(-1.0);
                self.flush_events(el);
                crate::log(&format!("shaken: clean {:.0} ill '{}'", self.pet.stat("hygiene"), self.pet.ill()));
            }
            "pat" => {
                self.pet.pat(blip_core::now());
                self.flush_events(el);
                crate::log(&format!("pat: ill '{}'", self.pet.ill()));
            }
            w if w.starts_with("serve:") => crate::food::serve(self, el, &w["serve:".len()..], None),
            w if w.starts_with("food:throw:") => {
                // food:throw:ID:VX:VY
                let v: Vec<&str> = w["food:throw:".len()..].split(':').collect();
                if let [id, vx, vy] = v[..] {
                    crate::food::test_throw(self, el, id, vx.parse().unwrap_or(0.0), vy.parse().unwrap_or(0.0));
                }
            }
            w if w.starts_with("ill:") => {
                let kind = ["cold", "tummy", "itchy"].into_iter().find(|k| *k == &w["ill:".len()..]).unwrap_or("cold");
                self.pet.fall_ill(kind);
                self.next_fit = self.now() + 1.0;
                self.flush_events(el);
            }
            w if w.starts_with("stat:") => {
                // stat:NAME:VALUE
                if let Some((k, v)) = w["stat:".len()..].split_once(':') {
                    self.pet.set_stat(k, v.parse().unwrap_or(50.0));
                }
            }
            "net:log" => {
                let peers: Vec<String> = crate::office::peers(self).iter().map(|p| format!("{}({}, owns {:?})", p.name, p.id, p.owned)).collect();
                crate::log(&format!("net: {} | server {:?} | peers {peers:?}", crate::office::status(self).0, crate::office::server_status(self)));
            }
            "basket:swing" => crate::basket::test_swing(self),
            "basket:drop" => {
                // drop the pet from above the basket
                if let Some(b) = self.basket.as_ref() {
                    self.body.x = b.x - self.geo.w as f64 / 2.0;
                    self.body.y = b.y - 260.0 * self.geo.s - self.geo.h as f64;
                    self.body.vy = 0.0;
                    self.body.airborne = true;
                    let now = self.now();
                    self.body.set(Action::Fall, 1e18, now);
                }
            }
            w if w.starts_with("size:") => {
                let v: f64 = w["size:".len()..].parse().unwrap_or(1.0);
                self.set_size(v);
            }
            w if w.starts_with("area:on:") => {
                // area:on:x0,x1 (the pet's centre, on the screen it's on)
                let v: Vec<f64> = w["area:on:".len()..].split(',').filter_map(|x| x.parse().ok()).collect();
                if v.len() == 2 {
                    self.cfg.v.insert("area".into(), json!([v[0], v[1], self.work.bottom]));
                    self.cfg.set("area_on", json!(true));
                }
            }
            "area:edit" => crate::area::open(self, el),
            w if w.starts_with("pet:at:") => {
                // put the pet at x (centre), falling from a little above the ground
                let x: f64 = w["pet:at:".len()..].parse().unwrap_or(500.0);
                self.body.x = x - self.geo.w as f64 / 2.0;
                self.body.y -= 100.0 * self.geo.s;
                self.body.airborne = true;
                let now = self.now();
                self.body.set(Action::Fall, 1e18, now);
            }
            w if w.starts_with("coins:add:") => {
                let n: u64 = w["coins:add:".len()..].parse().unwrap_or(0);
                self.pet.add_coins(n);
            }
            other => self.run(el, other),
        }
    }

    pub fn shutdown(&mut self) {
        crate::area::close(self);
        if let Some(mut g) = self.game.take() {
            let _ = g.kill();
            self.game_lines(true);
        }
        crate::office::shutdown(self);
        self.save();
    }

    pub fn arc_pet_window(&self) -> Option<Arc<winit::window::Window>> {
        self.pet_win.as_ref().map(|w| w.window.clone())
    }
}
