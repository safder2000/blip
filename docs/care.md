# Looking after the pet

Feeding used to be a button that filled a bar, and being sick a green pet with a pill button. Now
food is a real thing on the taskbar, every pet has its own tastes, and each ailment looks different
and has its own cure, mostly done with your hands. The calm contract in [coins.md](coins.md) still
holds: nothing here asks for attention, and ignoring it is fine.

Code: `blip-core/src/food.rs` and `pet.rs` (rules), `blip-app/src/food.rs` (food on screen),
`blip-app/src/app.rs` (shaking, sneezing, the Feed menu).

## Food

**Feed** in the menu opens a picker: berries, soup, fish, carrot and pizza (meals), cookie, donut,
melon, lolly and cheese (treats). The food pops out on the taskbar and the pet comes to eat it.

| You | The pet |
| --- | --- |
| leave it lying there | trots over and eats it |
| throw it | runs for it and jumps to catch it (a catch is worth extra Fun) |
| dangle it from the mouse | follows your hand and hops up at it |
| give it a meal when it isn't hungry | leaves it for later (eats once Food is under 75) |
| give it something it can't stand | kicks it away, unless it's really hungry (Food under 35) |

- A meal gives 35 Food and 3 Fun, a treat 10 Food and 15 Fun. The same food twice in a row gives
  half the Fun.
- At most 3 pieces lie around. They're still there after a restart. **Clean** clears them away.

## Tastes

Every pet loves one food (+15 Fun) and can't stand another. About half love what their kind tends to
like; the rest are a surprise. Nobody is told: you find out by trying. After that the picker shows a
small heart or cross, and Settings → Pet says so in one quiet line.

## Dirt

Under 65 Clean, mud spots show, up to 8 of them. Pick the pet up and shake it: mud flies off, 6 Clean
a shake (water drops once the mud is gone). **Clean** does it all at once. Shaking a clean pet only
makes it dizzy.

## Ailments

| | Comes from | Looks like | Cure | Gone by itself in |
| --- | --- | --- | --- | --- |
| Cold | Food under 15 or Energy under 10 | red nose, sneezes that push it backwards | soup twice, or a nap of about 15 min | 90 min |
| Tummy ache | more than 4 treats in a short while (they wear off one an hour) | green, burps, won't eat | 6 pats | 40 min |
| Itchy | Clean under 25 | flies, scratching | shake it to 75 Clean, or Clean | 2 h |

**Meds** cures any of them, and is only in the menu when the pet is ill. Being ill costs a little Fun
and pauses coins, but never Health. Only real neglect with you there (no food, very dirty, no fun)
does.

## Calm

- It asks for something it needs after 30 s, then half as often each time, down to every 20 min.
  It doesn't ask at all while it's ill: you can see that.
- After 15 minutes without mouse or keyboard, needs drop about a third as fast and stop at 15, and
  nothing can go wrong. A PC left on over a weekend doesn't cost anyone their pet.
- The pet never explains any of this in its bubbles.

## Testing

`BLIP_DEMO` (with `BLIP_DATA` set to a test folder): `feed-menu`, `serve:ID`,
`food:throw:ID:VX:VY`, `ill:cold|tummy|itchy`, `stat:NAME:VALUE`, `shake`, `pat`. `BLIP_SHOT` with
`BLIP_SEQ=1` saves every drawn frame of the pet. All the art on one sheet:
`cargo run -p blip-ui --example care_preview -- out.bmp`.
