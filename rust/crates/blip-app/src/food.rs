//! Food as a real thing on the taskbar (docs/care.md). Pick one in the Feed menu and it pops out;
//! the pet trots over and eats it. Grab it and throw it, and the pet runs for it and jumps to
//! catch it; dangle it and the pet follows your hand. A meal it doesn't need yet stays lying there
//! for later, and a food it can't stand gets kicked away.

use blip_core::food::{self, Taste};
use blip_core::pet::BodyCmd;
use blip_pet::body::{Action, Body};
use blip_pet::sprites;
use blip_ui::{scene, Canvas};
use serde_json::{json, Value};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

use crate::app::App;
use crate::overlay::Overlay;
use crate::platform;

/// gravity, px/s² at 100%
const G: f64 = 1700.0;
/// the pet's stroll in px/s at 100% (body.rs: 1.5 px every 35 ms)
const STROLL: f64 = 43.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum St {
    Held,
    Flying,
    Rest,
}

struct Morsel {
    win: Overlay,
    canvas: Canvas,
    /// cell size it was drawn at (0 = not yet)
    drawn: i32,
    id: &'static str,
    /// its middle, screen px; velocity in px/s
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    st: St,
    since: f64,
    grab: (f64, f64),
    trail: Vec<(f64, f64, f64)>,
    bounces: u32,
    /// the pet takes notice of it after this (app time)
    notice_at: f64,
    /// thrown by hand (catching it counts), and the pet has had its jump at this throw
    thrown: bool,
    jumped: bool,
    /// kicked away once already
    refused: bool,
}

impl Morsel {
    /// Half its height on screen.
    fn half(&self, p: i32) -> f64 {
        (sprites::food_size(self.id).1 * p) as f64 / 2.0
    }
}

#[derive(Default)]
pub struct Pantry {
    out: Vec<Morsel>,
    /// the pet is after one of them
    chasing: bool,
    last: f64,
    loaded: bool,
}

impl Pantry {
    /// Something here is moving: it needs the full frame rate.
    pub fn lively(&self) -> bool {
        self.chasing || self.out.iter().any(|m| m.st != St::Rest)
    }
}

pub fn owns(app: &App, id: WindowId) -> bool {
    app.pantry.out.iter().any(|m| m.win.id() == id)
}

fn add(app: &mut App, el: &ActiveEventLoop, id: &'static str, x: f64, y: f64, vx: f64, vy: f64, st: St) -> bool {
    let p = app.geo.p;
    let (w, h) = sprites::food_size(id);
    let (w, h) = ((w + 2) * p, (h + 2) * p);
    let Some(win) = Overlay::new(el, w, h, (x - w as f64 / 2.0) as i32, (y - h as f64 / 2.0) as i32, true) else { return false };
    let now = app.now();
    app.pantry.out.push(Morsel {
        win,
        canvas: Canvas::new(1, 1),
        drawn: 0,
        id,
        x,
        y,
        vx,
        vy,
        st,
        since: now,
        grab: (0.0, 0.0),
        trail: vec![],
        bounces: 0,
        notice_at: now + 0.6,
        thrown: false,
        jumped: false,
        refused: false,
    });
    app.pantry.last = now;
    true
}

/// Out comes a food, popping up from (x, y): where the menu was clicked, or over the pet.
pub fn serve(app: &mut App, el: &ActiveEventLoop, id: &str, at: Option<(f64, f64)>) {
    let Some(f) = food::food(id) else { return };
    if !app.pet.may_feed() {
        app.flush_events(el);
        return;
    }
    if app.pantry.out.len() >= food::MAX_OUT {
        app.chirp("no", None, 2.0); // plenty lying about already
        return;
    }
    let s = app.geo.s;
    let (x, y) = at.unwrap_or((app.body.x + app.geo.w as f64 / 2.0, app.body.y + app.geo.h as f64 * 0.4));
    let (work, _) = platform::work_area_at(x, y);
    // hop off to the roomier side, so the pet has a little way to go
    let side = if x - work.left > work.right - x { -1.0 } else { 1.0 };
    let vx = side * (90.0 + app.pet.rng.f() * 170.0) * s;
    let y = y.min(work.bottom - 30.0 * s);
    let vy = -(330.0 + app.pet.rng.f() * 150.0) * s;
    if add(app, el, f.id, x, y, vx, vy, St::Flying) {
        crate::log(&format!("food {} served at {x:.0},{y:.0}", f.id));
        app.play_sound("pop", false);
    }
}

/// Any meal (or treat): Settings' Feed buttons. Never one it's known to hate.
pub fn serve_any(app: &mut App, el: &ActiveEventLoop, treat: bool) {
    let ids: Vec<&'static str> = food::FOODS.iter().filter(|f| f.treat == treat && app.pet.known_taste(f.id) != Some(Taste::Yuck)).map(|f| f.id).collect();
    let id = *app.pet.rng.pick(&ids);
    serve(app, el, id, None);
}

/// Everything lying around is cleared away (Clean, a new egg).
pub fn tidy(app: &mut App) {
    if !app.pantry.out.is_empty() {
        app.pantry.out.clear();
        store(app);
    }
}

/// Remember what's lying there for the next start.
fn store(app: &mut App) {
    let v: Vec<Value> = app.pantry.out.iter().map(|m| json!([m.x.round(), m.id])).collect();
    app.pet.set("leftovers", json!(v));
}

fn load(app: &mut App, el: &ActiveEventLoop) {
    let saved = app.pet.st.get("leftovers").and_then(Value::as_array).cloned().unwrap_or_default();
    for v in saved.iter().take(food::MAX_OUT) {
        let (Some(x), Some(f)) = (v.get(0).and_then(Value::as_f64), v.get(1).and_then(Value::as_str).and_then(food::food)) else { continue };
        let floor = platform::work_area_at(x, app.work.bottom - 2.0).0.bottom;
        let y = floor - sprites::food_size(f.id).1 as f64 * app.geo.p as f64 / 2.0;
        add(app, el, f.id, x, y, 0.0, 0.0, St::Rest);
    }
}

// ------------------------------------------------ every frame
pub fn tick(app: &mut App, el: &ActiveEventLoop) {
    if !app.pantry.loaded {
        app.pantry.loaded = true;
        load(app, el);
    }
    if app.pantry.out.is_empty() {
        stop_chasing(app);
        return;
    }
    if app.pet.gone() || app.pet.stage() == "egg" {
        tidy(app);
        return;
    }
    if !app.visible_pub() || app.playing() {
        for m in app.pantry.out.iter_mut() {
            m.win.hide();
        }
        stop_chasing(app);
        return;
    }
    let now = app.now();
    let dt = (now - app.pantry.last).clamp(0.0, 0.05);
    app.pantry.last = now;
    fly(app, now, dt);
    if !snatch(app, el, now) {
        chase(app, el, now);
    }
    draw(app);
}

fn fly(app: &mut App, now: f64, dt: f64) {
    let (p, s) = (app.geo.p, app.geo.s);
    let mut settled = false;
    let r = app.pet.rng.f();
    let lying: Vec<f64> = app.pantry.out.iter().filter(|m| m.st == St::Rest).map(|m| m.x).collect();
    for m in app.pantry.out.iter_mut() {
        let half = m.half(p);
        match m.st {
            St::Rest => {
                // follows the taskbar if it moves (or the pet's size changes)
                m.y = platform::work_area_at(m.x, m.y).0.bottom - half;
            }
            St::Held => {
                let (mx, my) = platform::cursor();
                (m.x, m.y) = (mx - m.grab.0, my - m.grab.1);
                m.trail.push((now, mx, my));
                m.trail.retain(|t| now - t.0 < 0.12);
                if !platform::left_button_down() {
                    let (a, b) = (m.trail[0], m.trail[m.trail.len() - 1]);
                    let t = (b.0 - a.0).max(0.03);
                    let v = ((b.1 - a.1) / t, (b.2 - a.2) / t);
                    let k = (3000.0 * s / v.0.hypot(v.1).max(1.0)).min(1.0);
                    (m.vx, m.vy) = (v.0 * k, v.1 * k);
                    if now - m.since < 0.25 && m.vx.hypot(m.vy) < 60.0 * s {
                        m.vy = -260.0 * s; // just a click: it hops
                    }
                    m.thrown = m.vx.hypot(m.vy) > 350.0 * s;
                    m.jumped = false;
                    m.bounces = 0;
                    m.st = St::Flying;
                    m.since = now;
                    crate::log(&format!("food {} let go at {:.0},{:.0} thrown={}", m.id, m.vx, m.vy, m.thrown));
                }
            }
            St::Flying => {
                m.vy += G * s * dt;
                m.x += m.vx * dt;
                m.y += m.vy * dt;
                let (work, _) = platform::work_area_at(m.x, m.y);
                let hw = (sprites::food_size(m.id).0 * p) as f64 / 2.0;
                if m.x - hw < work.left && crate::basket::same_screen(work.left - 4.0, m.y, &work) {
                    m.x = work.left + hw;
                    m.vx = m.vx.abs() * 0.6;
                } else if m.x + hw > work.right && crate::basket::same_screen(work.right + 4.0, m.y, &work) {
                    m.x = work.right - hw;
                    m.vx = -m.vx.abs() * 0.6;
                }
                if m.y + half >= work.bottom {
                    m.y = work.bottom - half;
                    if m.vy > 260.0 * s && m.bounces < 3 {
                        m.vy *= -0.42;
                        m.vx *= 0.65;
                        m.bounces += 1;
                        m.jumped = false;
                    } else if let Some(o) = lying.iter().find(|o| (m.x - **o).abs() < hw * 1.8) {
                        // on top of another one: it hops on past
                        let way = if m.vx != 0.0 { m.vx.signum() } else if m.x < *o { -1.0 } else { 1.0 };
                        (m.vx, m.vy, m.thrown) = (way * 130.0 * s, -210.0 * s, false);
                    } else {
                        (m.vx, m.vy) = (0.0, 0.0);
                        m.st = St::Rest;
                        m.thrown = false;
                        m.notice_at = now + 0.4 + r * 0.8;
                        settled = true;
                    }
                }
            }
        }
    }
    if settled {
        store(app);
    }
}

/// The pet's mouth on screen, and how far it can snap from there.
fn mouth(app: &App) -> (f64, f64, f64) {
    let (rx, ry) = match app.pet.stage() {
        "baby" => (5.0, 4.5),
        "child" => (7.0, 6.0),
        _ => (9.0, 7.5),
    };
    let p = app.geo.p as f64;
    (app.body.x + app.geo.w as f64 / 2.0, app.body.y + app.geo.h as f64 - (ry + 1.0) * p, (rx + 2.5) * p)
}

/// Up and about, with nothing else on its mind.
fn free(app: &App) -> bool {
    matches!(app.body.action, Action::Idle | Action::Walk) && !app.holding_pet() && !app.ringing() && !crate::basket::pet_inside(app)
}

/// Would it run and jump for this one while it's in the air or in your hand?
fn tempting(app: &mut App, i: usize) -> bool {
    let id = app.pantry.out[i].id;
    app.pet.wants(id, false) && app.pet.taste(id) != Taste::Yuck
}

/// Food flying (or dangled) close enough to its mouth is gone.
fn snatch(app: &mut App, el: &ActiveEventLoop, now: f64) -> bool {
    if !free(app) {
        return false;
    }
    let (mx, my, reach) = mouth(app);
    let near = app.pantry.out.iter().position(|m| {
        // a moment's grace, so it can be picked up from under its nose
        let up = match m.st {
            St::Held => now - m.since > 0.6,
            St::Flying => m.thrown && now - m.since > 0.12,
            St::Rest => false,
        };
        up && (m.x - mx).hypot(m.y - my) < reach
    });
    let Some(i) = near else { return false };
    if !tempting(app, i) {
        return false;
    }
    let caught = app.pantry.out[i].thrown && app.pantry.out[i].bounces == 0 || app.body.airborne;
    gulp(app, el, i, caught, now);
    true
}

/// Go after the food worth going after: in the air or your hand first, then what's lying there.
fn chase(app: &mut App, el: &ActiveEventLoop, now: f64) {
    if !free(app) || app.body.airborne {
        if !free(app) {
            stop_chasing(app);
        }
        return;
    }
    let (p, s) = (app.geo.p as f64, app.geo.s);
    let (mx, my, _) = mouth(app);
    let floor = app.work.bottom;
    let here = |x: f64, w: &blip_pet::body::Rect| x >= w.left && x <= w.right;
    // in the air or in your hand
    for i in 0..app.pantry.out.len() {
        let m = &app.pantry.out[i];
        let (st, x, y, vx, vy, jumped) = (m.st, m.x, m.y, m.vx, m.vy, m.jumped);
        // (what was only served or kicked away lands first)
        let up = if st == St::Held { now - m.since > 0.35 } else { st == St::Flying && m.thrown };
        if !up || !here(x, &app.work) || !tempting(app, i) {
            continue;
        }
        let above = my - y;
        if st == St::Held {
            // follow the hand, hopping up at it now and then
            if (x - mx).abs() < 10.0 * p && above > 4.0 * p && above < 40.0 * p && app.pet.rng.f() < 0.03 {
                app.body.jump();
            }
            go(app, x, 2.4, now);
        } else {
            // run to where it comes down, and jump to meet it
            let h = (floor - y).max(0.0);
            let t = (vy + (vy * vy + 2.0 * G * s * h).max(0.0).sqrt()) / (G * s);
            let (lo, hi) = (app.work.left, app.work.right);
            let mut tx = x + vx * t;
            if tx < lo {
                tx = lo + (lo - tx) * 0.6;
            } else if tx > hi {
                tx = hi - (tx - hi) * 0.6;
            }
            let pace = ((tx - mx).abs() / t.max(0.1) / (STROLL * s)).clamp(2.0, 6.0);
            go(app, tx, pace, now);
            if !jumped && vy > 0.0 && (x - mx).abs() < 16.0 * p && above > 9.0 * p && above < 30.0 * p {
                app.pantry.out[i].jumped = true;
                if app.pet.rng.f() < 0.85 {
                    app.body.jump();
                }
            }
        }
        return;
    }
    // lying there
    let hungry = app.pet.stat("full") < 35.0;
    let pick = (0..app.pantry.out.len())
        .filter(|&i| {
            let m = &app.pantry.out[i];
            m.st == St::Rest && now >= m.notice_at && here(m.x, &app.work) && (m.y - floor).abs() < 20.0 * p && (!m.refused || hungry) && app.pet.wants(m.id, true)
        })
        .min_by(|&a, &b| (app.pantry.out[a].x - mx).abs().total_cmp(&(app.pantry.out[b].x - mx).abs()));
    let Some(i) = pick else {
        stop_chasing(app);
        return;
    };
    // stand beside it, on the near side unless there's no room
    let x = app.pantry.out[i].x;
    let (lo, hi) = Body::bounds(&app.geo, &app.work);
    let half = app.geo.w as f64 / 2.0;
    let gap = scene::FOOD_AT as f64 * p;
    let mut side = if mx <= x { 1.0 } else { -1.0 };
    if !(lo..=hi).contains(&(x - side * gap - half)) {
        side = -side;
    }
    let stand = x - side * gap;
    if (stand - mx).abs() > 2.0 * s {
        go(app, stand, 2.0, now);
        return;
    }
    app.body.dir = side as i32;
    let id = app.pantry.out[i].id;
    if app.pet.refuses(id) {
        // off it goes
        let (a, b) = (app.pet.rng.f(), app.pet.rng.f());
        let m = &mut app.pantry.out[i];
        (m.vx, m.vy) = (side * (330.0 + 260.0 * a) * s, -(330.0 + 160.0 * b) * s);
        (m.st, m.since, m.bounces, m.refused, m.thrown) = (St::Flying, now, 1, true, false);
        stop_chasing(app);
        app.body.land = 2;
        app.flush_events(el);
        crate::log(&format!("food {id} kicked away"));
        return;
    }
    gulp(app, el, i, false, now);
}

/// Head for a spot (its middle at screen x), `hurry` times faster than a stroll.
fn go(app: &mut App, x: f64, hurry: f64, now: f64) {
    if !app.pantry.chasing {
        app.pantry.chasing = true;
        app.drop_errands();
    }
    let (lo, hi) = Body::bounds(&app.geo, &app.work);
    app.body.goal = Some((x - app.geo.w as f64 / 2.0).clamp(lo, hi));
    app.body.hurry = hurry;
    app.body.set(Action::Walk, 5.0, now);
}

fn stop_chasing(app: &mut App) {
    if std::mem::take(&mut app.pantry.chasing) {
        app.body.goal = None;
        app.body.hurry = 1.0;
        if app.body.action == Action::Walk {
            let now = app.now();
            app.body.set(Action::Idle, 1.0, now);
        }
    }
}

fn gulp(app: &mut App, el: &ActiveEventLoop, i: usize, caught: bool, now: f64) {
    let m = app.pantry.out.remove(i);
    app.pantry.chasing = false;
    app.body.goal = None;
    app.body.hurry = 1.0;
    if let Some(c @ BodyCmd::Eat { .. }) = app.pet.eat(m.id, caught) {
        app.body_cmd(c, now);
    }
    crate::log(&format!("food {} eaten caught={caught} full={:.0} happy={:.0}", m.id, app.pet.stat("full"), app.pet.stat("happy")));
    if caught {
        app.chirp("wow", None, 1.5);
    }
    app.flush_events(el);
    store(app);
    app.windows_dirty = true;
}

fn draw(app: &mut App) {
    let p = app.geo.p;
    for m in app.pantry.out.iter_mut() {
        let fresh = m.drawn != p;
        if fresh {
            let (w, h) = sprites::food_size(m.id);
            m.canvas = Canvas::new((w + 2) * p, (h + 2) * p);
            // barely-there pixels around it, so it's easy to grab (fully clear ones let clicks through)
            m.canvas.px.iter_mut().for_each(|px| *px = 0x0100_0000);
            for (x, y, c, _) in sprites::food(m.id) {
                m.canvas.rect((x + 1) * p, (y + 1) * p, (x + 2) * p, (y + 2) * p, c);
            }
            m.drawn = p;
            crate::shot::canvas(&format!("food-{}", m.id), &m.canvas);
        }
        let (x, y) = ((m.x - m.canvas.w as f64 / 2.0).round() as i32, (m.y - m.canvas.h as f64 / 2.0).round() as i32);
        if fresh {
            m.win.present(&m.canvas, x, y);
        } else {
            m.win.place(&m.canvas, x, y);
        }
    }
}

// ------------------------------------------------ mouse
pub fn event(app: &mut App, el: &ActiveEventLoop, id: WindowId, event: &WindowEvent) {
    let WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } = event else { return };
    let (mx, my) = platform::cursor();
    match button {
        MouseButton::Right => app.open_menu(el, mx, my),
        MouseButton::Left => {
            app.close_menu();
            let now = app.now();
            if let Some(m) = app.pantry.out.iter_mut().find(|m| m.win.id() == id) {
                m.grab = (mx - m.x, my - m.y);
                m.trail = vec![(now, mx, my)];
                (m.st, m.since) = (St::Held, now);
                m.refused = false;
            }
        }
        _ => {}
    }
}

/// Test hook ("food:throw:ID:VX:VY"): a throw from beside the pet, in px/s at 100%.
pub fn test_throw(app: &mut App, el: &ActiveEventLoop, id: &str, vx: f64, vy: f64) {
    let Some(f) = food::food(id) else { return };
    let s = app.geo.s;
    let (x, y) = (app.body.x + app.geo.w as f64 / 2.0 + 120.0 * s, app.work.bottom - 160.0 * s);
    if add(app, el, f.id, x, y, vx * s, vy * s, St::Flying) {
        if let Some(m) = app.pantry.out.last_mut() {
            m.thrown = true;
        }
    }
}
