# Jungle drive

Blip's third game: the pet drives through a jungle that grows along the bottom of the real desktop.
It's built: `rust/crates/blip-app/src/jungle/`, its own small program (`blip-jungle`), 15 coins in the
shop. [sketch.html](sketch.html) is the rough sketch it started from (open it in a browser).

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

## How it came out

### Height

- The strip is as wide as the screen and stands on the taskbar. Everything in it is drawn in pixels of
  one size, as big as fits: 112 of them high, and never more than a third of the working area. On most
  screens that's 29-33%. Where it would come out lower than a quarter there's more earth at the bottom.
- Nothing leaves the strip: not the highest jump, not the tallest palm. Jumps go far rather than high.
- `place.rs` works it out, and its test goes through 16 kinds of screens.

### Driving

- One button. Held: gas, and in the air the nose comes up. Let go: it rolls, and the nose drops.
- Pressing anywhere on the jungle is gas. Clicks between the palms and above go to the windows behind.
  The right mouse button or the x on the sign stops.
- Tip over and the pet tumbles out, then it's back on its wheels where it was. A crash costs nothing.
  The third time at the same spot, or stuck for 6 seconds with the gas down, it's put past it.
- A wooden sign in the corner shows the distance, the bananas and the coins. Drag it to another screen
  and the jungle grows there instead.

### Vehicles, tyres, paint and what's built in

The game comes with the jeep on all-round tyres, and that gets through everything. The rest is bought in
the shop, with coins, once you have the game:

| What | Price | Feels like |
| --- | --- | --- |
| Buggy | 80 | light and quick, flies far, tips easily |
| Motorbike | 160 | best for flips, hardest to land |
| Monster truck | 300 | slow and steady, climbs anything, a deep engine |
| Mud tyres | 30 | hold in mud and on wet banks; slower on wood and stone |
| Smooth tyres | 45 | the fastest, on bridges, trunks and stone; slide in mud |
| Balloon tyres | 60 | soft landings, good in water; slow to speed up |
| Long springs | 50 | it bounces less and tips over less often |
| Big engine | 120 | pulls harder and goes about a tenth faster, with a deeper sound and a scoop |
| Paint: Leaf green, Sky blue | 10 each | |
| Paint: Zebra, Ladybird, Tiger, Macaw | 30, 40, 60, 100 | on every vehicle |

- Everything together is 1095 coins, less than a diamond pickaxe. The usual income is 50 to 160 a day.
- Whatever's new is on the next time you drive. A board next to the sign has a small picture for
  everything there is to change (a car, a wheel, a brush, an engine, a spring). It's there while the
  vehicle stands and while the mouse is near, not while driving. A tap on the standing vehicle or on a
  wheel does the same.
- The list is `blip_core::parts`: id, name, price, what it changes. Ids never change. What a part does is
  in `jungle/cars.rs`, what it looks like in `jungle/garage.rs`. `garage::pictures()` paints every part
  by itself at a small size, and the shop shows those.
- They're in the same `owned` list as everything else that's been bought. Blip starts the game with
  `--have jungle-buggy,jungle-mud`, and the game remembers what's chosen in its `--keep` line. Buddies
  don't get to see them, and they can't be swapped.

### The track

- Built from pieces: hills, ramps, rope bridges, mud, stepping stones, fallen trunks, streams, stone
  steps and rivers to jump over. A stretch is 150 m, made from the track's number and its own, so it can
  be made again for a test.
- **Every stretch is driven by a simulated driver before it's used**, with every vehicle on plain tyres.
  One that can't be passed is thrown away and made again.
- It gets harder slowly with the distance and never stops: steeper, longer gaps, more mud.
- Every 750 m the jungle changes: riverbank, deep jungle, ruins, rain.
- One endless drive. The next time it goes on where you stopped, on the same track.

### Coins

- Ten bananas are a coin. Tricks pay through the shared celebration: see the table in
  [coins.md](../coins.md), and its rules (40 coins an hour for all games together).
- `--keep` remembers the track, the distance, what's chosen, the bananas and the sound switch.
- Buddies see how many kilometres you got.

### Engine sound

- Our own code, no recordings and no sound files (`engine.rs`). Every cylinder that fires pushes into
  an exhaust pipe and a silencer; the revs, the gears and the gas come from how it really drives. Each
  vehicle has its own number of cylinders and gears, so each sounds different.
- It's quieter than Blip's own sounds, calms down in top gear, and goes off after a few seconds of
  standing about.
- It keeps to Blip's Sound switch and volume (off until someone turns it on) and is silent during calls
  and Do-not-disturb. The sign has a switch for the game alone.

## Testing it

The switches are at the top of `jungle/main.rs`. `cargo test --release -p blip-app --bin blip-jungle`
drives a few dozen stretches; with `hundreds -- --ignored --nocapture` it's 320 of them with every
vehicle on every kind of tyres, with the big engine and with the long springs. `engine_wav` (also
ignored, needs `BLIP_SHOT=<folder>`) writes each engine to a sound file. On every push GitHub runs the
tests on Windows and on a Mac, and lets the game drive itself there.
