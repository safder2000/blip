//! What the pet wears, and the pickaxes it digs with (docs/coins.md). Everything is drawn from where
//! its eyes and the top of its head are, so it fits every kind of pet, big and small.

use crate::sprites::{col, ellipse, int, Cell, Color, PetLook, Shape, Sprite, Stage, GH, GW};

/// Where the face and the top of the head are for a look (same maths as `build_pet`).
pub(crate) struct FaceGeo {
    /// left / right eye column, eye row, eye height
    pub l: i32,
    pub r: i32,
    pub ey: i32,
    pub eh: i32,
    /// first row of the head (not the ears), and the head's half width and height
    pub top: i32,
    pub rx: f64,
    pub ry: f64,
    pub f: i32,
}

pub(crate) fn face_geo(look: &PetLook) -> FaceGeo {
    let (mut rx, mut ry) = match look.stage {
        Stage::Baby => (5.0, 4.5),
        Stage::Child => (7.0, 6.0),
        Stage::Adult => (9.0, 7.5),
    };
    if look.squash {
        rx += 0.7;
        ry -= 0.8;
    }
    let cx = GW as f64 / 2.0;
    let cy = (GH - 1) as f64 - ry;
    let shape = ellipse(cx, cy, rx, ry);
    let top = shape.iter().map(|p| p.1).min().unwrap_or(0);
    let f = look.facing.signum();
    let d = 3.max(int(rx * 0.45));
    let ey = int(cy - ry * 0.15);
    let eh = if look.stage == Stage::Baby { 1 } else { 2 };
    FaceGeo { l: 16 - d + f, r: 15 + d + f, ey, eh, top, rx, ry, f }
}

/// Put cells on (over whatever is there) and outline them where they touch nothing.
fn put_outlined(g: &mut Sprite, cells: &[(Cell, Color)]) {
    let mine: Shape = cells.iter().map(|c| c.0).collect();
    for &(p, c) in cells {
        g.insert(p, c);
    }
    for &p in &mine {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let n = (p.0 + dx, p.1 + dy);
            if !mine.contains(&n) && !g.contains_key(&n) && (0..GW).contains(&n.0) {
                g.insert(n, col::OUT);
            }
        }
    }
}

/// Like `put_outlined`, and with a dark edge on the pet too, so it stands off ears and fur.
fn put_edged(g: &mut Sprite, cells: &[(Cell, Color)], below: i32) {
    let mine: Shape = cells.iter().map(|c| c.0).collect();
    for &p in &mine {
        for (dx, dy) in [(1, 0), (-1, 0), (0, -1)] {
            let n = (p.0 + dx, p.1 + dy);
            if !mine.contains(&n) && n.1 < below && (0..GW).contains(&n.0) {
                g.insert(n, col::OUT);
            }
        }
    }
    put_outlined(g, cells);
}

/// A wide hat: ears poke through it (feelers and tufts in the middle don't).
fn put_hat(g: &mut Sprite, cells: Vec<(Cell, Color)>, cx: i32, top: i32) {
    let cells: Vec<_> = cells.into_iter().filter(|((x, y), _)| *y >= top || (cx - 3..=cx + 2).contains(x) || !g.contains_key(&(*x, *y))).collect();
    // (the feelers' ends, if they'd show above it)
    let high = cells.iter().map(|c| c.0 .1).min().unwrap_or(top);
    g.retain(|(x, y), _| *y >= high || !(cx - 3..=cx + 2).contains(x));
    let mine: Shape = cells.iter().map(|c| c.0).collect();
    for &(x, y) in &mine {
        if !mine.contains(&(x, y - 1)) && (cx - 3..=cx + 2).contains(&x) {
            g.insert((x, y - 1), col::OUT);
        }
    }
    put_outlined(g, &cells);
}

/// A tall hat, whole and in front of the ears: they peek out behind it (if there's enough of them
/// left to see that it's an ear).
fn put_tall(g: &mut Sprite, cells: &[(Cell, Color)], cx: i32, top: i32) {
    let high = cells.iter().map(|c| c.0 .1).min().unwrap_or(top);
    g.retain(|(x, y), _| *y >= high || !(cx - 3..=cx + 2).contains(x));
    put_edged(g, cells, top);
    let mine: Shape = cells.iter().map(|c| c.0).collect();
    for left in [true, false] {
        let ear = |p: &Cell| p.1 < top && (p.0 < cx) == left && !mine.contains(p);
        if g.iter().filter(|(p, c)| ear(p) && **c != col::OUT).count() < 5 {
            g.retain(|p, _| !ear(p));
        }
    }
    put_outlined(g, cells);
}

/// A picture made of letters with its bottom middle at (x, y): '.' is nothing.
fn drawn(rows: &[&str], x: i32, y: i32, ink: impl Fn(char) -> Color) -> Vec<(Cell, Color)> {
    let h = rows.len() as i32;
    let mut out = vec![];
    for (r, row) in rows.iter().enumerate() {
        let w = row.chars().count() as i32;
        out.extend(row.chars().enumerate().filter(|(_, ch)| *ch != '.').map(|(i, ch)| ((x - w / 2 + i as i32, y - h + 1 + r as i32), ink(ch))));
    }
    out
}

/// Draw what the pet wears (`head` / `face` item ids from blip_core::coins) onto a pet sprite.
pub fn add_wear(g: &mut Sprite, look: &PetLook, wear: &[String]) {
    if wear.is_empty() {
        return;
    }
    let fg = face_geo(look);
    let cx = 16 + fg.f; // the head's middle columns are cx-1 and cx
    let small = look.stage == Stage::Baby;
    for id in wear {
        match id.as_str() {
            "shades" => {
                // big dark lenses over the eyes (4 wide, one row taller), a shine and a bridge
                let dark = 0x14141c;
                let h = fg.eh.max(1);
                let mut cells = vec![];
                for (ex, out) in [(fg.l, -1), (fg.r, 1)] {
                    let (x0, x1) = if out < 0 { (ex - 2, ex + 1) } else { (ex - 1, ex + 2) };
                    for x in x0..=x1 {
                        for y in fg.ey - 1..fg.ey + h {
                            cells.push(((x, y), dark));
                        }
                    }
                    cells.push(((x0 + 1, fg.ey - 1), 0xa9c4ff));
                    if h > 1 {
                        cells.push(((x0, fg.ey), 0x4a5f9a));
                    }
                }
                for x in fg.l + 2..fg.r - 1 {
                    cells.push(((x, fg.ey - 1), dark));
                }
                for (p, c) in cells {
                    g.insert(p, c);
                }
            }
            "specs" => {
                let rim = 0x3a3550;
                let h = fg.eh.max(1);
                for ex in [fg.l, fg.r] {
                    for y in fg.ey - 1..=fg.ey + h {
                        for x in [ex - 2, ex + 2] {
                            if y > fg.ey - 1 && y < fg.ey + h {
                                g.insert((x, y), rim);
                            }
                        }
                    }
                    for x in ex - 1..=ex + 1 {
                        g.insert((x, fg.ey - 1), rim);
                        g.insert((x, fg.ey + h), rim);
                    }
                    // the light on the glass
                    g.insert((ex - 1, fg.ey), 0xeaf4ff);
                }
                for x in fg.l + 3..fg.r - 2 {
                    g.insert((x, fg.ey), rim);
                }
            }
            "hearts" => {
                let (red, light, dark) = (0xff3f6e, 0xffb0c6, 0xc81e4e);
                let mut cells = vec![];
                // (close together on small faces: smaller hearts there)
                let rows: &[&str] = if fg.r - fg.l >= 7 { &["lr.rr", "rrrrr", ".rrd.", "..d.."] } else { &["l.r", "rrr", ".d."] };
                for ex in [fg.l, fg.r] {
                    cells.extend(drawn(rows, ex, fg.ey - 2 + rows.len() as i32, |c| match c {
                        'l' => light,
                        'd' => dark,
                        _ => red,
                    }));
                }
                for x in fg.l + rows[0].len() as i32 / 2 + 1..fg.r - rows[0].len() as i32 / 2 {
                    cells.push(((x, fg.ey), dark));
                }
                for (p, c) in cells {
                    g.insert(p, c);
                }
            }
            "monocle" => {
                let (gold, light, glass) = (0x9a6512, 0xffe27a, 0xf2fbff);
                let h = fg.eh.max(1);
                let ex = fg.r;
                for x in ex - 1..=ex + 1 {
                    g.insert((x, fg.ey - 1), if x == ex - 1 { light } else { gold });
                    g.insert((x, fg.ey + h), gold);
                }
                for y in fg.ey..fg.ey + h {
                    g.insert((ex - 2, y), gold);
                    g.insert((ex + 2, y), gold);
                }
                g.insert((ex - 1, fg.ey), glass);
                // its little chain
                let steps: &[(i32, i32)] = if small { &[(2, 1), (2, 2)] } else { &[(2, 1), (3, 2), (3, 3), (2, 4)] };
                for (k, (dx, dy)) in steps.iter().enumerate() {
                    let p = (ex + dx, fg.ey + h - 1 + dy);
                    if g.contains_key(&p) {
                        g.insert(p, if k % 2 == 0 { gold } else { light });
                    }
                }
            }
            "party" => {
                let (a, b, shade) = (0x3f8cff, 0xffd23f, 0x2f6cd0);
                let mut cells = vec![];
                let half: &[i32] = if small { &[0, 0, 1, 1, 2] } else { &[0, 0, 1, 1, 2, 2, 3] };
                let n = half.len() as i32;
                for (i, hw) in half.iter().enumerate() {
                    let y = fg.top - n + 1 + i as i32;
                    for x in cx - 1 - hw..=cx + hw {
                        // stripes winding round it
                        let c = if (x - cx + 2 * i as i32).rem_euclid(5) < 2 { b } else if x > cx - 1 + hw / 2 { shade } else { a };
                        cells.push(((x, y), c));
                    }
                }
                for (dx, dy, c) in [(-1, 0, 0xffffff), (0, 0, 0xffffff), (-1, -1, 0xffffff), (0, -1, 0xffe0ec), (-2, 0, 0xffc2d8), (1, 0, 0xffc2d8)] {
                    cells.push(((cx + dx, fg.top - n + dy), c));
                }
                put_edged(g, &cells, fg.top);
            }
            "hardhat" => {
                let (light, y1, y2, rim) = (0xffc861, 0xff9f1c, 0xe07f00, 0xb86200);
                let w = (fg.rx * 0.75).round() as i32;
                let mut cells = vec![];
                for (i, hw) in [w - 3, w - 1, w, w].iter().enumerate() {
                    let y = fg.top - 4 + i as i32;
                    for x in cx - 1 - hw..=cx + hw {
                        // a ridge along the middle, light from the left
                        let c = if (cx - 2..=cx + 1).contains(&x) && i < 3 { if x == cx - 2 { 0xfff1a8 } else { light } } else if x > cx + hw - 2 { y2 } else { y1 };
                        cells.push(((x, y), c));
                    }
                }
                for x in cx - 2 - w..=cx + w + 1 {
                    cells.push(((x, fg.top), if x < cx - w + 1 { y2 } else { rim }));
                }
                if !small {
                    // its lamp
                    for (x, y, c) in [(cx - 1, fg.top - 1, 0xfffbe0), (cx, fg.top - 1, 0xfff1a8), (cx - 1, fg.top - 2, 0xffffff), (cx, fg.top - 2, 0xfffbe0), (cx - 2, fg.top - 1, 0x6a5f58), (cx + 1, fg.top - 1, 0x6a5f58), (cx - 2, fg.top - 2, 0x6a5f58), (cx + 1, fg.top - 2, 0x6a5f58)] {
                        cells.push(((x, y), c));
                    }
                }
                put_hat(g, cells, cx, fg.top);
            }
            "flower" => {
                let fx = cx + (fg.rx * 0.5).round() as i32;
                let rows: &[&str] = if small { &["lpl", "pyp", "gpl"] } else { &[".lpp.", "lpppp", "ppyop", "ppoop", "gppd.", "gg..."] };
                let cells = drawn(rows, fx, fg.top + if small { 0 } else { 1 }, |c| match c {
                    'l' => 0xffb3cf,
                    'y' => 0xffe27a,
                    'o' => 0xffc02e,
                    'g' => 0x4caf50,
                    'd' => 0xd9487f,
                    _ => 0xff6fa5,
                });
                put_edged(g, &cells, fg.top + 1);
            }
            "crown" => {
                let rows: &[&str] = if small { &["g..gg..g", "gg.gg.gg", "grgbbgrg", "dddddddd"] } else { &["w...gg...g", "g..gwgg..g", "gg.gggg.gg", "wggggggggg", "grggbbggrd", "dddddddddd"] };
                let cells = drawn(rows, cx, fg.top, |c| match c {
                    'w' => 0xfff6c8,
                    'd' => 0xc98a12,
                    'r' => 0xff4d6d,
                    'b' => 0x4fc3ff,
                    _ => 0xffd23f,
                });
                put_edged(g, &cells, fg.top);
            }
            "beanie" => {
                let (a, b, dark, rib) = (0x2fa39a, 0xf4efe2, 0x1f7f78, 0x57c4ba);
                let w = (fg.rx * 0.75).round() as i32;
                let mut cells = vec![];
                let rows: &[i32] = if small { &[2, 3, 4] } else { &[w - 4, w - 2, w - 1, w, w] };
                let n = rows.len() as i32;
                for (i, hw) in rows.iter().enumerate() {
                    let y = fg.top - n + i as i32;
                    for x in cx - 1 - hw..=cx + hw {
                        // knitted: a band of zigzag
                        let zig = i as i32 == n - 2 && (x - cx).rem_euclid(2) == 0 || i as i32 == n - 3 && !small && (x - cx).rem_euclid(4) == 1;
                        cells.push(((x, y), if zig { b } else if x > cx + hw - 2 { dark } else { a }));
                    }
                }
                let hw = rows[rows.len() - 1] + 1;
                for x in cx - 1 - hw..=cx + hw {
                    cells.push(((x, fg.top), if (x - cx).rem_euclid(2) == 0 { rib } else { dark }));
                }
                let bob: &[&str] = if small { &["bb"] } else { &[".bb.", "bbbb", "bbbs"] };
                cells.extend(drawn(bob, cx, fg.top - n - 1, |c| if c == 's' { 0xd8d0bc } else { b }));
                put_hat(g, cells, cx, fg.top);
            }
            "phones" => {
                let (band, light, cup, soft) = (0x3a3550, 0x7a74a0, 0xff6b5e, 0xffa79c);
                let mut cells = vec![];
                let (mx, my) = (16.0, (GH - 1) as f64 - fg.ry);
                let reach = fg.rx + 0.6;
                // the band follows its head from ear to ear
                for x in (mx - reach) as i32..=(mx + reach) as i32 {
                    let k = 1.0 - ((x as f64 + 0.5 - mx) / (reach + 0.4)).powi(2);
                    let y = (my - (fg.ry + 1.0) * k.max(0.0).sqrt()).round() as i32;
                    if y < fg.ey - 1 {
                        cells.push(((x, y), if x < 14 { light } else { band }));
                        cells.push(((x, y + 1), band));
                    }
                }
                let tall = if small { 2 } else { 3 };
                for side in [-1, 1] {
                    let x0 = if side < 0 { 16 - fg.rx as i32 - 1 } else { 15 + fg.rx as i32 };
                    for y in fg.ey - 1..fg.ey - 1 + tall + 1 {
                        for x in x0..x0 + 2 {
                            cells.push(((x, y), if (side < 0) == (x == x0) { cup } else if y == fg.ey - 1 { light } else { band }));
                        }
                    }
                    cells.push(((if side < 0 { x0 } else { x0 + 1 }, fg.ey), soft));
                }
                put_outlined(g, &cells);
            }
            "wizard" => {
                let (a, light, dark, star) = (0x5b3fc4, 0x7f66e6, 0x3d2a94, 0xffe27a);
                let w = (fg.rx * 0.75).round() as i32;
                let mut cells = vec![];
                // (how far left and right of the middle each row goes: its tip has a bend in it)
                let rows: &[(i32, i32)] = if small { &[(1, 3), (-1, 2), (-1, 1), (-2, 1), (-3, 2)] } else { &[(2, 5), (1, 4), (-1, 3), (-2, 2), (-2, 2), (-3, 2), (-4, 3), (-5, 4)] };
                let n = rows.len() as i32;
                for (i, (l, r)) in rows.iter().enumerate() {
                    for x in *l..=*r {
                        cells.push(((cx + x, fg.top - n + i as i32), if x == *r { dark } else if x == *l { light } else { a }));
                    }
                }
                let stars: &[(i32, i32)] = if small { &[(-1, 2), (1, 1)] } else { &[(-1, 5), (1, 3), (2, 2), (-3, 2)] };
                for (x, up) in stars {
                    cells.push(((cx + x, fg.top - up), star));
                }
                let band = rows[rows.len() - 1];
                for x in band.0..=band.1 {
                    cells.push(((cx + x, fg.top - 1), if (-1..=0).contains(&x) { star } else { 0xc99a2e }));
                }
                for x in cx - 3 - w..=cx + w + 2 {
                    cells.push(((x, fg.top), if x < cx { a } else { dark }));
                }
                put_tall(g, &cells, cx, fg.top);
            }
            "propeller" => {
                let w = (fg.rx * 0.7).round() as i32;
                let mut cells = vec![];
                let rows: &[i32] = if small { &[2, 3] } else { &[w - 3, w - 1, w] };
                let n = rows.len() as i32;
                for (i, hw) in rows.iter().enumerate() {
                    for x in cx - 1 - hw..=cx + hw {
                        // in quarters, like a beach ball
                        let k = (x - cx + 1 + hw) * 4 / (2 * hw + 2);
                        cells.push(((x, fg.top - n + i as i32), [0xff5a5a, 0xffd23f, 0x3f8cff, 0x46c46a][k.clamp(0, 3) as usize]));
                    }
                }
                let hw = rows[rows.len() - 1] + 1;
                for x in cx - 1 - hw..=cx + hw {
                    cells.push(((x, fg.top), if x < cx + hw - 1 { 0xd94343 } else { 0xb03030 }));
                }
                put_hat(g, cells, cx, fg.top);
                // it turns in front of the ears
                let mut cells = vec![((cx, fg.top - n - 1), 0x8a8fa0)];
                let y = fg.top - n - 2;
                // the blades: wide, then seen from the side
                if look.frame % 2 == 0 {
                    for dx in 1..=if small { 3 } else { 4 } {
                        cells.push(((cx - dx, y - (dx > 1) as i32), if dx > 2 { 0xffe27a } else { 0xffd23f }));
                        cells.push(((cx + dx, y - (dx > 1) as i32), if dx > 2 { 0xffb02e } else { 0xffd23f }));
                    }
                } else {
                    cells.push(((cx - 1, y), 0xffe27a));
                    cells.push(((cx + 1, y), 0xffb02e));
                }
                cells.push(((cx, y), 0xff5a5a));
                put_edged(g, &cells, fg.top - n);
            }
            _ => {}
        }
    }
}

/// Head colour of each pickaxe tier.
pub fn pick_color(tier: u8) -> Color {
    pick_inks(tier).1
}

/// Light, middle and dark of each pickaxe's head.
fn pick_inks(tier: u8) -> (Color, Color, Color) {
    match tier {
        1 => (0xd9ad72, 0xb98a52, 0x8a5f34),
        2 => (0xc6ccd4, 0x9aa0a8, 0x6b717c),
        3 => (0xfff3a6, 0xffd23f, 0xd9971a),
        _ => (0xd8fdff, 0x6ff0ff, 0x2fb4d6),
    }
}

/// A pickaxe by itself, for the shop: a blunt wooden one, a chipped stone, a curved golden one with a
/// shine, and a sharp one with facets.
pub fn pickaxe(tier: u8) -> Sprite {
    let head: [&str; 7] = match tier {
        1 => [
            "....mmmmmmm.....",
            "..mlllmmmmmmd...",
            ".mmmm.bhhmmmmd..",
            ".mm...bhh..mmd..",
            ".......hhh......",
            "................",
            "................",
        ],
        2 => [
            "....lllmlmm.....",
            "..lllmmmmmmmd...",
            ".llm..bhhdmmmd..",
            "lm.....hh...mmd.",
            "m......hhh...md.",
            "................",
            "................",
        ],
        3 => [
            "...wllllllmm....",
            ".wlllmmmmmmmmd..",
            "llm...bhhb.mmmd.",
            "lm.....hh....md.",
            "m......hhh....d.",
            "m.............d.",
            "................",
        ],
        _ => [
            "...wwlllllmm....",
            ".wwllmllmmmmdd..",
            "wllm..bhhb.mmdd.",
            "wl.....hh...lmd.",
            "l......hhh...md.",
            "l.............d.",
            "l.............d.",
        ],
    };
    let (light, mid, dark) = pick_inks(tier);
    let ink = |c: char| match c {
        'w' => 0xffffff,
        'l' => light,
        'm' => mid,
        'd' => dark,
        'b' => if tier > 2 { 0x5a5f78 } else { 0x5f3c1c },
        _ => 0x9a6733,
    };
    let mut cells = drawn(&head, 8, 6, ink);
    // the handle
    for k in 0..12 {
        let y = 4 + k;
        cells.push(((7, y), 0xb9813f));
        cells.push(((8, y), 0x8a5a2b));
        if k > 8 {
            cells.push(((7, y), 0x6a4a3a));
            cells.push(((8, y), 0x4d352a));
        }
    }
    let mut g = Sprite::default();
    put_outlined(&mut g, &cells);
    g
}

/// The pickaxe in the pet's paws while it digs: `up` = raised, else swung down in front.
pub fn add_pickaxe(g: &mut Sprite, look: &PetLook, tier: u8, up: bool) {
    let fg = face_geo(look);
    let side = if look.facing < 0 { -1 } else { 1 };
    let (light, mid, dark) = pick_inks(tier);
    let handle = 0x8a5a2b;
    let hx = 16 + side * (fg.rx as i32 + 1) - if side > 0 { 1 } else { 0 };
    let hy = GH - 4;
    let mut cells = vec![];
    // how far the head's points go: a wooden one is short and blunt, a diamond one long and sharp
    let (arm, drop) = match tier {
        1 => (2, 0),
        2 => (3, 1),
        3 => (3, 2),
        _ => (4, 2),
    };
    if up {
        // raised over the shoulder: a long handle up and out, the head across its top
        for k in 0..7 {
            cells.push(((hx + side * (k / 3), hy - k), handle));
        }
        let (tx, ty) = (hx + side * 2, hy - 7);
        for dx in -arm..=arm {
            let c = if dx < 0 { light } else if dx < 2 { mid } else { dark };
            cells.push(((tx + dx, ty + (i32::abs(dx) == arm && drop > 0) as i32), c));
            if i32::abs(dx) < 2 {
                cells.push(((tx + dx, ty - 1), if dx < 1 { light } else { mid }));
            }
        }
        if drop > 1 {
            cells.push(((tx - arm, ty + 2), light));
            cells.push(((tx + arm, ty + 2), dark));
        }
        if tier > 2 {
            cells.push(((tx - 1, ty - 1), 0xffffff));
        }
    } else {
        // swung down: the handle reaches out in front, the head bites into the ground
        for k in 0..6 {
            cells.push(((hx + side * k, hy - 2 + k / 3), handle));
        }
        let tx = hx + side * 6;
        for dy in -arm..=2 {
            let c = if dy < -1 { light } else if dy < 1 { mid } else { dark };
            cells.push(((tx - side * (dy == -arm && drop > 0) as i32, hy + dy), c));
        }
        cells.push(((tx + side, hy - 1), mid));
        cells.push(((tx + side, hy), mid));
        if drop > 0 {
            cells.push(((tx - side, hy + 2), dark));
        }
        if tier > 2 {
            cells.push(((tx + side, hy - 1), 0xffffff));
        }
    }
    let cells: Vec<_> = cells.into_iter().filter(|((x, y), _)| (0..GW).contains(x) && *y < GH).collect();
    put_outlined(g, &cells);
}
