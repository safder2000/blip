//! Test hook: BLIP_FILM=dir keeps every picture a game's windows show, with its place and time, so
//! `rust/tools/film.py` can put them together as a GIF. Nothing else on the screen is in it.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Instant;

use blip_ui::Canvas;

/// A line of film.txt, and its picture (none: that window is hidden).
type Shot = (String, Option<(u32, Vec<u32>)>);

struct Film {
    t0: Instant,
    n: u32,
    /// what each window showed last
    last: HashMap<&'static str, (i32, i32, u64)>,
    /// to the thread that writes them: a slow disk mustn't hold the game up
    out: Sender<Shot>,
    writer: JoinHandle<()>,
}

static FILM: Mutex<Option<Film>> = Mutex::new(None);

/// Window `win` shows `cv` at (x, y) with `p` screen pixels a pixel; None: it's hidden.
pub fn shot(win: &'static str, cv: Option<&Canvas>, x: i32, y: i32, p: i32) {
    let Some(dir) = std::env::var_os("BLIP_FILM") else { return };
    let mut g = FILM.lock().unwrap();
    let f = g.get_or_insert_with(|| {
        let (out, shots) = channel::<Shot>();
        let writer = std::thread::spawn(move || write(PathBuf::from(dir), shots));
        Film { t0: Instant::now(), n: 0, last: HashMap::new(), out, writer }
    });
    let hash = cv.map_or(0, |cv| cv.px.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &p| (h ^ p as u64).wrapping_mul(0x0000_0100_0000_01b3)));
    if f.last.get(win) == Some(&(x, y, hash)) || f.n > 20_000 {
        return;
    }
    f.last.insert(win, (x, y, hash));
    f.n += 1;
    let (w, h) = cv.map_or((0, 0), |cv| (cv.w, cv.h));
    let line = format!("{:.4} {} {win} {x} {y} {w} {h} {p}", f.t0.elapsed().as_secs_f64(), f.n);
    let _ = f.out.send((line, cv.map(|cv| (f.n, cv.px.to_vec()))));
}

/// Seconds since the first picture (-1: there's no film).
#[allow(dead_code)]
pub fn clock() -> f64 {
    FILM.lock().unwrap().as_ref().map_or(-1.0, |f| f.t0.elapsed().as_secs_f64())
}

/// Anybody filming?
#[allow(dead_code)]
pub fn on() -> bool {
    std::env::var_os("BLIP_FILM").is_some()
}

/// The same for a part of `cv`: (x, y, w, h).
#[allow(dead_code)] // (not every game needs it)
pub fn part(win: &'static str, cv: &Canvas, part: (i32, i32, i32, i32), x: i32, y: i32, p: i32) {
    let (px, py, w, h) = part;
    if !on() {
        return;
    }
    let mut c = Canvas::new(w, h);
    for row in 0..h {
        let from = ((py + row) * cv.w + px) as usize;
        c.px[(row * w) as usize..((row + 1) * w) as usize].copy_from_slice(&cv.px[from..from + w as usize]);
    }
    shot(win, Some(&c), x, y, p);
}

fn write(dir: PathBuf, shots: std::sync::mpsc::Receiver<Shot>) {
    let _ = std::fs::create_dir_all(&dir);
    let Ok(mut list) = std::fs::File::create(dir.join("film.txt")) else { return };
    for (line, picture) in shots {
        if let Some((n, px)) = picture {
            let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
            let _ = std::fs::write(dir.join(format!("{n}.raw")), bytes);
        }
        let _ = writeln!(list, "{line}");
    }
}

/// The game is over: wait until every picture is on the disk.
pub fn done() {
    if let Some(f) = FILM.lock().unwrap().take() {
        drop(f.out);
        let _ = f.writer.join();
    }
}
