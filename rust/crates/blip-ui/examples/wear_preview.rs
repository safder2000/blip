//! Preview sheet of what pets wear, the pickaxe swing and the coin:
//!     cargo run -p blip-ui --example wear_preview -- <out.bmp> [faces|hats|new|picks]

use blip_pet::sprites::{add_pickaxe, add_wear, build_pet, coin_color, PetLook, Stage, COIN, SPECIES};
use blip_ui::{sprite_bounds, Canvas};

fn save_bmp(cv: &Canvas, path: &str) {
    let (w, h) = (cv.w as u32, cv.h as u32);
    let mut out = Vec::new();
    out.extend_from_slice(b"BM");
    for v in [54 + w * h * 4, 0, 54, 40] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    for v in [0u32, w * h * 4, 2835, 2835, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for px in &cv.px {
        let c = if px >> 24 == 0 { 0x4a4f5a } else { *px };
        out.extend_from_slice(&(c | 0xff00_0000).to_le_bytes());
    }
    std::fs::write(path, out).unwrap();
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "wear.bmp".into());
    let part = std::env::args().nth(2).unwrap_or_default();
    let p = 3;
    let things = ["shades", "specs", "hearts", "monocle", "party", "flower", "hardhat", "crown", "beanie", "phones", "wizard", "propeller"];
    let picks = ["UP1", "UP2", "UP3", "UP4", "DOWN1", "DOWN2", "DOWN3", "DOWN4"];
    let rows: &[&str] = match part.as_str() {
        "faces" => &things[..4],
        "hats" => &things[4..8],
        "new" => &things[8..],
        "picks" => &picks,
        _ => &things,
    };
    let (cw, ch) = (31 * p, 34 * p);
    let mut cv = Canvas::new(cw * SPECIES.len() as i32 * 3, ch * rows.len() as i32);
    for (i, sp) in SPECIES.iter().enumerate() {
        for (k, stage) in [Stage::Adult, Stage::Child, Stage::Baby].into_iter().enumerate() {
            for (r, what) in rows.iter().enumerate() {
                let dig = what.starts_with("UP") || what.starts_with("DOWN");
                let palette = ["gold", "sky", "peach", "cocoa", "snow", "gold", "plum"][i];
                let look = PetLook { stage, palette, mood: "normal", frame: (i % 2) as u32, facing: dig as i32, squash: false, blink: false, species: sp };
                let mut g = build_pet(&look);
                add_wear(&mut g, &look, &[if dig { "hardhat".to_string() } else { what.to_string() }]);
                if dig {
                    add_pickaxe(&mut g, &look, what.as_bytes()[what.len() - 1] - b'0', what.starts_with("UP"));
                }
                let (bx, by, bw, bh) = sprite_bounds(&g);
                let x = (i as i32 * 3 + k as i32) * cw;
                cv.sprite(&g, x + (cw - bw * p) / 2 - bx * p, (r as i32 + 1) * ch - 2 * p - (bh + by) * p, p);
            }
        }
    }
    // the coin
    for (y, row) in COIN.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if let Some(c) = coin_color(ch) {
                cv.rect(x as i32 * p, y as i32 * p, x as i32 * p + p, y as i32 * p + p, c);
            }
        }
    }
    save_bmp(&cv, &path);
    println!("wrote {path}");
}
