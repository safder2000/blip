//! The chat window (one buddy; small until you open the conversation), the photo window and the
//! Chats list in Buddies (docs/chat.md). Data and transfers live in `chat.rs`.

use std::collections::HashMap;

use blip_ui::theme::Theme;
use egui::{Align, CornerRadius, Layout, RichText, Sense, Stroke, Ui, Vec2};
use winit::event_loop::ActiveEventLoop;

use crate::app::App;
use crate::chat::{self, Line};
use crate::gui::{self, c, Kind};

const GROUP_SECS: f64 = 300.0;
/// window sizes (logical px): the small composer, and the whole conversation
pub const COMPACT: (f64, f64) = (460.0, 172.0);
pub const EXPANDED: (f64, f64) = (460.0, 620.0);
/// photo previews in bubbles fit in this
const THUMB: (u32, u32) = (240, 200);

/// A picture ready to draw: one frame, or a GIF's frames with how long each shows.
pub struct Anim {
    frames: Vec<(egui::TextureHandle, f32)>,
    size: Vec2,
    total: f32,
}

/// Decode a picture (all frames of a GIF, up to `max_frames`), shrunk to fit `max`.
fn decode(bytes: &[u8], max: (u32, u32), max_frames: usize) -> Option<Vec<(egui::ColorImage, f32)>> {
    let fit = |img: image::DynamicImage| if img.width() > max.0 || img.height() > max.1 { img.resize(max.0, max.1, image::imageops::FilterType::Triangle) } else { img };
    let to_ci = |img: &image::DynamicImage| {
        let r = img.to_rgba8();
        egui::ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], r.as_raw())
    };
    if image::guess_format(bytes).ok() == Some(image::ImageFormat::Gif) {
        use image::AnimationDecoder;
        if let Ok(dec) = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)) {
            let mut out = vec![];
            for f in dec.into_frames().take(max_frames) {
                let Ok(f) = f else { break };
                let (n, d) = f.delay().numer_denom_ms();
                let secs = (n as f32 / d.max(1) as f32 / 1000.0).max(0.06);
                out.push((to_ci(&fit(image::DynamicImage::ImageRgba8(f.into_buffer()))), secs));
            }
            if !out.is_empty() {
                return Some(out);
            }
        }
    }
    let img = fit(image::load_from_memory(bytes).ok()?);
    Some(vec![(to_ci(&img), 0.0)])
}

fn load_anim(ctx: &egui::Context, key: &str, bytes: &[u8], max: (u32, u32), max_frames: usize) -> Option<Anim> {
    let frames = decode(bytes, max, max_frames)?;
    let size = Vec2::new(frames[0].0.size[0] as f32, frames[0].0.size[1] as f32);
    let total = frames.iter().map(|f| f.1).sum();
    let frames = frames.into_iter().enumerate().map(|(i, (img, d))| (ctx.load_texture(format!("{key}-{i}"), img, egui::TextureOptions::LINEAR), d)).collect();
    Some(Anim { frames, size, total })
}

/// Draw the right frame for now (GIFs move), `size` on screen; clickable.
fn draw_anim(ui: &mut Ui, a: &Anim, size: Vec2) -> egui::Response {
    let mut idx = 0;
    if a.frames.len() > 1 && a.total > 0.0 {
        let mut t = (ui.input(|i| i.time) as f32) % a.total;
        for (i, (_, d)) in a.frames.iter().enumerate() {
            if t < *d {
                idx = i;
                break;
            }
            t -= d;
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(a.frames[idx].1.max(0.08)));
    }
    ui.add(egui::Image::new((a.frames[idx].0.id(), size)).corner_radius(CornerRadius::same(8)).sense(Sense::click()))
}

pub struct ChatPage {
    pub pid: String,
    pub name: String,
    text: String,
    focus: bool,
    /// the first line that was unread when the window opened (the "New" divider goes above it)
    new_from: Option<String>,
    seen_count: usize,
    /// the whole conversation (else just the composer and the last line)
    pub expanded: bool,
    /// the window should become this size (logical px); the window list does it
    pub want_size: Option<(f64, f64)>,
    shown_h: f64,
    thumbs: HashMap<String, Option<Anim>>,
}

impl ChatPage {
    pub fn open(app: &mut App, pid: &str) -> ChatPage {
        let lines = chat::with_peer(app, pid);
        let new_from = lines.iter().find(|l| !l.out && !l.seen).map(|l| l.id.clone());
        let name = crate::office::peer_name(app, pid).or_else(|| lines.last().map(|l| l.name.clone())).unwrap_or_else(|| "Someone".into());
        let expanded = new_from.is_some();
        chat::mark_read(app, pid);
        let shown_h = if expanded { EXPANDED.1 } else { COMPACT.1 };
        ChatPage { pid: pid.to_string(), name, text: String::new(), focus: true, new_from, seen_count: lines.len(), expanded, want_size: None, shown_h, thumbs: HashMap::new() }
    }
}

// ---------------------------------------------------------------- times
fn local(ts: f64) -> Option<chrono::DateTime<chrono::Local>> {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(ts as i64, 0).single()
}

/// now, 4 min ago, 14:05, Yesterday 14:05, Mon 14:05, 3 Dec
pub fn when(ts: f64) -> String {
    let d = (blip_core::now() - ts).max(0.0);
    if d < 60.0 {
        return "now".into();
    }
    if d < 3600.0 {
        return format!("{} min ago", (d / 60.0) as i64);
    }
    let (Some(t), Some(now)) = (local(ts), local(blip_core::now())) else { return String::new() };
    let days = (now.date_naive() - t.date_naive()).num_days();
    match days {
        0 => t.format("%H:%M").to_string(),
        1 => t.format("Yesterday %H:%M").to_string(),
        2..=6 => t.format("%a %H:%M").to_string(),
        _ => t.format("%-d %b").to_string(),
    }
}

fn day_label(ts: f64) -> String {
    let (Some(t), Some(now)) = (local(ts), local(blip_core::now())) else { return String::new() };
    match (now.date_naive() - t.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => t.format("%a %-d %b").to_string(),
    }
}

fn same_day(a: f64, b: f64) -> bool {
    match (local(a), local(b)) {
        (Some(x), Some(y)) => x.date_naive() == y.date_naive(),
        _ => true,
    }
}

// ---------------------------------------------------------------- chat window
/// True = close the window (something was sent from the small window: it's for quick messages).
pub fn chat_ui(ui: &mut Ui, t: &Theme, app: &mut App, el: &ActiveEventLoop, s: &mut ChatPage) -> bool {
    let peer = app.office.net.as_ref().and_then(|n| n.peer(&s.pid)).filter(|_| crate::office::peers(app).iter().any(|p| p.id == s.pid));
    if let Some(p) = &peer {
        if !p.name.is_empty() {
            s.name = p.name.clone();
        }
    }
    let lines = chat::with_peer(app, &s.pid);
    if lines.len() != s.seen_count {
        s.seen_count = lines.len();
        if lines.iter().any(|l| !l.out && !l.seen) {
            chat::mark_read(app, &s.pid);
        }
    }

    // ---- header: their pet, name, status, call
    ui.horizontal(|ui| {
        let g = match &peer {
            Some(p) => gui::pet_sprite_wear(&p.species, &p.palette, &p.stage, "normal", 1, &p.wear),
            None => gui::pet_sprite("blip", "gold", "adult", "sleepy", 1),
        };
        let px = gui::px(ui, 1.5);
        gui::avatar(ui, &g, px, 30.0);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            gui::bold(ui, &s.name);
            ui.horizontal(|ui| {
                let (col, txt) = match &peer {
                    Some(p) if p.status == "busy" => (t.warn, "Do not disturb".to_string()),
                    Some(p) => (t.ok, format!("Available \u{b7} {}", if p.via == "lan" { "nearby" } else { "remote" })),
                    None => (t.off, "Offline".to_string()),
                };
                gui::dot(ui, col, 8.0);
                gui::muted(ui, t, &txt);
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let can_call = peer.is_some() && !crate::voice::active(app);
            if gui::button(ui, t, "Call", Some("phone"), Kind::Primary, true, can_call).clicked() {
                app.run(el, &format!("call:{}", s.pid));
            }
            let (label, icon, tip) = if s.expanded { ("Less", "shrink", "Back to the small window") } else { ("Chat", "grow", "Show the whole conversation") };
            if gui::button(ui, t, label, Some(icon), Kind::Soft, true, true).on_hover_text(tip).clicked() || app.office.chat.expand.remove(&s.pid) {
                s.expanded = !s.expanded;
                s.focus = true;
            }
        });
    });
    let note = app.office.chat.note.as_ref().filter(|(p, _)| *p == s.pid).map(|(_, n)| n.clone());
    let staged = app.office.chat.drafts.get(&s.pid).cloned().unwrap_or_default();
    if !s.expanded {
        // small: the last line, anything staged, the composer
        ui.add_space(6.0);
        if let Some(l) = lines.iter().rev().find(|l| l.kind != "call") {
            ui.horizontal(|ui| {
                let who = if l.out { "You".to_string() } else { l.name.clone() };
                ui.add(egui::Label::new(RichText::new(format!("{who}: {}", l.preview())).size(12.5).color(c(t.muted))).truncate());
            });
            ui.add_space(4.0);
        }
        if let Some(n) = &note {
            gui::colored(ui, n, t.danger, 12.0);
        }
        staged_row(ui, t, app, s, &staged);
        if composer(ui, t, app, el, s, peer.is_some()) {
            return true;
        }
        // size the window to what's in it
        let want = COMPACT.1 + if staged.is_empty() { 0.0 } else { 62.0 } + if note.is_some() { 20.0 } else { 0.0 } - if lines.iter().any(|l| l.kind != "call") { 0.0 } else { 22.0 };
        if (want - s.shown_h).abs() > 1.0 {
            s.shown_h = want;
            s.want_size = Some((COMPACT.0, want));
        }
        return false;
    }
    if (s.shown_h - EXPANDED.1).abs() > 1.0 {
        s.shown_h = EXPANDED.1;
        s.want_size = Some(EXPANDED);
    }
    gui::hline(ui, t);

    // ---- the lines
    let composer_h = 44.0 + if note.is_some() { 22.0 } else { 0.0 } + if staged.is_empty() { 0.0 } else { 62.0 };
    let h = (ui.available_height() - composer_h).max(80.0);
    egui::ScrollArea::vertical().id_salt("lines").max_height(h).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if lines.is_empty() {
            ui.add_space(h / 3.0);
            ui.vertical_centered(|ui| {
                gui::muted(ui, t, &format!("Say hi to {}.", s.name));
                gui::colored(ui, "Notes, voice notes, photos and files. Paste or drop them in.", t.muted, 11.5);
            });
        }
        let mut prev: Option<&Line> = None;
        for (i, l) in lines.iter().enumerate() {
            if prev.map_or(true, |p| !same_day(p.ts, l.ts)) {
                ui.add_space(8.0);
                centered_muted(ui, t, &day_label(l.ts));
                ui.add_space(6.0);
            }
            if s.new_from.as_deref() == Some(l.id.as_str()) {
                new_divider(ui, t);
            }
            let next = lines.get(i + 1);
            let grouped_with_prev = prev.map_or(false, |p| p.out == l.out && p.kind != "call" && l.ts - p.ts < GROUP_SECS && same_day(p.ts, l.ts));
            let last_of_group = next.map_or(true, |n| n.out != l.out || n.kind == "call" || n.ts - l.ts >= GROUP_SECS || !same_day(n.ts, l.ts) || s.new_from.as_deref() == Some(n.id.as_str()));
            ui.add_space(if grouped_with_prev { 2.0 } else { 8.0 });
            if l.kind == "call" {
                call_line(ui, t, l);
            } else {
                line_ui(ui, t, app, el, s, l);
                if last_of_group {
                    ui.add_space(2.0);
                    let layout = if l.out { Layout::right_to_left(Align::Min) } else { Layout::left_to_right(Align::Min) };
                    ui.with_layout(layout, |ui| {
                        ui.add_space(4.0);
                        gui::colored(ui, &when(l.ts), t.muted, 11.0);
                    });
                }
            }
            prev = Some(l);
        }
        ui.add_space(4.0);
    });

    // ---- composer
    if let Some(n) = note {
        ui.add_space(2.0);
        gui::colored(ui, &n, t.danger, 12.0);
    }
    ui.add_space(6.0);
    staged_row(ui, t, app, s, &staged);
    composer(ui, t, app, el, s, peer.is_some());
    false
}

/// What's waiting to go out with Send: small previews or file names, each with an x.
fn staged_row(ui: &mut Ui, t: &Theme, app: &mut App, s: &mut ChatPage, staged: &[chat::Staged]) {
    if staged.is_empty() {
        return;
    }
    let mut remove = None;
    egui::ScrollArea::horizontal().id_salt("staged").max_height(58.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            for st in staged {
                egui::Frame::new()
                    .fill(c(t.surface))
                    .stroke(Stroke::new(1.0, c(t.line)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let key = format!("staged-{}", st.id);
                            if st.kind == "photo" {
                                if !s.thumbs.contains_key(&key) {
                                    let a = load_anim(ui.ctx(), &key, &st.data, (96, 96), 30);
                                    s.thumbs.insert(key.clone(), a);
                                }
                            }
                            match s.thumbs.get(&key).and_then(|a| a.as_ref()) {
                                Some(a) => {
                                    let k = (44.0 / a.size.y).min(70.0 / a.size.x);
                                    draw_anim(ui, a, a.size * k);
                                }
                                None => {
                                    gui::icon(ui, if chat::is_video(&st.name) { "playtri" } else { "file" }, gui::px(ui, 2.0), c(t.accent));
                                    ui.vertical(|ui| {
                                        ui.set_max_width(120.0);
                                        ui.add(egui::Label::new(RichText::new(&st.name).size(12.0)).truncate());
                                        gui::colored(ui, &chat::size_text(st.data.len() as u64), t.muted, 11.0);
                                    });
                                }
                            }
                            if gui::icon_button(ui, t, "x").on_hover_text("Remove").clicked() {
                                remove = Some(st.id.clone());
                            }
                        });
                    });
            }
        });
    });
    if let Some(id) = remove {
        chat::unstage(app, &s.pid, &id);
        s.thumbs.remove(&format!("staged-{id}"));
    }
    ui.add_space(4.0);
}

fn centered_muted(ui: &mut Ui, t: &Theme, text: &str) {
    ui.vertical_centered(|ui| {
        gui::colored(ui, text, t.muted, 11.5);
    });
}

fn new_divider(ui: &mut Ui, t: &Theme) {
    ui.add_space(6.0);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 14.0), Sense::hover());
    let font = egui::FontId::new(11.0, egui::FontFamily::Name("bold".into()));
    let g = ui.painter().layout_no_wrap("New".into(), font, c(t.accent));
    let tw = g.size().x + 12.0;
    let y = r.center().y;
    let col = c(t.accent).gamma_multiply(0.6);
    ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(r.min.x, y), egui::pos2(r.center().x - tw / 2.0, y + 1.0)), 0.0, col);
    ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(r.center().x + tw / 2.0, y), egui::pos2(r.max.x, y + 1.0)), 0.0, col);
    ui.painter().galley(egui::pos2(r.center().x - g.size().x / 2.0, y - g.size().y / 2.0), g, c(t.accent));
    ui.add_space(2.0);
}

fn call_line(ui: &mut Ui, t: &Theme, l: &Line) {
    let who = if l.out { "You".to_string() } else { l.name.clone() };
    let mut text = l.preview();
    if text == "called you" {
        text = format!("{who} called");
    }
    ui.vertical_centered(|ui| {
        ui.horizontal(|ui| {
            // centre the row by hand: icon + text
            let font = egui::FontId::new(12.0, egui::FontFamily::Proportional);
            let full = format!("{text}  \u{b7}  {}", when(l.ts));
            let tw = ui.painter().layout_no_wrap(full.clone(), font, c(t.muted)).size().x + 14.0;
            ui.add_space(((ui.available_width() - tw) / 2.0).max(0.0));
            gui::icon(ui, "phone", gui::px(ui, 1.3), c(t.muted));
            gui::colored(ui, &full, t.muted, 12.0);
        });
    });
}

fn text_w(ui: &Ui, s: &str, size: f32, bold: bool) -> f32 {
    let fam = if bold { egui::FontFamily::Name("bold".into()) } else { egui::FontFamily::Proportional };
    ui.painter().layout_no_wrap(s.to_string(), egui::FontId::new(size, fam), egui::Color32::WHITE).size().x
}

/// How wide a bubble's inside wants to be (so short bubbles stay short on both sides).
fn bubble_width(ui: &Ui, l: &Line, st: &str, max_w: f32, preview: Option<Vec2>) -> f32 {
    let button = |label: &str| text_w(ui, label, 13.0, true) + 46.0;
    if let (Some(p), "photo") = (preview, l.kind.as_str()) {
        return p.x.max(text_w(ui, st, 11.5, false)).min(max_w);
    }
    let w = match l.kind.as_str() {
        "voice" => (28.0 + 6.0 + 26.0 * 5.0 + 12.0 + text_w(ui, &chat::clock(l.dur), 12.5, false) + 6.0).max(text_w(ui, st, 11.5, false)),
        "photo" | "file" => {
            let title = if l.kind == "photo" { "Photo".to_string() } else { l.fname.clone() };
            let top = 22.0 + text_w(ui, &title, 14.0, false).max(text_w(ui, &chat::size_text(l.size), 11.5, false));
            let btn = match (l.out, l.state.as_str()) {
                (false, "ready") => button(if l.kind == "photo" { "View" } else { "Save" }) + 8.0,
                (false, "saved") => button("Open") + button("Show") + 16.0,
                (true, "failed") => button("Retry") + 8.0,
                _ => 0.0,
            };
            top.max(btn + text_w(ui, st, 11.5, false)).max(170.0)
        }
        _ => text_w(ui, &l.text, 14.0, false) + 2.0,
    };
    w.min(max_w).max(20.0)
}

/// A bubble: mine on the right (a tint of the accent), theirs on the left (surface + line).
fn bubble<R>(ui: &mut Ui, t: &Theme, mine: bool, inner_w: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (pad_x, pad_y) = (11.0, 7.0);
    ui.horizontal(|ui| {
        if mine {
            ui.add_space((ui.available_width() - inner_w - pad_x * 2.0 - 2.0).max(0.0));
        }
        egui::Frame::new()
            .fill(c(if mine { gui::blend(t.surface, t.accent, if t.dark { 0.2 } else { 0.14 }) } else { t.surface }))
            .stroke(Stroke::new(1.0, c(if mine { gui::blend(t.surface, t.accent, if t.dark { 0.32 } else { 0.28 }) } else { t.line })))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(pad_x as i8, pad_y as i8))
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.vertical(add).inner
            })
            .inner
    })
    .inner
}

fn status(app: &App, l: &Line) -> (String, blip_pet::sprites::Color) {
    let t = &app.theme;
    if let Some(f) = app.office.chat.progress_of(&l.id) {
        let pct = (f * 100.0).round() as u32;
        return (if l.out { format!("Sending {pct}%") } else { format!("Receiving {pct}%") }, t.muted);
    }
    let s = match (l.out, l.state.as_str()) {
        (true, "sending") => "Sending\u{2026}".to_string(),
        (true, "sent") => "Sent".into(),
        (true, "played") => format!("Played by {}", l.name),
        (true, "opened") => format!("Opened by {}", l.name),
        (true, "saved") => format!("Saved by {}", l.name),
        (true, "failed") => return ("Couldn't send".into(), t.danger),
        (false, "receiving") => "Receiving\u{2026}".into(),
        (false, "ready") => String::new(),
        (false, "played") => "Played".into(),
        (false, "opened") => String::new(),
        (false, "saved") => "Saved to Downloads".into(),
        (false, "expired") => "Not saved in time".into(),
        (false, "failed") => return ("Didn't arrive".into(), t.danger),
        _ => String::new(),
    };
    (s, t.muted)
}

fn line_ui(ui: &mut Ui, t: &Theme, app: &mut App, el: &ActiveEventLoop, s: &mut ChatPage, l: &Line) {
    let mut cmd: Option<String> = None;
    let (st, st_col) = status(app, l);
    let prog = app.office.chat.progress_of(&l.id);
    let playing = app.office.chat.playing.as_ref().filter(|p| p.mid == l.id).map(|p| p.frac());
    let max_w = (ui.available_width() * 0.75).min(420.0);
    // a photo's preview, loaded once it's here (mine are kept too)
    let mut preview = None;
    if l.kind == "photo" && prog.is_none() && matches!(l.state.as_str(), "ready" | "opened" | "sent" | "sending" | "saved" | "played") {
        if !s.thumbs.contains_key(&l.id) {
            let a = std::fs::read(app.office.chat.file(&l.id)).ok().and_then(|b| load_anim(ui.ctx(), &format!("thumb-{}", l.id), &b, THUMB, 60));
            s.thumbs.insert(l.id.clone(), a);
        }
        preview = s.thumbs.get(&l.id).and_then(|a| a.as_ref()).map(|a| a.size);
    }
    let inner_w = bubble_width(ui, l, &st, max_w, preview);
    let thumbs = &s.thumbs;
    bubble(ui, t, l.out, inner_w, |ui| match l.kind.as_str() {
        "photo" if preview.is_some() => {
            if let Some(a) = thumbs.get(&l.id).and_then(|a| a.as_ref()) {
                let r = draw_anim(ui, a, a.size).on_hover_text("Open");
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    cmd = Some(format!("photo:{}", l.id));
                }
            }
            if !st.is_empty() {
                gui::colored(ui, &st, st_col, 11.5);
            }
        }
        "voice" => {
            ui.horizontal(|ui| {
                let can_play = (!l.out && l.state == "ready") || (l.out && l.state != "failed" && prog.is_none() && blip_core::now() - l.ts < 86400.0);
                if playing.is_some() {
                    if gui::icon_button(ui, t, "stop").clicked() {
                        cmd = Some("chat:stop".into());
                    }
                } else if gui::button(ui, t, "", Some("playtri"), Kind::Ghost, true, can_play).clicked() {
                    cmd = Some(format!("chat:play:{}", l.id));
                }
                let dim = !can_play && playing.is_none();
                voice_bars(ui, t, &l.id, playing.or(prog), dim);
                ui.add_space(4.0);
                gui::colored(ui, &chat::clock(l.dur), if dim { t.muted } else { t.ink }, 12.5);
            });
            if !st.is_empty() {
                gui::colored(ui, &st, st_col, 11.5);
            }
        }
        "photo" | "file" => {
            let photo = l.kind == "photo";
            ui.horizontal(|ui| {
                gui::icon(ui, if photo { "image" } else if chat::is_video(&l.fname) { "playtri" } else { "file" }, gui::px(ui, 2.0), c(t.accent));
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    let title = if photo { "Photo".to_string() } else { l.fname.clone() };
                    ui.add(egui::Label::new(RichText::new(title).size(14.0)).truncate());
                    gui::colored(ui, &chat::size_text(l.size), t.muted, 11.5);
                });
            });
            if let Some(f) = prog {
                gui::bar(ui, t, 160.0, f, t.accent);
            }
            ui.horizontal(|ui| {
                if !l.out && l.state == "ready" {
                    if photo {
                        if gui::button(ui, t, "View", Some("image"), Kind::Primary, true, true).clicked() {
                            cmd = Some(format!("photo:{}", l.id));
                        }
                    } else if gui::button(ui, t, "Save", Some("file"), Kind::Primary, true, true).clicked() {
                        cmd = Some(format!("chat:save:{}", l.id));
                    }
                }
                if !l.out && l.state == "saved" {
                    if gui::button(ui, t, "Open", Some("open"), Kind::Soft, true, true).clicked() {
                        cmd = Some(format!("chat:open:{}", l.id));
                    }
                    if gui::button(ui, t, "Show", Some("folder"), Kind::Soft, true, true).clicked() {
                        cmd = Some(format!("chat:show:{}", l.id));
                    }
                }
                if l.out && l.state == "failed" && gui::button(ui, t, "Retry", Some("reset"), Kind::Soft, true, true).clicked() {
                    cmd = Some(format!("chat:retry:{}", l.id));
                }
                if !st.is_empty() {
                    gui::colored(ui, &st, st_col, 11.5);
                }
            });
        }
        _ => {
            ui.add(egui::Label::new(RichText::new(&l.text).size(14.0)).wrap());
        }
    });
    if let Some(cmd) = cmd {
        if let Some(mid) = cmd.strip_prefix("photo:") {
            app.want_window.push(format!("photo:{mid}"));
        } else {
            app.run(el, &cmd);
        }
    }
}

/// The little level bars of a voice note; `fill` 0..1 colours them in (playing / sending).
fn voice_bars(ui: &mut Ui, t: &Theme, mid: &str, fill: Option<f32>, dim: bool) {
    let n = 26;
    let (bw, gap, h) = (3.0, 2.0, 22.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(n as f32 * (bw + gap), h), Sense::hover());
    let peaks = chat::bars(mid, n);
    let lit = fill.map(|f| (f * n as f32).round() as usize).unwrap_or(if dim { 0 } else { n });
    for (i, v) in peaks.iter().enumerate() {
        let bh = (v * h).max(3.0);
        let x = r.min.x + i as f32 * (bw + gap);
        let rect = egui::Rect::from_min_size(egui::pos2(x, r.center().y - bh / 2.0), Vec2::new(bw, bh));
        let col = if fill.is_some() {
            if i < lit { c(t.accent) } else { c(t.muted).gamma_multiply(0.45) }
        } else if dim {
            c(t.muted).gamma_multiply(0.45)
        } else {
            c(t.ink).gamma_multiply(0.8)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(1), col);
    }
}

/// The composer; true when something was sent.
fn composer(ui: &mut Ui, t: &Theme, app: &mut App, el: &ActiveEventLoop, s: &mut ChatPage, online: bool) -> bool {
    let recording = app.office.chat.rec.as_ref().map(|r| (r.pid == s.pid, r.secs(), r.level()));
    let mut sent = false;
    ui.horizontal(|ui| {
        if let Some((true, secs, level)) = recording {
            // recording: red dot, time, level, cancel / send
            let blink = (blip_core::now() * 2.0) as i64 % 2 == 0;
            gui::dot(ui, if blink { t.danger } else { gui::blend(t.danger, t.bg, 0.5) }, 10.0);
            gui::colored(ui, &format!("{} / {}", chat::clock(secs), chat::clock(chat::VOICE_MAX)), t.ink, 13.5);
            ui.add_space(6.0);
            gui::bar(ui, t, (ui.available_width() - 190.0).max(40.0), level, t.danger);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if gui::button(ui, t, "Send", Some("send"), Kind::Primary, true, online).clicked() {
                    app.run(el, &format!("chat:rec-send:{}", s.pid));
                    sent = true;
                }
                if gui::button(ui, t, "Cancel", None, Kind::Soft, true, true).clicked() {
                    app.run(el, &format!("chat:rec-cancel:{}", s.pid));
                }
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        if !online {
            gui::muted(ui, t, &format!("{} is offline, so nothing can reach them right now.", s.name));
            return;
        }
        if gui::icon_button(ui, t, "plus").on_hover_text("Add photos or files (or drop / paste them here)").clicked() {
            app.run(el, &format!("chat:pick:{}", s.pid));
        }
        let field_w = (ui.available_width() - 96.0).max(80.0);
        let r = gui::field(ui, &mut s.text, field_w, "Type a message\u{2026}", false);
        if s.focus {
            r.request_focus();
            s.focus = false;
        }
        let mut send = gui::enter_pressed(ui, &r);
        let other_rec = recording.is_some();
        if gui::button(ui, t, "", Some("mic"), Kind::Ghost, true, !other_rec).on_hover_text("Record a voice note (up to 1 minute)").clicked() {
            app.run(el, &format!("chat:rec:{}", s.pid));
        }
        let has_staged = app.office.chat.drafts.get(&s.pid).map_or(false, |d| !d.is_empty());
        let can_send = !s.text.trim().is_empty() || has_staged;
        if gui::button(ui, t, "", Some("send"), Kind::Primary, true, can_send).clicked() {
            send = true;
        }
        if send && can_send {
            let text = std::mem::take(&mut s.text);
            if !text.trim().is_empty() {
                chat::send_text(app, &s.pid, &text);
            }
            if has_staged {
                chat::send_staged(app, &s.pid);
                s.thumbs.retain(|k, _| !k.starts_with("staged-"));
            }
            s.focus = true;
            sent = true;
        }
    });
    sent
}

// ---------------------------------------------------------------- photo viewer
pub struct PhotoPage {
    pub mid: String,
    bytes: Option<Vec<u8>>,
    anim: Option<Anim>,
    from: String,
    note: String,
}

impl PhotoPage {
    pub fn open(app: &mut App, mid: &str) -> PhotoPage {
        let l = chat::lines(app).into_iter().find(|l| l.id == mid);
        let from = l.as_ref().map(|l| if l.out { "you".to_string() } else { l.name.clone() }).unwrap_or_default();
        let bytes = chat::photo_bytes(app, mid);
        let note = if bytes.is_none() { "This photo isn't here any more.".to_string() } else { String::new() };
        PhotoPage { mid: mid.to_string(), bytes, anim: None, from, note }
    }
}

pub fn photo_ui(ui: &mut Ui, t: &Theme, app: &mut App, s: &mut PhotoPage) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        gui::bold(ui, &if s.from.is_empty() { "Photo".to_string() } else { format!("Photo from {}", s.from) });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if gui::button(ui, t, "Close", None, Kind::Soft, true, true).clicked() {
                close = true;
            }
            if gui::button(ui, t, "Save", Some("file"), Kind::Soft, true, s.bytes.is_some()).clicked() {
                s.note = match chat::save_photo(app, &s.mid) {
                    Some(p) => format!("Saved to {}", p.display()),
                    None => "Couldn't save it.".into(),
                };
            }
        });
    });
    if !s.note.is_empty() {
        gui::colored(ui, &s.note, t.muted, 11.5);
    }
    ui.add_space(8.0);
    if s.anim.is_none() {
        if let Some(b) = &s.bytes {
            s.anim = load_anim(ui.ctx(), &format!("photo-{}", s.mid), b, (1600, 1600), 100);
            if s.anim.is_none() {
                s.note = "This photo couldn't be opened.".into();
                s.bytes = None;
            }
        }
    }
    if let Some(a) = &s.anim {
        let avail = ui.available_size();
        let k = (avail.x / a.size.x).min(avail.y / a.size.y).min(1.0);
        ui.vertical_centered(|ui| {
            draw_anim(ui, a, a.size * k);
        });
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    close
}

// ---------------------------------------------------------------- Buddies: chats list
pub fn chats_list(ui: &mut Ui, t: &Theme, app: &mut App, el: &ActiveEventLoop) {
    let rows = chat::chats(app);
    let peers = crate::office::peers(app);
    if rows.is_empty() {
        gui::muted(ui, t, "No chats yet. Pick someone above and say hi.");
        return;
    }
    for (l, n) in rows {
        let p = peers.iter().find(|p| p.id == l.peer);
        let name = p.map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| l.name.clone());
        let resp = egui::Frame::new()
            .fill(c(if n > 0 { t.accent_soft } else { t.surface }))
            .stroke(Stroke::new(1.0, c(t.line)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let g = match p {
                        Some(p) => gui::pet_sprite_wear(&p.species, &p.palette, &p.stage, "normal", 1, &p.wear),
                        None => gui::pet_sprite("blip", "gold", "adult", "sleepy", 1),
                    };
                    gui::avatar(ui, &g, gui::px(ui, 1.2), 26.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            gui::bold(ui, &name);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if n > 0 {
                                    pill(ui, &n.to_string());
                                }
                                gui::colored(ui, &when(l.ts), t.muted, 11.0);
                            });
                        });
                        let mut pre = l.preview();
                        if l.out && l.kind != "call" {
                            pre = format!("You: {pre}");
                        }
                        ui.add(egui::Label::new(RichText::new(pre).size(12.5).color(c(if n > 0 { t.ink } else { t.muted }))).truncate());
                    });
                });
            })
            .response
            .interact(Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.run(el, &format!("chat:{}", l.peer));
        }
        ui.add_space(5.0);
    }
}

fn pill(ui: &mut Ui, text: &str) {
    let font = egui::FontId::new(11.0, egui::FontFamily::Name("bold".into()));
    let g = ui.painter().layout_no_wrap(text.to_string(), font, egui::Color32::WHITE);
    let w = (g.size().x + 10.0).max(18.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(9), c(blip_ui::menu::UNREAD_RED));
    ui.painter().galley(r.center() - g.size() / 2.0, g, egui::Color32::WHITE);
}

#[cfg(test)]
mod tests {
    #[test]
    fn gifs_keep_their_frames_and_photos_shrink() {
        let gif = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/spin.gif")).unwrap();
        let f = super::decode(&gif, (240, 200), 60).unwrap();
        assert_eq!(f.len(), 16);
        assert!((f[0].1 - 0.07).abs() < 0.01);
        let big = image::RgbaImage::from_pixel(1000, 500, image::Rgba([10, 20, 30, 255]));
        let mut png = std::io::Cursor::new(vec![]);
        image::DynamicImage::ImageRgba8(big).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let f = super::decode(&png.into_inner(), (240, 200), 60).unwrap();
        assert_eq!((f.len(), f[0].0.size), (1, [240, 120]));
    }
}
