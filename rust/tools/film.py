"""Put a game's film (BLIP_FILM=dir) together: every window's pictures at their place, over a plain
backdrop, as a GIF or numbered PNGs. Only what the game itself drew is in it. `--over`: a picture to
put behind it, with its corner at the screen's 0,0.

    python rust/tools/film.py DIR out.gif [--from 2.0] [--to 6.5] [--fps 30] [--crop x0,y0,x1,y1]
                              [--scale 0.5] [--back 3a4a63] [--over desk.png] [--slow 2]
    python rust/tools/film.py DIR sheet.png --at 1.2,1.4,1.6     # some moments side by side
"""
import argparse
import os

from PIL import Image

a = argparse.ArgumentParser()
a.add_argument("dir")
a.add_argument("out")
a.add_argument("--from", dest="t0", type=float, default=0)
a.add_argument("--to", dest="t1", type=float, default=1e9)
a.add_argument("--fps", type=float, default=30)
a.add_argument("--crop")
a.add_argument("--scale", type=float, default=1)
a.add_argument("--back", default="3a4a63")
a.add_argument("--over")
a.add_argument("--slow", type=float, default=1)
a.add_argument("--at")
o = a.parse_args()

shots = []
for line in open(os.path.join(o.dir, "film.txt")):
    t, n, win, x, y, w, h, p = line.split()
    shots.append((float(t), int(n), win, int(x), int(y), int(w), int(h), int(p)))
wins = sorted({s[2] for s in shots}, key=lambda w: 0 if w.startswith("a-") else {"hoop": 1, "pet": 2, "fx": 4}.get(w, 3))
if o.crop:
    box = tuple(int(v) for v in o.crop.split(","))
else:
    seen = [s for s in shots if s[5]]
    box = (min(s[3] for s in seen), min(s[4] for s in seen), max(s[3] + s[5] * s[7] for s in seen), max(s[4] + s[6] * s[7] for s in seen))
back = tuple(int(o.back[i:i + 2], 16) for i in (0, 2, 4))


ground = Image.new("RGBA", (box[2] - box[0], box[3] - box[1]), back + (255,))
if o.over:
    ground.paste(Image.open(o.over).convert("RGBA"), (-box[0], -box[1]))


def picture(s):
    raw = open(os.path.join(o.dir, f"{s[1]}.raw"), "rb").read()
    # premultiplied BGRA -> straight RGBA
    im = Image.frombuffer("RGBa", (s[5], s[6]), raw, "raw", "BGRa", 0, 1).convert("RGBA")
    return im.resize((s[5] * s[7], s[6] * s[7]), Image.NEAREST) if s[7] > 1 else im


def frame(t):
    im = ground.copy()
    for w in wins:
        now = None
        for s in shots:
            if s[0] > t:
                break
            if s[2] == w:
                now = s
        if now and now[5]:
            im.alpha_composite(*fit(picture(now), now[3] - box[0], now[4] - box[1]))
    im = im.convert("RGB")
    if o.scale != 1:
        im = im.resize((int(im.width * o.scale), int(im.height * o.scale)), Image.NEAREST if o.scale > 1 else Image.BOX)
    return im


def fit(p, x, y):
    if x < 0 or y < 0:
        p = p.crop((max(0, -x), max(0, -y), p.width, p.height)) if p.width + x > 0 and p.height + y > 0 else p.crop((0, 0, 1, 1))
    return p, (max(0, x), max(0, y))


if o.at:
    ims = [frame(float(t)) for t in o.at.split(",")]
    cols = 1 if len(ims) == 1 else 2 if ims[0].width > 700 else 3
    rows = -(-len(ims) // cols)
    sheet = Image.new("RGB", (cols * (ims[0].width + 6), rows * (ims[0].height + 6)), (20, 20, 24))
    for i, im in enumerate(ims):
        sheet.paste(im, ((i % cols) * (im.width + 6), (i // cols) * (im.height + 6)))
    sheet.save(o.out)
else:
    end = min(o.t1, shots[-1][0])
    n = int((end - o.t0) * o.fps)
    ims = [frame(o.t0 + i / o.fps) for i in range(n)]
    ims = [im.quantize(128, dither=Image.NONE) for im in ims]
    ims[0].save(o.out, save_all=True, append_images=ims[1:], duration=int(1000 / o.fps * o.slow), loop=0, optimize=True)
print(o.out, os.path.getsize(o.out) // 1024, "KB")
