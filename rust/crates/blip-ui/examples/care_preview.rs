//! Preview sheet of care (docs/care.md): the foods, a pet eating, mud, and each ailment:
//!     cargo run -p blip-ui --example care_preview -- <out.bmp>

use blip_core::food::FOODS;
use blip_pet::sprites::{self, add_ailment, add_mud, build_pet, PetLook, Sprite, Stage, SPECIES};
use blip_ui::{scene, Canvas};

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
    let path = std::env::args().nth(1).unwrap_or_else(|| "care.bmp".into());
    let p = 4;
    let (cw, ch) = (44 * p, 36 * p);
    let mut cv = Canvas::new(cw * 7, ch * 8);
    // the foods on their own
    for (i, f) in FOODS.iter().enumerate() {
        let mut g = Sprite::new();
        for (x, y, c, _) in sprites::food(f.id) {
            g.insert((x, y), c);
        }
        cv.sprite(&g, 4 * p + i as i32 * 26 * p, 8 * p, 2 * p);
    }
    let draw = |cv: &mut Canvas, col: i32, row: i32, sp: &str, pal: &str, stage: Stage, mood: &str, mud: u8, ill: &str, eat: Option<(&str, f64, i32)>| {
        let facing = eat.map_or(0, |e| e.2);
        let look = PetLook { stage, palette: pal, mood, frame: 2 + col as u32, facing, squash: false, blink: false, species: sp };
        let mut g = build_pet(&look);
        add_mud(&mut g, &look, mud);
        add_ailment(&mut g, &look, ill);
        if let Some((food, k, f)) = eat {
            scene::add_food(&mut g, food, k, f > 0);
        }
        cv.sprite(&g, col * cw + 6 * p, row * ch + 7 * p, p);
    };
    for (i, sp) in SPECIES.iter().enumerate() {
        let i = i as i32;
        draw(&mut cv, i, 1, sp, "peach", Stage::Adult, "eat", 0, "", Some((FOODS[i as usize].id, [0.0, 0.3, 0.6][i as usize % 3], if i % 2 == 0 { 1 } else { -1 })));
        draw(&mut cv, i, 2, sp, "cocoa", Stage::Adult, "normal", (i + 2).min(8) as u8, "", None);
        draw(&mut cv, i, 3, sp, "mint", Stage::Child, "normal", 8, "", None);
        draw(&mut cv, i, 4, sp, "sky", Stage::Adult, "sad", 0, "cold", None);
        draw(&mut cv, i, 5, sp, "gold", Stage::Adult, if i % 2 == 0 { "held" } else { "sad" }, 6, "itchy", None);
        draw(&mut cv, i, 6, sp, "sick", Stage::Adult, "sick", 0, "tummy", None);
        draw(&mut cv, i, 7, sp, "pink", Stage::Baby, "sad", 4, "cold", None);
    }
    save_bmp(&cv, &path);
    println!("wrote {path}");
}
