# Coins, digging and the shop (v0.9)

Blip is an office desktop pet that sits on the taskbar all day. This adds a small, slow economy:
the pet finds and digs up coins, you spend them on a few things it wears or uses, and buddies
see what yours wears. It must stay **calm**: nice to glance at, never something that pulls you
away from work. Reviewed by a critic pass before building; their changes are folded in below.

## The calm contract

1. **Nothing asks for attention.** No cards, no sounds, no badges, no reminders, no streaks,
   no daily rewards, nothing that expires. Coins never decay; ignoring them loses nothing. (A game
   somebody started may make a sound, if Blip's sound is on.)
2. **Ignoring it is fine.** A coin on the taskbar gets picked up by the pet itself.
3. **Small on screen.** At most 2 coins lie on the taskbar line (tiny, poop-sized). Dug coins go
   straight into the wallet with a small coin rising over the pet. Digging is a short swing in
   place, no sparks.
4. **Care comes first.** Coins only come while Food, Fun and Clean are 35+, not sick, not asleep.
5. **Only while someone is there.** Earning needs mouse/keyboard input in the last 5 minutes.
   Leaving the PC on overnight earns nothing. Nothing is earned while Blip is closed.
6. **Busy = quiet.** No coins or digging during a Blip call, Do-not-disturb, or when a
   fullscreen app / presentation is in front.
7. **Off switch.** Settings → Pet → "Coins & shop". Off: no coins, no digging, no Shop button.
8. **No surveillance.** Colleagues never see counts (coins, digs, hours). Only what the pet
   wears, its pickaxe, and how many different finds it has. "Show my pet's things to buddies"
   can be switched off.
9. **Finite and honest.** Everything can be had in about ten weeks of normal use from digging alone,
   sooner with games. No paid anything, no loot boxes. New items come with updates, and nothing in the
   shop says that they're new.

## Earning

| What | How often (awake, cared for, someone there) | Gives |
| --- | --- | --- |
| Finding | every 25–35 min | 1 coin, dropped on the taskbar next to the pet |
| Digging (needs a pickaxe) | every 20–30 min, a ~3 s swing | wooden 2 · stone 3 · gold 5 · diamond 8, straight to the wallet |
| A find | 3% of digs, any pickaxe | a curio for the Finds shelf (the gem is also worth 25 coins) |

The pet walks over and picks up a coin on the taskbar after a little while; clicking it picks it
up right away. Throwing and petting keep Fun up (which keeps coins coming) but never pay coins.

About 7 cared-for hours a day: wooden ≈ 50/day, stone ≈ 68, gold ≈ 104, diamond ≈ 158.

## The shop

A normal window from the menu's **Shop** button. The header shows the wallet and, when coins
have paused, one muted line saying why ("Blip is bored", "asleep", "you're away"...).

| Item | Kind | Price |
| --- | --- | --- |
| Wooden pickaxe | pickaxe | 15 |
| Stone pickaxe | pickaxe | 150 |
| Gold pickaxe | pickaxe | 450 |
| Diamond pickaxe | pickaxe | 1200 |
| Sunglasses | face | 30 |
| Heart glasses | face | 45 |
| Round glasses | face | 50 |
| Monocle | face | 140 |
| Woolly hat | head | 35 |
| Party hat | head | 40 |
| Flower | head | 80 |
| Headphones | head | 90 |
| Hard hat | head | 120 |
| Wizard hat | head | 260 |
| Propeller cap | head | 600 |
| Crown | head | 1500 |
| Energy pill | use: +40 Energy now | 20 |
| Sleep pill | use while asleep: this nap recovers 3× faster | 15 |
| Basket | thing | 50 |
| Hoops | game | 4 |
| Plasma | game | 10 |
| Jungle drive | game | 15 |

Pickaxes replace each other (no selling). One hat and one pair of glasses can be worn at a time;
the pet chirps once when it puts on something new. Wearables show in every pose except the
curled-up ball. Each of the four pickaxes looks its own while digging. Wallet, wardrobe and finds belong
to the person: they carry over to a new egg.

What there is for Plasma and for Jungle drive is listed with those games, below.

Ids are for ever. One that has been released never changes and never goes, new ones are added at the end
of the list, and a save with an id this Blip doesn't know keeps it. So somebody can go back to an older
Blip and on to the new one again, and still has everything.

## Looking around the shop

The shop is a page of Settings (the menu's Shop button opens it there), with your coins at the top. It
shows one shelf at a time: **Wear**, **Games**, **Plasma**, **Jungle drive**, **Tools** (pickaxes and
pills) and **Finds**. The tabs stay where they are, whatever is open.

Over the shelf is a small show window with your own pet in it. Point at a hat or glasses and it tries
them on; point at anything else and that's in the window, with what it does and what it costs. A thing
that's too expensive says how many coins are missing, and a thin line under its price shows how far you
are. Nothing blinks and nothing asks to be bought.

Every thing has a picture of its own, drawn in code (`shelf.rs`; the vehicles and Plasma's looks draw
themselves): games are small scenes with your pet in them, as it looks now. A frame and **ON** mean it's
worn or in use, a tick that it's yours, a dim price that it's too much for now. The button underneath
does it: buy, Wear / Take off, Use / Put away, Play. In a narrow window the list on the left shrinks to
its icons.

**Music controls** aren't sold: Settings -> Menu -> Music controls adds a Music row to the pet's
menu with previous, play/pause and next buttons for whatever is playing (the same as the
keyboard's media keys). The menu stays open while you use them.

## Things

**Basket** (50 coins). Somewhere to put your pet away. It sits on the taskbar; drop or throw the
pet in, or pick **Into the basket** in the menu and it walks over and hops in. Inside, just its
head peeks over the rim; it doesn't wander or dig for coins while it's in there (alarms and
games still bring it out). **Out of the basket** in the menu, or tip the basket over.

Grab the basket anywhere and it hangs from that point under the mouse, swinging with how you
move it. Let go and it flies off with that momentum, spinning, and lands upright, on its side
or upside down depending on how it comes down. Tip it far enough and the pet tumbles out.
"Put away" in the shop takes it off the taskbar.

## Games

Games are add-ons: they are **not** part of Blip. Only someone who gets one in the shop downloads
it (from the GitHub release matching their Blip, checked against its SHA-256); everyone else
never has it on disk, and nothing runs until it's played.

**Hoops** (4 coins). The pet walks over to a slingshot standing on the ground at the left of the
screen, hops in and curls into its ball. Pull it back, let go, and get it through a hoop hanging
on the right edge of the monitor; after every basket the hoop moves to a new height, anywhere from
near the ground to near the top (always within reach). Once the ball has landed and can't go in any
more, the pet vanishes in a puff of stars and pops up in the slingshot, ready for the next shot, in a
tenth of a second. About once in 12 shots, never twice in a row, it makes its own way back instead
(strolling, dashing, hopping, rolling, seeing stars first, a cheer after a basket...). There's only
one pet: Blip's own pet is the one playing, and it's back on the taskbar where the game ended.

While you pull, a few dots show the start of the path it'll take. A leather grip on the
slingshot's trunk sets the power: slide it up for harder shots, down for gentler ones (the little
notches beside it go from green to red); Blip remembers it. In a hurry? Once the ball has touched the
ground, press on the pet or the slingshot and it's back in the pouch at once. No sad faces in a game,
whatever its stats.

No end: play as long as you like. Right-click, or the little x by the score, stops. Drag the
slingshot by its wood onto another screen to play there. The score is a small quiet label by the
hoop. Each basket pops a coin out of the net that flies up to the score; buddies see your best
score. It runs as its own small program (`blip-hoops`).

A harder shot pays more. An ordinary basket stays as quiet as ever; a trick shot shows its name and
multiplier ("BANK SHOT x3") and sends out that many coins, with a flash that grows with it.

| Shot | Pays | For someone aiming straight | Going for it |
| --- | --- | --- | --- |
| an ordinary basket | 1 | 70 in 100 baskets | |
| Clean shot: touches nothing | x2 | 16 | 15-45% |
| Off the wall the hoop hangs on | x2 | 14 | 35-65% |
| Bounce shot: in after hitting the ground | x2 | 1 | 45-90% |
| Bank shot: off the wall behind the slingshot | x3 | 0 | 45-90% |
| Sky shot: a whole screen over the top and back down | x3 | 0-1 | 35-65% |
| Corner hoop (gold rim): one of the highest places, 1 hoop in 10 | x3 | | |
| From below: up through the hoop | x5 | 1 | 20-50% |

Two or more at once count as the best one plus 1 ("BANK + BOUNCE x4"), so from below stays the
special one (6 at most). The odds come from simulated play with a person's wobbly aim
(`hoops/odds.rs`). Up through the hoop and back down again is one shot. The whole ball has to come
out over the rim: poking it up into the net and falling back is an ordinary basket.

**Plasma** (10 coins). A super-powered slingshot, played right on the desktop. The slingshot stands on
the taskbar at the left like Hoops' own; walls slide in from the edges of the screen and a portal
opens somewhere on it. The pet runs over, hops in and curls up. Press on it, pull back and hold: it
charges for about a second, pulling light in, one arc of its ring for every bounce the shot will
have in it. Let go and the pet is off across the whole screen like a bolt, far faster than the
hardest throw in Hoops, off the real edges and the walls, leaving a trail of plasma that turns hotter
with every bounce and takes over a second to fade. Into the portal.

At every bounce the light runs off along the wall both ways, round its corners, a few thin sparks leave
the way the pet does, and a bright point marks where the path turned. The first bounce of a shot is the
quietest and each one after it a little stronger; the portal stays the biggest moment.

There's no board and no background: only the game's own things are drawn, over whatever is open, and
only the slingshot, the pet and the little label by it can be clicked. Everything else goes on
working as always, right through the walls. The trail has a dark haze around it so it shows on a
white page as well as on a dark one.

- **No instructions.** Nothing in the game says what to do. The charge building up, the ring filling and
  the dots show it. Words are only for the level, the try, the coins and the names of shots.
- **Never straight.** Walls, corners, slopes and diamonds are always in the way of the direct shot,
  so you bank it. Red voids swallow the pet instead of bouncing it.
- **A portal, not a hoop.** The bolt comes at it from any side, off any wall. A hoop only makes sense
  from above, with gravity; a glowing round portal reads at a glance from everywhere, and swallowing
  a bolt of energy is just what a portal would do.
- **The dots only show the start:** to the first bounce and a little on (the second one on levels 1-3).
  Working out the rest is the fun. The last miss stays on as a faint line to correct from, and
  after every 4 misses the dots reach one bounce further, so nobody stays stuck.
- **Let go too early** and the shot has fewer bounces in it and fizzles out.
- **Levels.** Laid out for the screen they're played on, whatever its size and shape. 1-10 are made
  by hand, one idea at a time, and fitted to the screen (where one can't be, it's made up instead).
  From 11 on they're made up from their own number: walls go up at random and a solver tries every angle, all the way round, until there's a
  level with a way in that's wide enough to aim for, enough bounces, never a straight shot, and
  no more than a few lucky angles. Hard levels (11+) need 2-3 bounces and expert ones (21+) leave the
  least room. The next level comes by itself; next time you go on where you stopped, with the same
  number of tries.
- A miss costs nothing: the pet vanishes in a puff and pops up in the slingshot a tenth of a second
  later, as in Hoops. Pressing on it or the slingshot once it has landed does the same at once. About
  once in 6 misses, when nothing's in its way, it runs back by itself.

Right-click or the x by the score stops. Drag the slingshot by its post to the other side of the
screen or onto another one: the level is laid out anew there. Buddies see the last level you did.
It's its own small program too (`blip-plasma`).

**It sounds like a little tune.** Small retro sounds, round and quiet. A soft hum rises with the charge,
with a faint tick for every bounce that's loaded; every bounce is a small bell one step higher in the
same scale; the portal swallows, then the chord the notes were leading to rings out, a note or two
richer from x3 on. A miss only fizzles, softly. Walls, the menu and the pet popping up again make no
sound. All of it is quieter than Blip's own chirps.

**No sound unless Blip's own sound is on** (Settings, off by default), and at Blip's volume. It's silent
on Do-not-disturb, while a call or an alarm rings and while people talk, also when that starts in the
middle of a game.

The gear next to the score has these switches, all of them remembered:

- **Sound**, on to begin with: mutes this game alone. When Blip's own sound is off it says so instead.
- **Use all my screens** (only there with more than one, off to begin with). The bolt flies from one screen to the next
  where their edges touch, over a taskbar in between too, and bounces where there's no neighbour.
  Screens of different sizes leave corners nobody can see; those are solid, and nothing needed to
  win is ever in one. On three levels out of four the portal is on another screen.
- **Play in a box** (off to begin with). A chamber of light unfolds on the taskbar with its own slingshot and its own
  levels, for who'd rather keep the rest of the screen free. Drag it by its top edge. It pays the
  same out of the same hourly limit, and remembers its own level.

Whoever has the game finds other looks for it in the shop. They're only looks: how it flies and what it
pays stays exactly the same, and every colour keeps its dark haze, so it shows on white and on dark.

| For Plasma | Kind | Price |
| --- | --- | --- |
| Lime, Rose, Ember, Gold, Aurora | colour of the bolt, its trail and its sparks | 10, 10, 25, 40, 90 |
| Doughnut, Stone ring, Black hole | portal | 45, 70, 150 |
| Wooden fork, Crystal | slingshot | 30, 100 |

What's bought is on right away. To change it, click its little picture in the game's own menu (the
gear), or Use / Put away in the shop; the ones it came with stay there too. The menu only has a row for
what somebody has something of.

If a screen is plugged in, unplugged or changed during play, the level is laid out again on what's
there, on a screen that's still there. A shot in the air at that moment doesn't count as a try.

| Shot | Pays |
| --- | --- |
| in the portal | 1 |
| Double bank: 2 bounces | x2 |
| Triple bank: 3 bounces | x3 |
| Quad bank: 4 bounces | x4 |
| Pinball: 5 bounces or more | x5 |
| First try | x2 |
| Hard level (11-20) | x2 |
| Expert level (21 and up) | x3 |

The best one counts, plus 1 when there's more than one ("TRIPLE + FIRST TRY x4"), so 6 at most, the
same as in Hoops. Levels only go forwards, so a first try can't be had twice.

**Jungle drive** (15 coins). A strip of jungle grows out of the taskbar, a quarter to a third of the
screen high, and the pet drives through it. Hold the mouse button for gas, let go to roll out; in the
air gas lifts the nose and letting go drops it. The rest of the screen stays free. The track makes itself
up and never ends. It comes with a jeep; more is in the shop (below). Right-click or the x on the sign stops, and next time it goes on where it
stopped. Buddies see how many kilometres you got. More in `docs/jungle-drive/concept.md`; it's its own
small program (`blip-jungle`).

| What | Pays |
| --- | --- |
| 10 bananas | 1 |
| Big air: 0.9 seconds or more off the ground | x2 |
| River jump: over the water without a splash | x2 |
| Wheelie: a second or more on the back wheel | x2 |
| Backflip | x3 |

A trick only counts once it's back on its wheels. The best one counts, plus 1 when there's more than one
("FLIP + AIR x4"). A test (`jungle/tricks.rs`) has a simulated driver do each of them.

Whoever has the game finds more for it in the shop. Nothing of it is needed to get through the track.

| For Jungle drive | Kind | Price |
| --- | --- | --- |
| Buggy, Motorbike, Monster truck | vehicle | 80, 160, 300 |
| Mud, Smooth, Balloon tyres | tyres | 30, 45, 60 |
| Long springs | built in | 50 |
| Big engine | built in | 120 |
| Leaf green, Sky blue | paint | 10 |
| Zebra, Ladybird, Tiger, Macaw | paint | 30, 40, 60, 100 |

The list is `blip_core::parts`, apart from the shop's other items: parts can't be worn or swapped, and
buddies aren't sent them (a Blip reads 16 ids of what a buddy owns, and hats could drop off the end).
They're kept in the same `owned` list; an older Blip that finds them there leaves them alone. An id that
has been released never changes.

Vehicle, tyres, paint and built-in parts can be changed in the game's garage or in the shop. Both write
the same line (`--keep`, below), and what's just been bought is on.

### What games pay

All games together give at most 40 coins an hour. Once those are gone you can play on; shots still
get their name, and the label says in how many minutes there's more.

A game tells Blip about every single coin with its own line, `{"coin":1}` (x5: five of them). Blips
from before trick shots pay one coin a line, so an old Blip with a new game, or the other way
round, pays exactly what the game showed. New games must do the same: `blip-core/src/games.rs` has
the rules and the hourly limit, `blip-app/src/games/` the flash, the banner and the coins.

A game that wants to go on next time says how far it has got, `{"keep":"7.2 b3.0"}` (Plasma: level 7
after 2 tries, level 3 in the box): Blip keeps that text as it is and hands it back with `--keep`.

Blip starts every game with `--sound N`: its own volume, or 0 for no sound (its sound is off, or
Do-not-disturb, a call, an alarm). When that changes during a game it writes `{"sound":N}` to the
game's stdin. A game without that flag makes no sound. `blip-app/src/games/sound.rs` does all of it,
and makes the sounds in code: short ones that overlap, and ones that keep running, like an engine.

**Another game** is an item in the shop (`coins::ITEMS`), a line in `games::GAMES` (icon, colour, what
its score is called), a program `blip-<id>` in `blip-app` and its name in `release.yml`. The menu,
the shop, the download, buddies and the hourly limit go by that list.

## Finds shelf

Rare curios from digging: bottle cap, old key, snail shell, fossil, gem. Shown on a shelf in the
shop, unfound ones as "?". The number of different finds is the one thing buddies can see.

## Trading

Buddies can swap **wearables**: in the Buddies window, "Swap" on a buddy → pick one of yours and
one of theirs → they get a card "Ana wants to swap her Party hat for your Sunglasses" with
Swap / No thanks. Nothing is ever given away: it's always one for one, both say yes, and an
offer lapses after 5 minutes. Pickaxes, pills and finds can't be traded (they show effort).

Nothing gets lost or doubled on the way. Whoever says yes only changes their own side once the other
Blip has the answer; if it can't be reached, nothing is swapped on either side. An offer survives a
restart, and a thing that's in one can't be bought or offered again meanwhile. Each Blip says how many
wearables it knows (one that says nothing knows the first six), and only those can be offered to it or
asked of it, so a new hat never ends up in an older Blip that can't show it.

## Also in this update

- The menu's three bars get icons (bowl = Food, ball = Fun, moon = Energy).
- The **Play** button goes; playing is throwing and petting. Its place becomes **Shop**. The pet
  never explains itself or gives instructions: people find out by playing.
