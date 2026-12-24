//! The shop (docs/coins.md): a page of the settings window. One shelf at a time, and over it a small
//! show window, where the pet tries on what you point at. It stays calm on purpose:
//! nothing in here is ever called new, nothing runs out, and nothing asks to be bought.

use blip_core::coins::{self, Kind as It, FINDS, ITEMS};
use blip_core::games::GAMES;
use blip_core::parts::{self, Part, Slot};
use blip_pet::pixfont;
use blip_pet::sprites;
use blip_ui::theme::Theme;
use blip_ui::Canvas;
use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};
use serde_json::Value;

use crate::addons::State;
use crate::app::App;
use crate::gui::{self, c};
use crate::plasma_things::kept as plasma;
use crate::shelf::{self, Who, SCENE};
use crate::vehicles::kept as jungle;

const COIN: u32 = 0xe0a020;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Shelf {
    #[default]
    Wear,
    Games,
    /// what there is for a game
    For(&'static str),
    Tools,
    Finds,
}

/// (its shelf, its icon, what it's called, its colour)
const SHELVES: [(Shelf, &str, &str, u32); 6] = [
    (Shelf::Wear, "hat", "Wear", 0xc58be8),
    (Shelf::Games, "hoop", "Games", 0xf0a24a),
    (Shelf::For("plasma"), "bolt", "Plasma", 0x7d5cff),
    (Shelf::For("jungle"), "jeep", "Jungle drive", 0x4fa53d),
    (Shelf::Tools, "pick", "Tools", 0x5a9fd8),
    (Shelf::Finds, "gem", "Finds", 0x4fbfae),
];

/// What the page remembers while it's open.
#[derive(Default)]
pub struct Page {
    shelf: Shelf,
    /// what's in the show window: the last thing you pointed at
    look: Option<String>,
    pub err: String,
}

/// How things are with something on the shelf.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    /// it costs something. Can you have it?
    For(u64, bool),
    Yours,
    On,
    /// you have a better one
    Better,
    /// nothing to say about it
    Plain,
}

struct Tile<'a> {
    id: &'a str,
    name: &'a str,
    is: Is,
    /// how many of it, if that says something
    count: u64,
    /// what the button (left of the price) does: its label and what `act` calls it
    verb: Option<(&'a str, &'a str)>,
    /// something you don't have, as a shadow
    hidden: bool,
}

// ------------------------------------------------ painting
/// A picture as a texture of this window, made the first time it's needed.
fn texture(ui: &Ui, key: &str, make: impl FnOnce() -> Canvas) -> egui::TextureHandle {
    let id = egui::Id::unique(("shop picture", key));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let cv = make();
    let px = cv.px.iter().map(|p| Color32::from_rgba_premultiplied((p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8)).collect();
    let t = ui.ctx().load_texture(key, egui::ColorImage::new([cv.w as usize, cv.h as usize], px), egui::TextureOptions::NEAREST);
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

fn paint(ui: &Ui, t: &egui::TextureHandle, at: Rect, tint: Color32) {
    ui.painter().image(t.id(), at, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
}

fn snap(ui: &Ui, v: f32) -> f32 {
    let k = ui.ctx().pixels_per_point();
    (v * k).round() / k
}

/// The biggest cells (in whole screen pixels, `most` points at most) with which this fits.
fn fit(ui: &Ui, w: i32, h: i32, room: Vec2, most: f32) -> f32 {
    let k = ui.ctx().pixels_per_point();
    let p = (room.x / w as f32).min(room.y / h as f32).min(most);
    (p * k).floor().max(1.0) / k
}

/// A thing standing on a line, its middle at x. `shape`: only its shape, in this colour.
fn stand(ui: &Ui, id: &str, x: f32, floor: f32, room: Vec2, most: f32, shape: Option<u32>) {
    let Some(cv) = shelf::thing(id) else { return };
    let p = fit(ui, cv.w, cv.h, room, most);
    let (w, h) = (cv.w as f32 * p, cv.h as f32 * p);
    let at = Rect::from_min_size(Pos2::new(snap(ui, x - w / 2.0), snap(ui, floor - h)), Vec2::new(w, h));
    match shape {
        None => paint(ui, &texture(ui, id, || Canvas { w: cv.w, h: cv.h, px: cv.px.clone() }), at, Color32::WHITE),
        Some(col) => {
            let t = texture(ui, &format!("{id} shape"), || Canvas { w: cv.w, h: cv.h, px: cv.px.iter().map(|p| if p >> 24 > 0 { 0xffff_ffff } else { 0 }).collect() });
            paint(ui, &t, at, c(col));
        }
    }
}

fn pixels(ui: &Ui, x: f32, y: f32, text: &str, p: f32, col: Color32) -> f32 {
    for (i, ch) in text.chars().enumerate() {
        gui::paint_glyph(ui, x + i as f32 * 6.0 * p, y, pixfont::glyph(ch), p, col);
    }
    pixfont::text_width(text, 1) as f32 * p
}

fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("bold".into()))
}

/// Text in a box of this width; how high it was.
fn lines(ui: &Ui, at: Pos2, w: f32, text: &str, font: egui::FontId, col: Color32, rows: usize) -> f32 {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, col, w);
    job.wrap.max_rows = rows;
    let g = ui.painter().layout_job(job);
    let h = g.size().y;
    ui.painter().galley(at, g, col);
    h
}

/// The colour of a shelf's wall: a breath of its own colour.
fn wall(t: &Theme, tint: u32) -> u32 {
    if t.dark { gui::blend(0x33333a, tint, 0.17) } else { gui::blend(0xffffff, tint, 0.17) }
}

/// How far you've saved up for it.
fn savings(ui: &Ui, t: &Theme, r: Rect, k: f32) {
    let p = gui::px(ui, 1.0);
    gui::pixel_frame(ui, r, p, c(t.track), None);
    if k <= 0.0 {
        return;
    }
    let w = (r.width() * k.clamp(0.0, 1.0)).max(2.0 * p);
    gui::pixel_frame(ui, Rect::from_min_size(r.min, Vec2::new(snap(ui, w), r.height())), p, c(gui::blend(t.track, COIN, 0.75)), None);
}

/// A price nobody can pay yet: quiet, no button.
fn too_much(ui: &Ui, t: &Theme, r: Rect, price: u64, wallet: u64) {
    let p = gui::px(ui, 1.6);
    let n = price.to_string();
    let w = 8.0 * p + pixfont::text_width(&n, 1) as f32 * p;
    let (x, y) = (snap(ui, r.center().x - w / 2.0), snap(ui, r.min.y + 3.0));
    gui::paint_glyph(ui, x, y, pixfont::icon("coin"), p, c(gui::blend(t.surface, COIN, 0.55)));
    pixels(ui, x + 8.0 * p, y, &n, p, c(t.muted));
    let bar = Rect::from_min_size(Pos2::new(r.min.x + 10.0, snap(ui, r.max.y - 7.0)), Vec2::new(r.width() - 20.0, gui::px(ui, 4.0)));
    savings(ui, t, bar, wallet as f32 / price.max(1) as f32);
}

/// The little mark in the corner: a tick for yours, ON for on, and how many.
fn mark(ui: &Ui, t: &Theme, corner: Pos2, is: Is, count: u64) {
    let p = gui::px(ui, 1.4);
    let (text, fill, ink) = match is {
        _ if count > 0 => (format!("X{count}"), t.surface, t.ink),
        Is::On => ("ON".to_string(), t.accent, t.on_accent),
        Is::Yours => (String::new(), t.surface, t.ok),
        _ => return,
    };
    let w = if text.is_empty() { 5.0 * p } else { pixfont::text_width(&text, 1) as f32 * p } + 8.0;
    let r = Rect::from_min_size(Pos2::new(snap(ui, corner.x - w), snap(ui, corner.y)), Vec2::new(w, 7.0 * p + 6.0));
    gui::pixel_frame(ui, r, gui::px(ui, 1.0), c(fill), None);
    if text.is_empty() {
        gui::paint_glyph(ui, r.min.x + 4.0, r.min.y + 3.0, pixfont::icon("check"), p, c(ink));
    } else {
        pixels(ui, r.min.x + 4.0, r.min.y + 3.0, &text, p, c(ink));
    }
}

// ------------------------------------------------ what's what
fn who(app: &App) -> Who {
    let stage = if app.pet.stage() == "egg" { "adult" } else { app.pet.stage() };
    Who { species: app.pet.species().to_string(), palette: app.pet.palette(), stage: stage.to_string(), wear: app.pet.wearing() }
}

/// The one of a game's parts that's on in this slot. (The games remember that themselves; what's been
/// bought since is on the next time, so it is here too.)
fn part_on(app: &App, p: &Part) -> bool {
    if !app.pet.owns(p.id) {
        return false;
    }
    let line = app.pet.game_kept(p.game);
    let have = app.pet.parts(p.game).join(",");
    if p.game == "plasma" {
        let mut k = plasma::Kept::read(&line);
        k.bought(&have);
        return *k.look(p.slot) == p.n as usize;
    }
    let on = jungle::Kept::read(&line, 0, jungle::Have::read(&have)).on;
    jungle::with(on, p.slot, p.n as usize) == on
}

/// Put one of a game's parts on, or away: into what the game remembers.
fn put_part(app: &mut App, p: &Part, on: bool) {
    let line = app.pet.game_kept(p.game);
    let have = app.pet.parts(p.game).join(",");
    let n = if on { p.n as usize } else { 0 };
    let line = if p.game == "plasma" {
        let mut k = plasma::Kept::read(&line);
        k.bought(&have);
        *k.look(p.slot) = n;
        k.line()
    } else {
        // (never driven yet: this is where its jungle is made up)
        let seed = (blip_core::now() * 1000.0) as u64;
        let mut k = jungle::Kept::read(&line, seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32, jungle::Have::read(&have));
        k.on = jungle::with(k.on, p.slot, n);
        k.line()
    };
    app.pet.game_keep(p.game, &line);
}

/// The groups on a game's shelf.
const KINDS: [(Slot, &str); 8] = [
    (Slot::Glow, "Colours"),
    (Slot::Portal, "Portals"),
    (Slot::Sling, "Slingshots"),
    (Slot::Car, "Vehicles"),
    (Slot::Tyre, "Tyres"),
    (Slot::Engine, "Built in"),
    (Slot::Springs, "Built in"),
    (Slot::Paint, "Paint"),
];

/// Name, what it is, and how things stand, for the show window.
fn says(app: &App, id: &str) -> (String, String, String) {
    let wallet = app.pet.coins();
    let short = |price: u64| match price.saturating_sub(wallet) {
        0 => format!("{price} coins"),
        1 => "1 more coin and you can have it".to_string(),
        n => format!("{n} more coins and you can have it"),
    };
    if let Some(i) = FINDS.iter().find(|f| f.0 == id) {
        let n = found(app, id);
        return match n {
            0 => ("?".into(), "Turns up now and then while digging.".into(), "Not found yet".into()),
            _ => (i.1.into(), "Found while digging.".into(), if n == 1 { "One so far".into() } else { format!("{n} so far") }),
        };
    }
    if let Some(p) = parts::part(id) {
        let game = coins::item(p.game).map_or("", |i| i.name);
        let state = if part_on(app, p) {
            format!("On, the next time you play {game}")
        } else if app.pet.owns(id) {
            "Yours".into()
        } else if !app.pet.owns(p.game) {
            format!("For {game}. That comes first")
        } else {
            short(p.price)
        };
        return (p.name.into(), p.about.into(), state);
    }
    let Some(it) = coins::item(id) else { return Default::default() };
    let mut about = it.about.to_string();
    let state = match it.kind {
        It::Head | It::Face if app.pet.wearing().iter().any(|w| w == id) => "On".into(),
        It::Pick(n) => {
            about = format!("Digs up {} coins about every 25 minutes, while your pet is well and you're at your PC.", coins::dig_yield(n));
            match app.pet.pick() {
                now if now == n => "Yours".into(),
                now if now > n => "There's a better one already".into(),
                _ => short(it.price),
            }
        }
        It::Pill => match app.pet.pills(id) {
            0 => short(it.price),
            n => format!("You have {n}"),
        },
        _ if app.pet.owns(id) => "Yours".into(),
        _ => short(it.price),
    };
    (it.name.into(), about, state)
}

fn found(app: &App, id: &str) -> u64 {
    app.pet.finds().get(id).and_then(Value::as_u64).unwrap_or(0)
}

// ------------------------------------------------ the page
pub fn page(ui: &mut Ui, t: &Theme, app: &mut App, s: &mut Page) {
    let mut act: Option<(String, String)> = None;
    let all = ui.available_rect_before_wrap();
    head(ui, t, app);
    // (in a low window all of it scrolls)
    if all.height() < 430.0 {
        egui::ScrollArea::vertical().id_salt("shop").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 8.0);
            tabs(ui, t, s);
            front(ui, t, app, s);
            shelves(ui, t, app, s, &mut act);
        });
    } else {
        let w = ui.available_width() - 8.0;
        ui.scope(|ui| {
            ui.set_max_width(w);
            tabs(ui, t, s);
            front(ui, t, app, s);
        });
        egui::ScrollArea::vertical().id_salt(format!("shop {:?}", s.shelf)).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 8.0);
            shelves(ui, t, app, s, &mut act);
        });
    }
    if let Some((verb, id)) = act {
        s.err.clear();
        if let Err(e) = done(app, &verb, &id) {
            s.err = e;
        }
        app.flush_pet_events();
    }
}

/// What a click does.
fn done(app: &mut App, verb: &str, id: &str) -> Result<(), String> {
    match verb {
        "buy" => {
            if crate::office::on_its_way(app, id) {
                return Err("It's on its way: a buddy is swapping it with you".into());
            }
            app.pet.buy(id)?;
            if coins::item(id).map(|i| i.kind) == Some(It::Game) {
                app.addons.fetch(id); // only now: nobody else downloads it
            }
        }
        "play" => app.play_game(id),
        "fetch" => app.addons.fetch(id),
        "show" | "hide" => crate::basket::set_out(app, verb == "show"),
        "use" => return app.pet.use_pill(id),
        "wear" => app.pet.wear(id),
        "off" => app.pet.take_off(if coins::item(id).map(|i| i.kind) == Some(It::Face) { "face" } else { "head" }),
        "put" | "away" => {
            if let Some(p) = parts::part(id).filter(|p| app.pet.owns(p.id)) {
                put_part(app, p, verb == "put");
            }
        }
        _ => {}
    }
    Ok(())
}

/// The name over the door, and what's in your purse.
fn head(ui: &mut Ui, t: &Theme, app: &App) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
    let p = gui::px(ui, 2.0);
    gui::paint_glyph(ui, r.min.x, r.center().y - 3.5 * p, pixfont::icon("shop"), p, c(t.accent));
    ui.painter().text(Pos2::new(r.min.x + 5.0 * p + 10.0, r.center().y), egui::Align2::LEFT_CENTER, "Shop", bold(18.0), c(t.ink));
    let n = app.pet.coins().to_string();
    let w = 8.0 * p + pixfont::text_width(&n, 1) as f32 * p + 20.0;
    let box_ = Rect::from_min_max(Pos2::new(snap(ui, r.max.x - 8.0 - w), r.min.y + 2.0), Pos2::new(r.max.x - 8.0, r.max.y - 4.0));
    gui::pixel_frame(ui, box_, p, c(t.tile), Some(c(t.line)));
    let y = snap(ui, box_.center().y - 3.5 * p);
    gui::paint_glyph(ui, box_.min.x + 10.0, y, pixfont::icon("coin"), p, c(COIN));
    pixels(ui, box_.min.x + 10.0 + 8.0 * p, y, &n, p, c(t.ink));
    let why = app.pet.paused_why;
    let resp = ui.interact(box_, ui.make_persistent_id("purse"), Sense::hover());
    resp.on_hover_text(if why.is_empty() { "Coins are coming in.".to_string() } else { format!("Coins are resting for now ({why}).") });
}

/// The show window. What you point at is in it, and what can be worn, the pet has on.
fn front(ui: &mut Ui, t: &Theme, app: &App, s: &Page) {
    let tint = SHELVES.iter().find(|x| x.0 == s.shelf).map_or(t.accent, |x| x.3);
    if s.shelf == Shelf::Games {
        // (the games have a picture of their own)
        if !s.err.is_empty() {
            gui::colored(ui, &s.err, t.danger, 12.5);
        }
        return;
    }
    let w = ui.available_width();
    let small = w < 330.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, if small { 128.0 } else { 158.0 }), Sense::hover());
    let p = gui::px(ui, 2.0);
    gui::pixel_frame(ui, r, p, c(wall(t, tint)), Some(c(gui::blend(t.line, tint, 0.35))));
    // the awning
    let (cloth, light) = (gui::blend(tint, t.bg, if t.dark { 0.25 } else { 0.1 }), if t.dark { 0xd8d4e4 } else { 0xffffff });
    let n = ((r.width() - 2.0 * p) / 16.0).round().max(1.0);
    let each = (r.width() - 2.0 * p) / n;
    for i in 0..n as i32 {
        let (x0, x1) = (snap(ui, r.min.x + p + i as f32 * each), snap(ui, r.min.x + p + (i + 1) as f32 * each));
        let col = c(if i % 2 == 0 { cloth } else { light });
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x0, r.min.y + p), Pos2::new(x1, r.min.y + p + 8.0)), 0.0, col);
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x0 + p, r.min.y + p + 8.0), Pos2::new(x1 - p, r.min.y + 2.0 * p + 8.0)), 0.0, col);
    }
    // the pedestal
    let stage = if small { 104.0 } else { (r.width() * 0.4).min(190.0) };
    let (cx, floor) = (snap(ui, r.min.x + 10.0 + stage / 2.0), snap(ui, r.max.y - 16.0));
    let stone = gui::blend(wall(t, tint), t.ink, if t.dark { 0.16 } else { 0.12 });
    let half = stage / 2.0 - 12.0;
    gui::pixel_frame(ui, Rect::from_min_max(Pos2::new(cx - half, floor), Pos2::new(cx + half, floor + 5.0)), p, c(gui::blend(stone, 0xffffff, if t.dark { 0.1 } else { 0.5 })), None);
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(cx - half + 4.0, floor + 5.0), Pos2::new(cx + half - 4.0, r.max.y - p)), 0.0, c(stone));

    let look = s.look.as_deref();
    let kind = look.and_then(coins::item).map(|i| i.kind);
    let room = Vec2::new(stage - 8.0, floor - r.min.y - 20.0);
    match (look, kind) {
        (Some(id), None | Some(It::Pill | It::Thing)) => {
            let hidden = FINDS.iter().any(|f| f.0 == id) && found(app, id) == 0;
            stand(ui, id, cx, floor, room, 4.0, hidden.then(|| gui::blend(wall(t, tint), t.ink, 0.22)));
        }
        _ => {
            // the pet: it only moves while it's trying something on
            let frame = if look.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                (ui.input(|i| i.time) * 4.0) as u32
            } else {
                1
            };
            let mut who = who(app);
            if let (Some(id), Some(k @ (It::Head | It::Face))) = (look, kind) {
                who.wear.retain(|w| coins::item(w).map(|i| i.kind) != Some(k));
                who.wear.push(id.to_string());
            }
            let mut g = who.standing("happy", if look.is_some() { frame } else { 1 }, 0);
            // (its middle stays where it is, whatever it holds)
            let (bx, _, bw, _) = blip_ui::sprite_bounds(&g);
            let mid = bx as f32 + bw as f32 / 2.0;
            if let Some(It::Pick(tier)) = kind {
                sprites::add_pickaxe(&mut g, &who.look("happy", frame, 0), tier, frame / 2 % 2 == 0);
            }
            let (bx, _, bw, bh) = blip_ui::sprite_bounds(&g);
            let cp = fit(ui, bw.max(26), bh.max(26), room, 4.0);
            gui::paint_sprite(ui, &g, cx - (mid - bx as f32) * cp, floor - bh as f32 * cp, cp);
        }
    }

    // what it is
    let x = cx + stage / 2.0 + 6.0;
    let tw = r.max.x - 14.0 - x;
    let mut y = r.min.y + if small { 20.0 } else { 30.0 };
    let (name, about, state) = match look {
        Some(id) => says(app, id),
        None => {
            let about = match s.shelf {
                Shelf::Wear => "Point at something, and it's tried on.",
                Shelf::Tools => "A pickaxe digs up coins now and then. The best one counts.",
                Shelf::Finds => "What has turned up while digging.",
                _ => "What you have can be put on here, or in the game.",
            };
            let why = app.pet.paused_why;
            let state = if why.is_empty() { "Coins are coming in".into() } else { format!("Coins are resting for now ({why})") };
            (app.pet.s("name").to_string(), about.to_string(), state)
        }
    };
    y += lines(ui, Pos2::new(x, y), tw, &name, bold(if small { 14.0 } else { 17.0 }), c(t.ink), 1) + 4.0;
    let soft = c(gui::blend(t.muted, t.ink, 0.35));
    y += lines(ui, Pos2::new(x, y), tw, &about, egui::FontId::proportional(12.5), soft, if small { 3 } else { 4 }) + 8.0;
    if !s.err.is_empty() {
        lines(ui, Pos2::new(x, y), tw, &s.err, egui::FontId::proportional(12.5), c(t.danger), 2);
    } else {
        lines(ui, Pos2::new(x, y), tw, &state, bold(12.5), c(if state.starts_with("On") { gui::blend(t.accent, t.ink, 0.2) } else { t.ink }), 2);
    }
    ui.add_space(8.0);
}

/// From shelf to shelf. In a narrow window only the one you're at says its name.
fn tabs(ui: &mut Ui, t: &Theme, s: &mut Page) {
    let w = ui.available_width();
    let font = bold(12.5);
    let p = gui::px(ui, 2.0);
    let icon = 5.0 * p + 18.0;
    let name = |ui: &Ui, text: &str| ui.painter().layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE).size().x + 7.0;
    let gap = 4.0;
    let all: f32 = SHELVES.iter().map(|x| icon + name(ui, x.2) + gap).sum::<f32>() - gap;
    let roomy = all <= w;
    let spare = if roomy { ((w - all) / SHELVES.len() as f32).min(10.0) } else { 0.0 };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for (shelf, glyph, text, tint) in SHELVES {
            let on = s.shelf == shelf;
            let wide = icon + if roomy || on { name(ui, text) } else { 0.0 } + spare;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(wide, 30.0), Sense::click());
            let hov = resp.hovered();
            if on || hov {
                gui::pixel_frame(ui, r, p, c(if on { wall(t, tint) } else { t.hover }), on.then(|| c(gui::blend(t.line, tint, 0.55))));
            }
            let ink = if t.dark { gui::blend(tint, 0xffffff, 0.25) } else { gui::blend(tint, 0x000000, 0.12) };
            let x = r.min.x + 9.0 + spare / 2.0;
            gui::paint_glyph(ui, snap(ui, x), snap(ui, r.center().y - 3.5 * p), pixfont::icon(glyph), p, c(if on || hov { ink } else { t.muted }));
            if roomy || on {
                ui.painter().text(Pos2::new(x + 5.0 * p + 7.0, r.center().y), egui::Align2::LEFT_CENTER, text, font.clone(), c(if on { t.ink } else { t.muted }));
            } else {
                resp.clone().on_hover_text(text);
            }
            if hov {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !on {
                s.shelf = shelf;
                s.look = None;
                s.err.clear();
            }
        }
    });
    ui.add_space(6.0);
}

fn shelves(ui: &mut Ui, t: &Theme, app: &App, s: &mut Page, act: &mut Option<(String, String)>) {
    let wallet = app.pet.coins();
    let price = |n: u64| Is::For(n, wallet >= n);
    let tint = SHELVES.iter().find(|x| x.0 == s.shelf).map_or(t.accent, |x| x.3);
    let top = ui.cursor().min;
    ui.add_space(2.0);
    match s.shelf {
        Shelf::Wear => {
            for (kind, name) in [(It::Head, "For the head"), (It::Face, "For the eyes")] {
                label(ui, t, name);
                let mut all: Vec<_> = ITEMS.iter().filter(|i| i.kind == kind).collect();
                all.sort_by_key(|i| i.price);
                let tiles = all.iter().map(|it| {
                    let on = app.pet.wearing().iter().any(|w| w == it.id);
                    let is = if on { Is::On } else if app.pet.owns(it.id) { Is::Yours } else { price(it.price) };
                    let verb = match is {
                        Is::On => Some(("Take off", "off")),
                        Is::Yours => Some(("Wear", "wear")),
                        _ => None,
                    };
                    Tile { id: it.id, name: it.name, is, count: 0, verb, hidden: false }
                });
                grid(ui, t, tint, wallet, tiles.collect(), s, act);
            }
        }
        Shelf::Games => {
            for g in &GAMES {
                game(ui, t, app, g.id, true, s, act);
            }
            game(ui, t, app, "basket", true, s, act);
        }
        Shelf::For(id) => {
            game(ui, t, app, id, false, s, act);
            let has = app.pet.owns(id);
            let mut done: Vec<&str> = vec![];
            for (_, name) in KINDS.iter().filter(|k| parts::of(id).any(|p| p.slot == k.0)) {
                if done.contains(name) {
                    continue;
                }
                done.push(name);
                label(ui, t, name);
                let mut all: Vec<_> = parts::of(id).filter(|p| KINDS.iter().any(|k| k.0 == p.slot && k.1 == *name)).collect();
                all.sort_by_key(|p| p.price);
                let tiles = all.iter().map(|p| {
                    let is = if part_on(app, p) { Is::On } else if app.pet.owns(p.id) { Is::Yours } else { Is::For(p.price, has && wallet >= p.price) };
                    let verb = match is {
                        // (while it's being played, the game has the say)
                        _ if app.game_on() == Some(id) => None,
                        Is::On => Some(("Put away", "away")),
                        Is::Yours => Some(("Use", "put")),
                        _ => None,
                    };
                    Tile { id: p.id, name: p.name, is, count: 0, verb, hidden: false }
                });
                grid(ui, t, tint, wallet, tiles.collect(), s, act);
            }
        }
        Shelf::Tools => {
            label(ui, t, "Pickaxes");
            let tier = app.pet.pick();
            let tiles = ITEMS.iter().filter_map(|it| {
                let It::Pick(n) = it.kind else { return None };
                let is = if n == tier { Is::On } else if n < tier { Is::Better } else { price(it.price) };
                Some(Tile { id: it.id, name: it.name, is, count: 0, verb: None, hidden: false })
            });
            grid(ui, t, tint, wallet, tiles.collect(), s, act);
            label(ui, t, "Pills");
            let tiles = ITEMS.iter().filter(|i| i.kind == It::Pill).map(|it| {
                let n = app.pet.pills(it.id);
                Tile { id: it.id, name: it.name, is: price(it.price), count: n, verb: (n > 0).then_some(("Use", "use")), hidden: false }
            });
            grid(ui, t, tint, wallet, tiles.collect(), s, act);
        }
        Shelf::Finds => {
            let tiles = FINDS.iter().map(|(id, name)| {
                let n = found(app, id);
                Tile { id, name: if n > 0 { name } else { "?" }, is: Is::Plain, count: n, verb: None, hidden: n == 0 }
            });
            grid(ui, t, tint, wallet, tiles.collect(), s, act);
        }
    }
    ui.add_space(12.0);
    // nothing pointed at any more: the show window is the pet's again
    let area = Rect::from_min_max(top, Pos2::new(ui.max_rect().max.x, ui.cursor().min.y)).intersect(ui.clip_rect());
    if !ui.input(|i| i.pointer.hover_pos()).is_some_and(|m| area.contains(m)) {
        s.look = None;
    }
}

fn label(ui: &mut Ui, t: &Theme, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    ui.painter().text(Pos2::new(r.min.x + 2.0, r.max.y - 6.0), egui::Align2::LEFT_BOTTOM, text, bold(12.5), c(t.muted));
}

/// Things side by side, as many as fit.
fn grid(ui: &mut Ui, t: &Theme, tint: u32, wallet: u64, tiles: Vec<Tile>, s: &mut Page, act: &mut Option<(String, String)>) {
    let gap = 8.0;
    let w = ui.available_width();
    // (vehicles and portals are bigger than hats)
    let big = matches!(s.shelf, Shelf::For(_));
    let least = if big && w > 330.0 { 142.0 } else { 116.0 };
    let n = ((w + gap) / (least + gap)).floor().max(1.0);
    // (a few on a wide shelf don't get any bigger than this)
    let each = ((w - (n - 1.0) * gap) / n).min(if big { 190.0 } else { 150.0 });
    let size = Vec2::new(each.floor(), if big { 160.0 } else { 148.0 });
    // (side by side a truck is bigger than a buggy)
    let room = Vec2::new(size.x - 28.0, size.y - 84.0);
    let same = |t: &Tile| shelf::thing(t.id).map_or(4.2, |cv| fit(ui, cv.w, cv.h, room, 4.2));
    let most = if big { tiles.iter().map(same).fold(4.2, f32::min) } else { 4.2 };
    for row in tiles.chunks(n as usize) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, size.y), Sense::hover());
        for (i, tile) in row.iter().enumerate() {
            let at = Rect::from_min_size(Pos2::new(r.min.x + i as f32 * (size.x + gap), r.min.y), size);
            if ui.is_rect_visible(at) {
                put(ui, t, tint, wallet, at, tile, most, s, act);
            }
        }
        ui.add_space(gap - ui.spacing().item_spacing.y.min(gap));
    }
}

/// One thing on the shelf.
#[allow(clippy::too_many_arguments)]
fn put(ui: &mut Ui, t: &Theme, tint: u32, wallet: u64, r: Rect, tile: &Tile, most: f32, s: &mut Page, act: &mut Option<(String, String)>) {
    let p = gui::px(ui, 2.0);
    let id = ui.make_persistent_id(("shop", tile.id));
    let over = ui.interact(r, id, Sense::hover()).hovered() || ui.rect_contains_pointer(r);
    if over {
        if s.look.as_deref() != Some(tile.id) {
            s.look = Some(tile.id.to_string());
            ui.ctx().request_repaint();
        }
    }
    let on = tile.is == Is::On;
    let line = if on { t.accent } else if over { gui::blend(t.line, tint, 0.7) } else { t.line };
    gui::pixel_frame(ui, r, p, c(t.surface), Some(c(line)));
    // its bit of shelf: the wall behind it, and the board it stands on
    let sh = Rect::from_min_max(r.min + Vec2::splat(6.0), Pos2::new(r.max.x - 6.0, r.max.y - 60.0));
    let back = wall(t, tint);
    gui::pixel_frame(ui, sh, p, c(back), None);
    let board = snap(ui, sh.max.y - 10.0);
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(sh.min.x, board), Pos2::new(sh.max.x, board + p)), 0.0, c(gui::blend(back, t.ink, 0.22)));
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(sh.min.x + p, board + p), Pos2::new(sh.max.x - p, sh.max.y)), 0.0, c(gui::blend(back, t.ink, 0.1)));
    let up = ui.ctx().animate_bool_with_time(id.with("up"), over, 0.12) * 4.0;
    let room = Vec2::new(sh.width() - 16.0, board - sh.min.y - 8.0);
    if up > 0.5 {
        // (its shadow stays on the board)
        let w = room.x * 0.4;
        ui.painter().rect_filled(Rect::from_center_size(Pos2::new(sh.center().x, board - 1.0), Vec2::new(snap(ui, w), p)), 0.0, c(gui::blend(back, t.ink, 0.14)));
    }
    stand(ui, tile.id, sh.center().x, board - up, room, most, tile.hidden.then(|| gui::blend(back, t.ink, 0.22)));
    mark(ui, t, Pos2::new(sh.max.x - 4.0, sh.min.y + 4.0), tile.is, tile.count);
    ui.painter().text(Pos2::new(r.center().x, sh.max.y + 12.0), egui::Align2::CENTER_CENTER, tile.name, bold(12.5), c(if tile.hidden { t.muted } else { t.ink }));
    // what you can do with it
    let row = Rect::from_min_max(Pos2::new(r.min.x + 8.0, r.max.y - 34.0), Pos2::new(r.max.x - 8.0, r.max.y - 8.0));
    let mut out: Option<&str> = None;
    let mut rest = row;
    if let Some((text, verb)) = tile.verb {
        let two = matches!(tile.is, Is::For(..));
        if two {
            rest.min.x = snap(ui, row.min.x + row.width() * 0.42);
        }
        let b = Rect::from_min_max(row.min, Pos2::new(if two { rest.min.x - 4.0 } else { row.max.x }, row.max.y));
        if gui::pixel_button(ui, t, b, id.with("do"), &gui::PixButton { label: text, price: None, primary: over && !on, enabled: true }) {
            out = Some(verb);
        }
    }
    match tile.is {
        Is::For(n, true) => {
            if gui::pixel_button(ui, t, rest, id.with("buy"), &gui::PixButton { label: "", price: Some(n), primary: over && tile.verb.is_none(), enabled: true }) {
                out = Some("buy");
            }
        }
        Is::For(n, false) => too_much(ui, t, rest, n, wallet),
        Is::Yours | Is::On | Is::Better if tile.verb.is_none() => {
            let text = if tile.is == Is::Better { "Yours is better" } else { "Yours" };
            ui.painter().text(row.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), c(t.muted));
        }
        Is::Plain => {
            let text = if tile.count > 0 { "On your shelf" } else { "Not found yet" };
            ui.painter().text(row.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.0), c(t.muted));
        }
        _ => {}
    }
    if let Some(v) = out {
        *act = Some((v.into(), tile.id.into()));
    }
}

/// A game (or the basket): a small scene of itself, what it is, and the way in. `more`: with a way to
/// the shelf with its things.
fn game(ui: &mut Ui, t: &Theme, app: &App, id: &'static str, more: bool, s: &mut Page, act: &mut Option<(String, String)>) {
    let Some(it) = coins::item(id) else { return };
    let wallet = app.pet.coins();
    let owned = app.pet.owns(id);
    let p = gui::px(ui, 2.0);
    let w = ui.available_width();
    let tall = w < 400.0;
    let cell = fit(ui, SCENE.0, SCENE.1, if tall { Vec2::new(w - 12.0, 160.0) } else { Vec2::new(200.0, 124.0) }, 4.0);
    let pic = Vec2::new(SCENE.0 as f32 * cell, SCENE.1 as f32 * cell);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, pic.y + if tall { 108.0 } else { 12.0 }), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let over = ui.rect_contains_pointer(r);
    gui::pixel_frame(ui, r, p, c(t.surface), Some(c(if over { gui::blend(t.line, t.accent, 0.6) } else { t.line })));
    let sh = Rect::from_min_size(r.min + Vec2::new(if tall { snap(ui, (w - pic.x) / 2.0) } else { 6.0 }, 6.0), pic);
    let who = who(app);
    let picture = texture(ui, &format!("{id} {who:?}"), || shelf::scene(id, &who));
    paint(ui, &picture, sh, Color32::WHITE);
    let out = id == "basket" && owned && crate::basket::wanted(app);
    let text = if tall { Rect::from_min_max(Pos2::new(r.min.x + 12.0, sh.max.y + 8.0), Pos2::new(r.max.x - 12.0, r.max.y - 8.0)) } else { Rect::from_min_max(Pos2::new(sh.max.x + 14.0, r.min.y + 9.0), Pos2::new(r.max.x - 12.0, r.max.y - 10.0)) };
    let mut y = text.min.y;
    if owned {
        mark(ui, t, Pos2::new(text.max.x, y + 1.0), if out { Is::On } else { Is::Yours }, 0);
    }
    y += lines(ui, Pos2::new(text.min.x, y), text.width(), it.name, bold(15.0), c(t.ink), 1) + 3.0;
    let state = app.addons.state(id);
    let about = match &state {
        State::Failed(e) if owned && id != "basket" => format!("Couldn't download it ({e})."),
        _ => it.about.to_string(),
    };
    y += lines(ui, Pos2::new(text.min.x, y), text.width(), &about, egui::FontId::proportional(12.5), c(t.muted), 2) + 3.0;
    if let Some(g) = GAMES.iter().find(|g| g.id == id).filter(|_| owned) {
        let best = app.pet.best(id);
        if best > 0 {
            let line = if g.score == "km" { format!("{best} km so far") } else { format!("{} {best}", if g.score == "best" { "Best" } else { "Level" }) };
            lines(ui, Pos2::new(text.min.x, y), text.width(), &line, bold(12.0), c(gui::blend(t.muted, t.ink, 0.4)), 1);
        }
    }
    // the buttons, along the bottom
    let wide = if tall { (text.width() - 6.0) / 2.0 } else { 104.0f32.min((text.width() - 6.0) / 2.0) };
    let b = Rect::from_min_size(Pos2::new(text.min.x, text.max.y - 27.0), Vec2::new(wide, 27.0));
    let key = ui.make_persistent_id(("shop", id));
    let (label, verb, enabled, primary) = if id == "basket" {
        if out { ("Put away", "hide", true, false) } else { ("Put out", "show", true, true) }
    } else if app.game_on() == Some(id) {
        ("Playing", "", false, false)
    } else {
        match state {
            State::Ready => ("Play", "play", app.pet.hatched(), true),
            State::Downloading => ("Getting it", "", false, false),
            _ => ("Get", "fetch", true, false),
        }
    };
    if !owned {
        if wallet >= it.price {
            if gui::pixel_button(ui, t, b, key.with("buy"), &gui::PixButton { label: "", price: Some(it.price), primary: true, enabled: true }) {
                *act = Some(("buy".into(), id.into()));
            }
        } else {
            too_much(ui, t, b, it.price, wallet);
        }
    } else if gui::pixel_button(ui, t, b, key.with("do"), &gui::PixButton { label, price: None, primary, enabled }) && !verb.is_empty() {
        *act = Some((verb.into(), id.into()));
    }
    if more && parts::of(id).next().is_some() {
        let b = b.translate(Vec2::new(wide + 6.0, 0.0));
        if gui::pixel_button(ui, t, b, key.with("more"), &gui::PixButton { label: if id == "plasma" { "Looks" } else { "Parts" }, price: None, primary: false, enabled: true }) {
            s.shelf = Shelf::For(id);
            s.look = None;
        }
    }
    ui.add_space(2.0);
}
