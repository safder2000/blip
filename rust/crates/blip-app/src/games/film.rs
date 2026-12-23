//! Test hook: BLIP_FILM=dir keeps every picture a game's windows show, with its place and time, so
//! `rust/tools/film.py` can put them together as a GIF. Nothing else on the screen is in it.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use blip_ui::Canvas;

struct Film {
    dir: PathBuf,
    t0: Instant,
    n: u32,
    /// what each window showed last
    last: HashMap<&'static str, (i32, i32, u64)>,
}

static FILM: Mutex<Option<Film>> = Mutex::new(None);

/// Window `win` shows `cv` at (x, y) with `p` screen pixels a pixel; None: it's hidden.
pub fn shot(win: &'static str, cv: Option<&Canvas>, x: i32, y: i32, p: i32) {
    let Some(dir) = std::env::var_os("BLIP_FILM") else { return };
    let mut g = FILM.lock().unwrap();
    let f = g.get_or_insert_with(|| {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("film.txt"), "");
        Film { dir, t0: Instant::now(), n: 0, last: HashMap::new() }
    });
    let hash = cv.map_or(0, |cv| cv.px.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &p| (h ^ p as u64).wrapping_mul(0x0000_0100_0000_01b3)));
    if f.last.get(win) == Some(&(x, y, hash)) || f.n > 20_000 {
        return;
    }
    f.last.insert(win, (x, y, hash));
    f.n += 1;
    let (w, h) = cv.map_or((0, 0), |cv| (cv.w, cv.h));
    if let Some(cv) = cv {
        let bytes: Vec<u8> = cv.px.iter().flat_map(|p| p.to_le_bytes()).collect();
        let _ = std::fs::write(f.dir.join(format!("{}.raw", f.n)), bytes);
    }
    if let Ok(mut o) = std::fs::OpenOptions::new().append(true).open(f.dir.join("film.txt")) {
        let _ = writeln!(o, "{:.4} {} {win} {x} {y} {w} {h} {p}", f.t0.elapsed().as_secs_f64(), f.n);
    }
}
