//! Chat with one buddy at a time (docs/chat.md): the lines, unread counts, and voice notes,
//! photos and files sent in small parts over the office network, a direct path or the server.
//! Photos and files are staged first (picked, dropped or pasted) and go out on Send.
//! Lines live in `inbox.json` (the old inbox, with a few new fields) for 7 days.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use winit::event_loop::ActiveEventLoop;

use crate::app::App;
use crate::opus::{Decoder, Encoder, FRAME};

pub const VOICE_MAX: f64 = 60.0;
pub const PHOTO_MAX: u64 = 5 << 20;
pub const FILE_MAX: u64 = 10 << 20;
const VOICE_BYTES: u64 = 2 << 20;
const PART: usize = 12 * 1024;
const KEEP_SECS: f64 = 7.0 * 86400.0;
const KEEP_LINES: usize = 300;
const MEDIA_SECS: f64 = 86400.0;
const STALL_SECS: f64 = 120.0;
const PHOTO_EXT: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];
const VIDEO_EXT: [&str; 8] = ["mp4", "mov", "webm", "mkv", "avi", "m4v", "wmv", "3gp"];
const MAX_STAGED: usize = 10;
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// One line of a chat, read from its JSON.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub id: String,
    pub ts: f64,
    pub out: bool,
    pub peer: String,
    pub name: String,
    /// text | call | voice | photo | file
    pub kind: String,
    pub text: String,
    pub seen: bool,
    pub fname: String,
    pub size: u64,
    pub dur: f64,
    /// media: sending sent failed | receiving ready played opened saved expired
    pub state: String,
}

impl Line {
    pub fn from(v: &Value) -> Line {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let text = s("text");
        let mut kind = s("kind");
        if kind.is_empty() {
            // lines from before v0.13: calls were logged as text starting with an emoji
            kind = if text.starts_with('\u{1F4DE}') || text.starts_with('\u{1F3A7}') { "call".into() } else { "text".into() };
        }
        Line {
            id: s("id"),
            ts: v.get("ts").and_then(Value::as_f64).unwrap_or(0.0),
            out: s("dir") == "out",
            peer: s("peer"),
            name: v.get("name").and_then(Value::as_str).unwrap_or("?").to_string(),
            kind,
            text,
            seen: v.get("seen").and_then(Value::as_bool).unwrap_or(true),
            fname: s("fname"),
            size: v.get("size").and_then(Value::as_u64).unwrap_or(0),
            dur: v.get("dur").and_then(Value::as_f64).unwrap_or(0.0),
            state: s("state"),
        }
    }

    /// What a card or the chat list shows for this line.
    pub fn preview(&self) -> String {
        match self.kind.as_str() {
            "voice" => format!("Voice note {}", clock(self.dur)),
            "photo" => "Photo".into(),
            "file" => format!("File: {}", self.fname),
            "call" => self.text.trim_start_matches(['\u{1F4DE}', '\u{1F3A7}']).trim().to_string(),
            _ => self.text.clone(),
        }
    }
}

/// 0:07, 1:00
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn size_text(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", (b as f64 / 1024.0).ceil().max(1.0) as u64)
    }
}

pub fn is_photo(name: &str) -> bool {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    PHOTO_EXT.contains(&ext.as_str())
}

pub fn is_video(name: &str) -> bool {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    VIDEO_EXT.contains(&ext.as_str())
}

/// A photo or file waiting above the composer until Send.
#[derive(Clone)]
pub struct Staged {
    pub id: String,
    pub name: String,
    /// photo | file
    pub kind: String,
    pub data: Arc<Vec<u8>>,
}

fn new_id() -> String {
    blip_core::Rng::new().hex(16)
}

/// Keep only a plain file name (no folders, nothing odd).
fn safe_name(n: &str) -> String {
    let base = n.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).take(120).collect();
    let clean = clean.trim().trim_start_matches('.').to_string();
    if clean.is_empty() {
        "file".into()
    } else {
        clean
    }
}

// ================================================================ state
struct Incoming {
    peer: String,
    kind: String,
    sha: String,
    size: u64,
    parts: Vec<Option<Vec<u8>>>,
    got: usize,
    header: bool,
    last: f64,
}

pub struct Chat {
    dir: PathBuf,
    incoming: HashMap<String, Incoming>,
    /// media id -> 0..1 while sending or receiving
    pub progress: Arc<Mutex<HashMap<String, f32>>>,
    done_tx: Sender<(String, bool)>,
    done_rx: Receiver<(String, bool)>,
    pub rec: Option<Recorder>,
    /// (chat, text) - a short note shown above that chat's composer ("Photos up to 5 MB")
    pub note: Option<(String, String)>,
    /// a file dialog that's open: (chat, the picked file arrives here)
    pick: Option<(String, Receiver<Option<Vec<PathBuf>>>)>,
    pub playing: Option<Player>,
    /// chats on screen right now (set by the windows every frame)
    pub viewing: HashSet<String>,
    /// what's staged in each chat, waiting for Send
    pub drafts: HashMap<String, Vec<Staged>>,
    /// test hook: chats to flip between small and full (chat:expand:<pid>)
    pub expand: HashSet<String>,
    next_sweep: f64,
}

impl Chat {
    pub fn new(data: &Path) -> Chat {
        let (done_tx, done_rx) = channel();
        let dir = data.join("media");
        let _ = std::fs::create_dir_all(&dir);
        Chat {
            dir,
            incoming: HashMap::new(),
            progress: Arc::new(Mutex::new(HashMap::new())),
            done_tx,
            done_rx,
            rec: None,
            note: None,
            pick: None,
            playing: None,
            viewing: HashSet::new(),
            drafts: HashMap::new(),
            expand: HashSet::new(),
            next_sweep: 0.0,
        }
    }

    pub fn file(&self, mid: &str) -> PathBuf {
        self.dir.join(format!("{}.bin", mid.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()))
    }

    pub fn progress_of(&self, mid: &str) -> Option<f32> {
        self.progress.lock().unwrap().get(mid).copied()
    }
}

// ================================================================ lines
pub fn lines(app: &App) -> Vec<Line> {
    app.office.inbox.iter().map(Line::from).collect()
}

pub fn with_peer(app: &App, pid: &str) -> Vec<Line> {
    lines(app).into_iter().filter(|l| l.peer == pid).collect()
}

pub fn unread(app: &App, pid: Option<&str>) -> usize {
    lines(app).iter().filter(|l| !l.out && !l.seen && pid.map_or(true, |p| l.peer == p)).count()
}

/// One row per person, newest first: (last line, unread count).
pub fn chats(app: &App) -> Vec<(Line, usize)> {
    let mut by: HashMap<String, (Line, usize)> = HashMap::new();
    for l in lines(app) {
        if l.peer.is_empty() {
            continue;
        }
        let e = by.entry(l.peer.clone()).or_insert_with(|| (l.clone(), 0));
        if !l.out && !l.seen {
            e.1 += 1;
        }
        if l.ts >= e.0.ts {
            let n = e.1;
            *e = (l, n);
        }
    }
    let mut v: Vec<(Line, usize)> = by.into_values().collect();
    v.sort_by(|a, b| b.0.ts.partial_cmp(&a.0.ts).unwrap_or(std::cmp::Ordering::Equal));
    v
}

fn save(app: &mut App) {
    let path = app.office.inbox_path();
    let _ = blip_core::store::write_json(&path, &Value::Array(app.office.inbox.clone()));
    app.windows_dirty = true;
}

/// Add a line (and drop lines older than 7 days / past 300).
pub fn add(app: &mut App, mut line: Map<String, Value>) {
    line.entry("ts").or_insert(json!(blip_core::now()));
    line.entry("id").or_insert(json!(new_id()));
    app.office.inbox.push(Value::Object(line));
    let cutoff = blip_core::now() - KEEP_SECS;
    app.office.inbox.retain(|v| v.get("ts").and_then(Value::as_f64).unwrap_or(0.0) >= cutoff);
    let n = app.office.inbox.len();
    if n > KEEP_LINES {
        app.office.inbox.drain(..n - KEEP_LINES);
    }
    save(app);
}

fn update(app: &mut App, mid: &str, f: impl Fn(&mut Map<String, Value>)) {
    let mut hit = false;
    for v in app.office.inbox.iter_mut() {
        if let Some(o) = v.as_object_mut() {
            if o.get("id").and_then(Value::as_str) == Some(mid) {
                f(o);
                hit = true;
            }
        }
    }
    if hit {
        save(app);
    }
}

fn set_state(app: &mut App, mid: &str, state: &str) {
    update(app, mid, |o| {
        o.insert("state".into(), json!(state));
    });
}

pub fn mark_read(app: &mut App, pid: &str) {
    let mut hit = false;
    for v in app.office.inbox.iter_mut() {
        if let Some(o) = v.as_object_mut() {
            if o.get("peer").and_then(Value::as_str) == Some(pid) && o.get("seen").and_then(Value::as_bool) == Some(false) {
                o.insert("seen".into(), json!(true));
                hit = true;
            }
        }
    }
    if hit {
        save(app);
    }
    app.cards.remove(&format!("msg:{pid}"));
}

pub fn clear(app: &mut App, pid: Option<&str>) {
    let keep: Vec<Value> = match pid {
        Some(p) => app.office.inbox.iter().filter(|v| v.get("peer").and_then(Value::as_str) != Some(p)).cloned().collect(),
        None => vec![],
    };
    for l in lines(app) {
        if pid.map_or(true, |p| l.peer == p) {
            let _ = std::fs::remove_file(app.office.chat.file(&l.id));
        }
    }
    app.office.inbox = keep;
    save(app);
}

// ================================================================ incoming
/// A line came in: shown in the chat if it's open, else as one card per person.
fn arrived(app: &mut App, el: &ActiveEventLoop, src: &str, name: &str, mut line: Map<String, Value>) {
    let viewing = app.office.chat.viewing.contains(src);
    line.insert("dir".into(), json!("in"));
    line.insert("peer".into(), json!(src));
    line.insert("name".into(), json!(name));
    line.insert("seen".into(), json!(viewing));
    add(app, line);
    if !app.cfg.bool("dnd") {
        app.play_sound("ding", false);
    }
    if app.pet.hatched() && matches!(app.body.action, blip_pet::body::Action::Idle | blip_pet::body::Action::Walk) {
        app.body.jump();
    }
    if !viewing {
        person_card(app, el, src, name);
    }
}

/// The one card for this person: their newest line, and how many are unread.
fn person_card(app: &mut App, el: &ActiveEventLoop, src: &str, name: &str) {
    let ls = with_peer(app, src);
    let n = ls.iter().filter(|l| !l.out && !l.seen).count();
    let Some(last) = ls.iter().rev().find(|l| !l.out) else { return };
    let title = if n > 1 { format!("{name} - {n} new") } else { name.to_string() };
    let icon = match last.kind.as_str() {
        "voice" => "mic",
        "photo" => "image",
        "file" => "file",
        _ => "mail",
    };
    crate::office::show_card(app, el, &format!("msg:{src}"), &title, &last.preview(), vec![("Reply", format!("chat:{src}")), ("OK", format!("chat:read:{src}"))], icon);
}

pub fn incoming_text(app: &mut App, el: &ActiveEventLoop, src: &str, name: &str, text: &str, mid: &str) {
    let mut m = Map::new();
    m.insert("kind".into(), json!("text"));
    m.insert("text".into(), json!(text));
    if !mid.is_empty() && !app.office.inbox.iter().any(|v| v.get("id").and_then(Value::as_str) == Some(mid)) {
        m.insert("id".into(), json!(mid));
    }
    arrived(app, el, src, name, m);
}

fn limit(kind: &str) -> u64 {
    match kind {
        "voice" => VOICE_BYTES,
        "photo" => PHOTO_MAX,
        _ => FILE_MAX,
    }
}

pub fn on_media(app: &mut App, el: &ActiveEventLoop, src: &str, name: &str, body: &Map<String, Value>) {
    let mid: String = body.get("mid").and_then(Value::as_str).unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric()).take(40).collect();
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or("");
    let size = body.get("size").and_then(Value::as_u64).unwrap_or(0);
    let parts = body.get("parts").and_then(Value::as_u64).unwrap_or(0) as usize;
    let dur = body.get("dur").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, VOICE_MAX + 1.0);
    let sha = body.get("sha").and_then(Value::as_str).unwrap_or("").to_string();
    if mid.is_empty() || !matches!(kind, "voice" | "photo" | "file") || size == 0 || size > limit(kind) || parts != (size as usize).div_ceil(PART) {
        return;
    }
    if app.office.inbox.iter().any(|v| v.get("id").and_then(Value::as_str) == Some(mid.as_str())) {
        return; // already have it
    }
    let fname = safe_name(body.get("name").and_then(Value::as_str).unwrap_or(""));
    let now = blip_core::now();
    let inc = app.office.chat.incoming.entry(mid.clone()).or_insert_with(|| Incoming {
        peer: src.to_string(),
        kind: String::new(),
        sha: String::new(),
        size: 0,
        parts: vec![None; parts],
        got: 0,
        header: false,
        last: now,
    });
    if inc.peer != src || inc.parts.len() != parts {
        return;
    }
    inc.kind = kind.to_string();
    inc.sha = sha;
    inc.size = size;
    inc.header = true;
    inc.last = now;
    let mut m = Map::new();
    for (k, v) in [("id", json!(mid)), ("kind", json!(kind)), ("fname", json!(fname)), ("size", json!(size)), ("dur", json!(dur)), ("state", json!("receiving"))] {
        m.insert(k.into(), v);
    }
    // the line shows up right away (with progress); the card waits until it's all here
    let viewing = app.office.chat.viewing.contains(src);
    m.insert("dir".into(), json!("in"));
    m.insert("peer".into(), json!(src));
    m.insert("name".into(), json!(name));
    m.insert("seen".into(), json!(viewing));
    add(app, m);
    finish_if_done(app, el, &mid);
}

pub fn on_part(app: &mut App, el: &ActiveEventLoop, src: &str, body: &Map<String, Value>) {
    let mid: String = body.get("mid").and_then(Value::as_str).unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric()).take(40).collect();
    let i = body.get("i").and_then(Value::as_u64).unwrap_or(u64::MAX) as usize;
    let Some(data) = body.get("d").and_then(Value::as_str).and_then(|d| B64.decode(d).ok()) else { return };
    if data.len() > PART || mid.is_empty() {
        return;
    }
    let now = blip_core::now();
    let ch = &mut app.office.chat;
    // a part can beat its header here (office messages are handled on separate threads)
    let inc = ch.incoming.entry(mid.clone()).or_insert_with(|| Incoming {
        peer: src.to_string(),
        kind: String::new(),
        sha: String::new(),
        size: 0,
        parts: vec![],
        got: 0,
        header: false,
        last: now,
    });
    if inc.peer != src {
        return;
    }
    if !inc.header && inc.parts.len() <= i {
        if i > (FILE_MAX as usize).div_ceil(PART) {
            return;
        }
        inc.parts.resize(i + 1, None);
    }
    if i >= inc.parts.len() || inc.parts[i].is_some() {
        return;
    }
    inc.parts[i] = Some(data);
    inc.got += 1;
    inc.last = now;
    if inc.header {
        let f = inc.got as f32 / inc.parts.len().max(1) as f32;
        ch.progress.lock().unwrap().insert(mid.clone(), f);
        app.windows_dirty = true;
    }
    finish_if_done(app, el, &mid);
}

fn finish_if_done(app: &mut App, el: &ActiveEventLoop, mid: &str) {
    let ch = &mut app.office.chat;
    let Some(inc) = ch.incoming.get(mid) else { return };
    if !inc.header || inc.got < inc.parts.len() {
        return;
    }
    let inc = ch.incoming.remove(mid).unwrap();
    ch.progress.lock().unwrap().remove(mid);
    let data: Vec<u8> = inc.parts.into_iter().flatten().flatten().collect();
    let ok = data.len() as u64 == inc.size && blip_proto::hex_of(&Sha256::digest(&data)) == inc.sha && std::fs::write(ch.file(mid), &data).is_ok();
    set_state(app, mid, if ok { "ready" } else { "failed" });
    if ok {
        let name = with_peer(app, &inc.peer).iter().rev().find(|l| l.id == mid).map(|l| l.name.clone()).unwrap_or_default();
        if !app.office.chat.viewing.contains(&inc.peer) {
            person_card(app, el, &inc.peer, &name);
        }
    }
    let _ = inc.kind;
}

pub fn on_seen(app: &mut App, src: &str, body: &Map<String, Value>) {
    let mid = body.get("mid").and_then(Value::as_str).unwrap_or("").to_string();
    let how = body.get("how").and_then(Value::as_str).unwrap_or("");
    if !matches!(how, "played" | "opened" | "saved") {
        return;
    }
    let mine = lines(app).iter().any(|l| l.id == mid && l.out && l.peer == src);
    if mine {
        set_state(app, &mid, how);
    }
}

fn tell_seen(app: &App, l: &Line, how: &str) {
    crate::office::send(app, &l.peer, "media_seen", json!({"mid": l.id, "how": how}));
}

// ================================================================ sending
pub fn send_text(app: &mut App, pid: &str, text: &str) {
    let text: String = text.trim().chars().take(2000).collect();
    if text.is_empty() {
        return;
    }
    let name = crate::office::peer_name(app, pid).unwrap_or_else(|| "Someone".into());
    let mid = new_id();
    let mut m = Map::new();
    for (k, v) in [("id", json!(mid)), ("dir", json!("out")), ("peer", json!(pid)), ("name", json!(name)), ("kind", json!("text")), ("text", json!(text))] {
        m.insert(k.into(), v);
    }
    add(app, m);
    match &app.office.net {
        Some(n) => n.send(pid, "msg", json!({"text": text, "mid": mid}), Some(format!("msg:{name}"))),
        None => app.board("Network off", 3.0),
    }
}

/// A file picked, dropped or pasted on a chat: staged (a photo if it looks like one), sent on Send.
pub fn stage_path(app: &mut App, pid: &str, path: &Path) -> Result<(), String> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
    let meta = std::fs::metadata(path).map_err(|_| "Can't read that file.".to_string())?;
    if meta.is_dir() {
        return Err("Folders can't be sent, only files.".into());
    }
    let kind = if is_photo(&name) { "photo" } else { "file" };
    if meta.len() > limit(kind) {
        return Err(if kind == "photo" { "Photos up to 5 MB.".into() } else { "Files up to 10 MB.".into() });
    }
    if meta.len() == 0 {
        return Err("That file is empty.".into());
    }
    let data = std::fs::read(path).map_err(|_| "Can't read that file.".to_string())?;
    stage_bytes(app, pid, &name, data)
}

pub fn stage_bytes(app: &mut App, pid: &str, name: &str, data: Vec<u8>) -> Result<(), String> {
    let kind = if is_photo(name) { "photo" } else { "file" };
    if data.len() as u64 > limit(kind) {
        return Err(if kind == "photo" { "Photos up to 5 MB.".into() } else { "Files up to 10 MB.".into() });
    }
    let d = app.office.chat.drafts.entry(pid.to_string()).or_default();
    if d.len() >= MAX_STAGED {
        return Err(format!("Up to {MAX_STAGED} at a time."));
    }
    d.push(Staged { id: new_id(), name: safe_name(name), kind: kind.into(), data: Arc::new(data) });
    app.windows_dirty = true;
    Ok(())
}

pub fn unstage(app: &mut App, pid: &str, id: &str) {
    if let Some(d) = app.office.chat.drafts.get_mut(pid) {
        d.retain(|s| s.id != id);
    }
    app.windows_dirty = true;
}

/// Send what's staged in this chat (Send was pressed).
pub fn send_staged(app: &mut App, pid: &str) {
    let items = app.office.chat.drafts.remove(pid).unwrap_or_default();
    for s in items {
        send_media(app, pid, &s.kind, &s.name, (*s.data).clone(), 0.0);
    }
}

/// Ctrl+V in a chat: copied files, else a copied picture (a screenshot, an image from a page).
/// Plain text is left to the text field. True if something was staged.
pub fn paste(app: &mut App, pid: &str) -> bool {
    let Ok(mut cb) = arboard::Clipboard::new() else { return false };
    if let Ok(files) = cb.get().file_list() {
        if !files.is_empty() {
            app.office.chat.note = None;
            for f in files.iter().take(MAX_STAGED) {
                if let Err(e) = stage_path(app, pid, f) {
                    app.office.chat.note = Some((pid.to_string(), e));
                }
            }
            return true;
        }
    }
    if cb.get_text().map_or(false, |t| !t.trim().is_empty()) {
        return false;
    }
    let Ok(img) = cb.get_image() else { return false };
    match encode_pasted(img.width, img.height, &img.bytes) {
        Some((name, data)) => {
            app.office.chat.note = None;
            if let Err(e) = stage_bytes(app, pid, &name, data) {
                app.office.chat.note = Some((pid.to_string(), e));
            }
            true
        }
        None => false,
    }
}

/// A pasted picture as a file: PNG, or JPEG when a PNG would be too big (shrunk if huge).
fn encode_pasted(w: usize, h: usize, rgba: &[u8]) -> Option<(String, Vec<u8>)> {
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba.to_vec())?;
    let mut img = image::DynamicImage::ImageRgba8(img);
    if img.width() > 2560 || img.height() > 2560 {
        img = img.resize(2560, 2560, image::imageops::FilterType::Triangle);
    }
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).ok()?;
    let png = png.into_inner();
    if png.len() as u64 <= PHOTO_MAX {
        return Some(("Pasted image.png".into(), png));
    }
    let mut jpg = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut jpg, image::ImageFormat::Jpeg).ok()?;
    Some(("Pasted image.jpg".into(), jpg.into_inner()))
}

fn send_media(app: &mut App, pid: &str, kind: &str, fname: &str, data: Vec<u8>, dur: f64) {
    let mid = new_id();
    let name = crate::office::peer_name(app, pid).unwrap_or_else(|| "Someone".into());
    let _ = std::fs::write(app.office.chat.file(&mid), &data); // kept for Retry until it's sent
    let mut m = Map::new();
    for (k, v) in [
        ("id", json!(mid)),
        ("dir", json!("out")),
        ("peer", json!(pid)),
        ("name", json!(name)),
        ("kind", json!(kind)),
        ("fname", json!(safe_name(fname))),
        ("size", json!(data.len())),
        ("dur", json!(dur)),
        ("state", json!("sending")),
    ] {
        m.insert(k.into(), v);
    }
    add(app, m);
    start_upload(app, pid, &mid, kind, fname, data, dur);
}

fn start_upload(app: &mut App, pid: &str, mid: &str, kind: &str, fname: &str, data: Vec<u8>, dur: f64) {
    let Some(net) = &app.office.net else {
        set_state(app, mid, "failed");
        return;
    };
    let ob = net.outbox();
    let prog = app.office.chat.progress.clone();
    let tx = app.office.chat.done_tx.clone();
    let (pid, mid, kind, fname) = (pid.to_string(), mid.to_string(), kind.to_string(), safe_name(fname));
    prog.lock().unwrap().insert(mid.clone(), 0.0);
    std::thread::spawn(move || {
        let n = data.len().div_ceil(PART);
        let sha = blip_proto::hex_of(&Sha256::digest(&data));
        let header = json!({"mid": mid, "kind": kind, "name": fname, "size": data.len(), "dur": dur, "sha": sha, "parts": n});
        let mut ok = ob.send_wait(&pid, "media", header);
        let paced = ob.via_server(&pid);
        for (i, chunk) in data.chunks(PART).enumerate() {
            if !ok {
                break;
            }
            let body = json!({"mid": mid, "i": i, "d": B64.encode(chunk)});
            ok = ob.send_wait(&pid, "media_part", body.clone());
            if !ok {
                std::thread::sleep(Duration::from_secs(1));
                ok = ob.send_wait(&pid, "media_part", body);
            }
            if paced {
                std::thread::sleep(Duration::from_millis(10)); // ~100 a second, well under the server's limit
            }
            prog.lock().unwrap().insert(mid.clone(), (i + 1) as f32 / n as f32);
        }
        prog.lock().unwrap().remove(&mid);
        let _ = tx.send((mid, ok));
    });
}

pub fn retry(app: &mut App, mid: &str) {
    let Some(l) = lines(app).into_iter().find(|l| l.id == mid && l.out) else { return };
    match std::fs::read(app.office.chat.file(mid)) {
        Ok(data) => {
            set_state(app, mid, "sending");
            start_upload(app, &l.peer, mid, &l.kind, &l.fname, data, l.dur);
        }
        Err(_) => app.board("That one's gone - send it again", 3.0),
    }
}

// ================================================================ opening (once)
/// Play a voice note (theirs once; mine as often as I like while it's still here).
pub fn play(app: &mut App, mid: &str) {
    let Some(l) = lines(app).into_iter().find(|l| l.id == mid) else { return };
    let path = app.office.chat.file(mid);
    let Ok(data) = std::fs::read(&path) else { return };
    let Some(pcm) = decode_voice(&data) else {
        app.board("Can't play that voice note", 3.0);
        return;
    };
    if let Some(p) = app.office.chat.playing.take() {
        p.stop();
    }
    app.office.chat.playing = Some(Player::start(mid, pcm, app.volume()));
    if !l.out {
        let _ = std::fs::remove_file(&path);
        set_state(app, mid, "played");
        tell_seen(app, &l, "played");
    }
}

/// A photo's bytes (mine or theirs) while it's kept. Opening theirs the first time tells them.
pub fn photo_bytes(app: &mut App, mid: &str) -> Option<Vec<u8>> {
    let l = lines(app).into_iter().find(|l| l.id == mid)?;
    let data = std::fs::read(app.office.chat.file(mid)).ok()?;
    if !l.out && l.state == "ready" {
        set_state(app, mid, "opened");
        tell_seen(app, &l, "opened");
    }
    Some(data)
}

/// Save a photo (mine or theirs) into Downloads/Blip.
pub fn save_photo(app: &mut App, mid: &str) -> Option<PathBuf> {
    let l = lines(app).into_iter().find(|l| l.id == mid)?;
    let dest = free_name(&l.fname);
    std::fs::copy(app.office.chat.file(mid), &dest).ok()?;
    Some(dest)
}

fn free_name(name: &str) -> PathBuf {
    let dir = downloads();
    let _ = std::fs::create_dir_all(&dir);
    let base = safe_name(name);
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (base.clone(), String::new()),
    };
    let mut dest = dir.join(&base);
    let mut k = 2;
    while dest.exists() {
        dest = dir.join(format!("{stem} ({k}){ext}"));
        k += 1;
    }
    dest
}

pub fn downloads() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
    home.join("Downloads").join("Blip")
}

/// Save a received file into Downloads/Blip (a free name), then it's the user's.
pub fn save_file(app: &mut App, mid: &str) {
    let Some(l) = lines(app).into_iter().find(|l| l.id == mid && !l.out && l.state == "ready") else { return };
    let dest = free_name(&l.fname);
    let src = app.office.chat.file(mid);
    if std::fs::copy(&src, &dest).is_err() {
        app.board("Couldn't save it", 3.0);
        return;
    }
    let _ = std::fs::remove_file(&src);
    update(app, mid, |o| {
        o.insert("state".into(), json!("saved"));
        o.insert("path".into(), json!(dest.to_string_lossy()));
    });
    tell_seen(app, &l, "saved");
}

pub fn saved_path(app: &App, mid: &str) -> Option<PathBuf> {
    app.office.inbox.iter().find(|v| v.get("id").and_then(Value::as_str) == Some(mid)).and_then(|v| v.get("path")).and_then(Value::as_str).map(PathBuf::from)
}

// ================================================================ every frame
/// Open the file dialog for a chat (on its own thread on Windows, so the pet keeps moving).
fn pick_file(app: &mut App, pid: &str) {
    if app.office.chat.pick.is_some() {
        return;
    }
    let (tx, rx) = channel();
    let dialog = || rfd::FileDialog::new().set_title("Send photos or files").pick_files();
    if cfg!(target_os = "macos") {
        let _ = tx.send(dialog()); // AppKit wants dialogs on the main thread
    } else {
        std::thread::spawn(move || {
            let _ = tx.send(dialog());
        });
    }
    app.office.chat.pick = Some((pid.to_string(), rx));
}

/// A file was picked or dropped on a chat.
pub fn attach(app: &mut App, pid: &str, path: &Path) {
    app.office.chat.note = None;
    if let Err(e) = stage_path(app, pid, path) {
        app.office.chat.note = Some((pid.to_string(), e));
    }
    app.windows_dirty = true;
}

pub fn tick(app: &mut App) {
    let picked = match &app.office.chat.pick {
        Some((pid, rx)) => match rx.try_recv() {
            Ok(p) => Some((pid.clone(), p)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some((pid.clone(), None)),
            Err(_) => None,
        },
        None => None,
    };
    if let Some((pid, p)) = picked {
        app.office.chat.pick = None;
        for f in p.unwrap_or_default().iter().take(MAX_STAGED) {
            attach(app, &pid, f);
        }
    }
    let done: Vec<(String, bool)> = app.office.chat.done_rx.try_iter().collect();
    for (mid, ok) in done {
        set_state(app, &mid, if ok { "sent" } else { "failed" });
        // my own voice notes and photos stay for me until they expire
        let keep = lines(app).iter().any(|l| l.id == mid && (l.kind == "voice" || l.kind == "photo"));
        if ok && !keep {
            let _ = std::fs::remove_file(app.office.chat.file(&mid));
        }
    }
    if let Some(p) = &app.office.chat.playing {
        if p.done() {
            app.office.chat.playing = None;
            app.windows_dirty = true;
        }
    }
    if let Some(r) = &app.office.chat.rec {
        if r.secs() >= VOICE_MAX {
            let pid = r.pid.clone();
            finish_recording(app, &pid, true);
        }
    }
    let now = blip_core::now();
    if now < app.office.chat.next_sweep {
        return;
    }
    app.office.chat.next_sweep = now + 30.0;
    // stalled transfers
    let stalled: Vec<String> = app.office.chat.incoming.iter().filter(|(_, i)| now - i.last > STALL_SECS).map(|(k, _)| k.clone()).collect();
    for mid in stalled {
        app.office.chat.incoming.remove(&mid);
        app.office.chat.progress.lock().unwrap().remove(&mid);
        set_state(app, &mid, "failed");
    }
    // media nobody opened within a day; leftovers from lines that dropped off
    let ids: HashMap<String, Line> = lines(app).into_iter().map(|l| (l.id.clone(), l)).collect();
    if let Ok(rd) = std::fs::read_dir(&app.office.chat.dir) {
        for e in rd.flatten() {
            let stem = e.path().file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            match ids.get(&stem) {
                // photos stay as long as their line; voice notes and files a day
                Some(l) if now - l.ts < if l.kind == "photo" { KEEP_SECS } else { MEDIA_SECS } => {}
                Some(l) => {
                    let _ = std::fs::remove_file(e.path());
                    if matches!(l.state.as_str(), "ready" | "sending" | "sent") {
                        let st = if l.out { l.state.clone() } else { "expired".into() };
                        set_state(app, &l.id, &st);
                    }
                }
                None => {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
}

pub fn run(app: &mut App, el: &ActiveEventLoop, cmd: &str) -> bool {
    let parts: Vec<&str> = cmd.splitn(3, ':').collect();
    match parts.as_slice() {
        ["chat", "read", pid] => mark_read(app, pid),
        ["chat", "play", mid] => play(app, mid),
        ["chat", "stop"] => {
            if let Some(p) = app.office.chat.playing.take() {
                p.stop();
            }
        }
        ["chat", "save", mid] => save_file(app, mid),
        ["chat", "show", mid] => {
            if let Some(p) = saved_path(app, mid) {
                crate::platform::open_path(p.parent().unwrap_or(&p));
            }
        }
        ["chat", "open", mid] => {
            if let Some(p) = saved_path(app, mid) {
                crate::platform::open_path(&p);
            }
        }
        ["chat", "send", pid] => send_staged(app, pid),
        ["chat", "expand", pid] => {
            app.office.chat.expand.insert(pid.to_string());
        }
        ["chat", "paste", pid] => {
            paste(app, pid);
        }
        ["chat", "retry", mid] => retry(app, mid),
        ["chat", "rec", pid] => start_recording(app, pid),
        ["chat", "pick", pid] => pick_file(app, pid),
        ["chat", "last", rest] => {
            // test hook: chat:last:<voice|photo|file>|<pid> opens their newest one
            if let Some((kind, pid)) = rest.split_once('|') {
                if let Some(l) = with_peer(app, pid).into_iter().rev().find(|l| !l.out && l.kind == kind) {
                    match kind {
                        "voice" => play(app, &l.id),
                        "photo" => app.want_window.push(format!("photo:{}", l.id)),
                        _ => save_file(app, &l.id),
                    }
                }
            }
        }
        ["chat", "drop", rest] => {
            // test hook: chat:drop:<pid>|<path>
            if let Some((pid, path)) = rest.split_once('|') {
                attach(app, pid, Path::new(path));
            }
        }
        ["chat", "rec-send", pid] => finish_recording(app, pid, true),
        ["chat", "rec-cancel", pid] => finish_recording(app, pid, false),
        ["chat", "clear", pid] => clear(app, Some(pid)),
        ["chat", pid] => {
            if app.office.net.is_none() {
                app.board("Network off", 3.0);
            } else {
                app.want_window.push(format!("chat:{pid}"));
            }
        }
        _ => return false,
    }
    let _ = el;
    app.windows_dirty = true;
    true
}

// ================================================================ voice notes
fn start_recording(app: &mut App, pid: &str) {
    if app.office.chat.rec.is_some() || crate::voice::active(app) {
        return;
    }
    app.office.chat.note = None;
    match Recorder::start(pid) {
        Ok(r) => app.office.chat.rec = Some(r),
        Err(e) => app.office.chat.note = Some((pid.to_string(), e)),
    }
}

fn finish_recording(app: &mut App, pid: &str, send: bool) {
    let Some(r) = app.office.chat.rec.take() else { return };
    let (pcm, secs) = r.finish();
    if !send {
        return;
    }
    if secs < 0.7 {
        app.office.chat.note = Some((pid.to_string(), "Too short - hold on a little longer.".into()));
        return;
    }
    let data = encode_voice(&pcm);
    send_media(app, pid, "voice", "voice note", data, secs);
}

/// "BV1\n" + (u16 length + Opus packet) per 20 ms frame; without Opus, "BP1\n" + raw 16 kHz PCM.
fn encode_voice(pcm: &[i16]) -> Vec<u8> {
    if let Some(mut enc) = Encoder::new() {
        let mut out = b"BV1\n".to_vec();
        for f in pcm.chunks(FRAME) {
            let mut frame = f.to_vec();
            frame.resize(FRAME, 0);
            if let Some(p) = enc.encode(&frame) {
                out.extend_from_slice(&(p.len() as u16).to_le_bytes());
                out.extend_from_slice(&p);
            }
        }
        return out;
    }
    let mut out = b"BP1\n".to_vec();
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn decode_voice(data: &[u8]) -> Option<Vec<i16>> {
    if let Some(rest) = data.strip_prefix(b"BP1\n") {
        return Some(rest.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect());
    }
    let mut rest = data.strip_prefix(b"BV1\n")?;
    let mut dec = Decoder::new()?;
    let mut out = vec![];
    while rest.len() >= 2 {
        let n = u16::from_le_bytes([rest[0], rest[1]]) as usize;
        if rest.len() < 2 + n {
            break;
        }
        if let Some(pcm) = dec.decode(Some(&rest[2..2 + n])) {
            out.extend(pcm);
        }
        rest = &rest[2 + n..];
    }
    Some(out)
}

/// The microphone, recording a voice note at 16 kHz mono.
pub struct Recorder {
    pub pid: String,
    _stream: Option<cpal::Stream>,
    pcm: Arc<Mutex<Vec<i16>>>,
    level: Arc<AtomicU32>,
    started: f64,
}

impl Recorder {
    fn start(pid: &str) -> Result<Recorder, String> {
        let pcm = Arc::new(Mutex::new(Vec::<i16>::new()));
        let level = Arc::new(AtomicU32::new(0));
        let stream = if std::env::var_os("BLIP_FAKE_MIC").is_some() {
            // test hook: a soft 440 Hz tone, as in calls
            let (pcm, level) = (pcm.clone(), level.clone());
            std::thread::spawn(move || {
                let t0 = std::time::Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(20));
                    let mut p = pcm.lock().unwrap();
                    if Arc::strong_count(&level) < 2 || p.len() > 16000 * 61 {
                        return;
                    }
                    let want = (t0.elapsed().as_secs_f64() * 16000.0) as usize;
                    while p.len() < want {
                        let i = p.len() as f64;
                        p.push(((i * 440.0 * std::f64::consts::TAU / 16000.0).sin() * 6000.0 * (0.6 + 0.4 * (i / 4000.0).sin())) as i16);
                    }
                    level.store((0.3 + 0.3 * (t0.elapsed().as_secs_f32() * 3.0).sin().abs()).to_bits(), Ordering::Relaxed);
                }
            });
            None
        } else {
            let dev = cpal::default_host().default_input_device().ok_or("No microphone found.")?;
            let cfg = dev.default_input_config().map_err(|_| "Can't open the microphone.".to_string())?;
            let s = match cfg.sample_format() {
                cpal::SampleFormat::I16 => mic::<i16>(&dev, &cfg.config(), pcm.clone(), level.clone()),
                cpal::SampleFormat::U16 => mic::<u16>(&dev, &cfg.config(), pcm.clone(), level.clone()),
                _ => mic::<f32>(&dev, &cfg.config(), pcm.clone(), level.clone()),
            }
            .map_err(|_| "Can't open the microphone.".to_string())?;
            s.play().map_err(|_| "Can't start the microphone.".to_string())?;
            Some(s)
        };
        Ok(Recorder { pid: pid.to_string(), _stream: stream, pcm, level, started: blip_core::now() })
    }

    pub fn secs(&self) -> f64 {
        (blip_core::now() - self.started).min(VOICE_MAX)
    }

    /// 0..1, how loud right now (for the little bar).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    fn finish(self) -> (Vec<i16>, f64) {
        let Recorder { _stream, pcm, .. } = self;
        drop(_stream);
        let mut v = std::mem::take(&mut *pcm.lock().unwrap());
        v.truncate((16000.0 * VOICE_MAX) as usize);
        let secs = v.len() as f64 / 16000.0;
        (v, secs)
    }
}

fn mic<T: SizedSample>(dev: &cpal::Device, cfg: &cpal::StreamConfig, pcm: Arc<Mutex<Vec<i16>>>, level: Arc<AtomicU32>) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    f32: FromSample<T>,
{
    let ch = cfg.channels as usize;
    let mut rs = crate::voice::Resample::new(cfg.sample_rate.0, 16000);
    let (mut mono, mut out) = (vec![], vec![]);
    dev.build_input_stream(
        cfg,
        move |data: &[T], _| {
            mono.clear();
            for f in data.chunks(ch) {
                mono.push(f.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / ch as f32);
            }
            out.clear();
            rs.push(&mono, &mut out);
            let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
            level.store((peak * 2.5).min(1.0).to_bits(), Ordering::Relaxed);
            pcm.lock().unwrap().extend(out.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16));
        },
        |e| eprintln!("mic: {e}"),
        None,
    )
}

/// A voice note playing on its own thread.
pub struct Player {
    pub mid: String,
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    pub started: f64,
    pub secs: f64,
}

impl Player {
    fn start(mid: &str, pcm: Vec<i16>, volume: f64) -> Player {
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let secs = pcm.len() as f64 / 16000.0;
        let (st, fin) = (stop.clone(), finished.clone());
        let gain = (volume.clamp(0.0, 100.0) / 100.0).max(0.25) as f32 * 1.6;
        std::thread::spawn(move || {
            use rodio::{OutputStream, Sink};
            if std::env::var_os("BLIP_NO_AUDIO").is_some() {
                std::thread::sleep(Duration::from_secs_f64(secs.min(VOICE_MAX)));
                fin.store(true, Ordering::SeqCst);
                return;
            }
            if let Ok((_s, handle)) = OutputStream::try_default() {
                if let Ok(sink) = Sink::try_new(&handle) {
                    let data: Vec<f32> = pcm.iter().map(|v| (*v as f32 / 32768.0 * gain).clamp(-1.0, 1.0)).collect();
                    sink.append(rodio::buffer::SamplesBuffer::new(1, 16000, data));
                    while !sink.empty() && !st.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(40));
                    }
                    sink.stop();
                }
            }
            fin.store(true, Ordering::SeqCst);
        });
        Player { mid: mid.to_string(), stop, finished, started: blip_core::now(), secs }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn done(&self) -> bool {
        self.finished.load(Ordering::SeqCst)
    }

    pub fn frac(&self) -> f32 {
        ((blip_core::now() - self.started) / self.secs.max(0.1)).clamp(0.0, 1.0) as f32
    }
}

/// Peaks for the little bars of a voice note (same look every time for the same id).
pub fn bars(mid: &str, n: usize) -> Vec<f32> {
    let mut h: u64 = 1469598103934665603;
    for b in mid.bytes() {
        h = (h ^ b as u64).wrapping_mul(1099511628211);
    }
    let mut r = blip_core::Rng::seeded(h);
    (0..n).map(|i| 0.25 + 0.75 * ((r.f() as f32) * 0.7 + 0.3 * ((i as f32 * 0.9).sin().abs()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_safe() {
        assert_eq!(safe_name("..\\..\\evil.exe"), "evil.exe");
        assert_eq!(safe_name("a/b/c:d?.txt"), "cd.txt");
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name("...hidden"), "hidden");
    }

    #[test]
    fn raw_voice_round_trips() {
        let pcm: Vec<i16> = (0..1000).map(|i| i as i16).collect();
        let mut d = b"BP1\n".to_vec();
        for s in &pcm {
            d.extend_from_slice(&s.to_le_bytes());
        }
        assert_eq!(decode_voice(&d).unwrap(), pcm);
    }

    #[test]
    fn old_call_lines_are_calls() {
        let l = Line::from(&json!({"text": "\u{1F4DE} called you", "dir": "in"}));
        assert_eq!(l.kind, "call");
        assert!(l.seen);
        assert_eq!(l.preview(), "called you");
    }

    #[test]
    fn sizes_and_clock() {
        assert_eq!(size_text(500), "1 KB");
        assert_eq!(size_text(3 << 20), "3.0 MB");
        assert_eq!(clock(67.0), "1:07");
        assert!(is_photo("A.JPG") && !is_photo("a.pdf"));
    }
}
