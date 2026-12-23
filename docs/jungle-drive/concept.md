# Jungle drive (concept, nothing built yet)

Blip's third game: the pet drives through a jungle that grows along the bottom of the real desktop.
Open [sketch.html](sketch.html) in a browser for a rough, playable version (hold the mouse button or
the space bar for gas, let go to roll; the sound button turns the engine on). The sketch shows the
feel and the look. It has one vehicle, one kind of tyre, and doesn't keep to the height below.

## Decided

1. **Its own look.** Nothing like Plasma: mud, palms, logs, rope bridges. No glow, no neon, no space.
2. **On the desktop, no background.** Only the game's own things are drawn, over whatever is open.
3. **Low.** It's a strip along the bottom, somewhere between a quarter and a third of the screen's
   height, so the rest of the screen stays free to work in.
4. **Everything in it belongs to the jungle:** what's in the way, what you jump off, what you collect.
5. **Several vehicles**, and you can change between them.
6. **Tyres can be changed** too.
7. **The track is made up by the game** (procedural), so it never runs out.
8. **The engine sound is part of this game:** it climbs with the revs and drops at each gear change.
9. **No instructions**, as everywhere in Blip: people find out by playing.

## Suggested (change freely)

### Height

- Ground, plants and vehicle: about a **quarter** of the working area. On a 1536 x 912 one that's
  about 230 px.
- Nothing ever goes above a **third** (about 300 px there): not the highest jump, not the tallest
  palm. Jumps go far rather than high, and the ground dips so there's room to fly.
- The best height is something to feel, so make it one number and try 1/4, 0.3 and 1/3 early on.
- It runs the whole width of the screen the pet is on, standing on the taskbar.

### Driving

- One button. Held: gas, and in the air the nose comes up. Let go: it rolls, and the nose drops.
- Pressing on the vehicle or the ground is gas. Clicks between the palms and above go to the windows
  behind, as in Plasma. The right mouse button or the little x stops.
- Tip over and the pet tumbles out, then pops back in where it was. A crash costs nothing.

### Vehicles

Each has to *feel* different, not just look it:

| Vehicle | Feels like |
| --- | --- |
| Jeep | the all-rounder you start with |
| Buggy | light and quick, flies far, tips easily |
| Monster truck | slow and steady, climbs anything, a deep engine |
| Motorbike | two wheels, best for flips, hardest to land |

### Tyres

Tyres change grip, so which ones are best depends on what the track is made of:

| Tyres | Good on | Bad on |
| --- | --- | --- |
| All-round | everything, a bit | |
| Mud | mud, wet banks | slow on wood and stone |
| Smooth | bridges, logs, stone: fastest | slides in mud |
| Balloon | soft landings, shallow water | slow to speed up |

### Changing them

A tiny garage: press on the vehicle while it stands still and it steps through what you have. No
window, no menu, no text.

### The track

- Built from pieces: hills, log ramps, rope bridges, mud pits, stepping stones, fallen trunks, a
  stream to splash through. Which ones come next is drawn at random, never the same one twice
  in a row.
- Made from a number, like Plasma's levels, so a stretch can be made again for a test.
- **Every stretch is driven by a simulated driver before it's used**, with every vehicle and the plain
  tyres. One that can't be passed is thrown away.
- It gets harder slowly with the distance and doesn't stop at some level: steeper, longer gaps, more mud.
- The jungle changes on the way: riverbank, deep jungle, ruins, a rainy stretch.

### Coins

- Coins lie on the track. Big air x2, a flip x3, through the shared celebration in `games/fx.rs`.
- The rules in [coins.md](../coins.md) hold: one line per coin, 6 at most for one trick, 40 an hour
  for all games together.
- `--keep` remembers the best distance, the vehicle and the tyres.

### Engine sound

- Worked out live from revs, gear and gas, in our own code; no sound files, like `sound.rs`. Each
  vehicle has its own number of cylinders and gears, so each sounds different.
- Don't copy code from the saved engine-sound page in `yolo/revving-mirror`: it's someone else's work
  and no licence was found with it.
- It keeps to Blip's own sound setting and volume, which is off until someone turns it on, and is
  silent during calls and Do-not-disturb. This is an office.
- Games don't make any sound yet, and aren't told about that setting. Both have to be added.

## Still open

- Are vehicles and tyres bought with coins, or found by driving far?
- The game's name, and its price in the shop (Hoops is 4, Plasma 10).
- One endless drive, or stretches with an end?

## Building it

- Start from the branch `claude/plasma-slingshot-075d04`, not from `main`: what games share
  (`src/games/`, the coin rules, `--keep`) isn't on `main` yet.
- "Another game" in [coins.md](../coins.md) lists what a new game needs. Its program would be
  `src/jungle/`, `blip-jungle`.
- Plasma and Hoops may be worked on at the same time. Leave `src/plasma/` and `src/hoops/` alone, and
  keep changes to the shared files small.
- First thing to try: one vehicle on a made-up track at the right height, on the real desktop.
  Vehicles, tyres and the engine come after that feels good.
