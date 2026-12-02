# Chat (v0.13)

Messages today: a card pops up, Reply opens a one-line box, and the Buddies window has an inbox list.
This turns that into a small chat with one person at a time, adds voice notes, photos and files,
and makes unread messages and timestamps clear. Same theme, same calm.

**Team = group.** There are no groups inside a team and no "send to everyone". You message or
call one person. (P2P transport for teams outside the office: `docs/p2p.md`.)

## Rules

1. **One person at a time.** Every chat is you and one buddy.
2. **Short-lived.** Chats keep the last 7 days (and at most 300 lines). Older lines drop off.
3. **Photos show.** Photos and GIFs appear as previews in the chat (GIFs move); click for the
   big view, with Save. They stay as long as the chat line (7 days). A voice note plays once.
   Files (videos too, with a play icon) are saved to `Downloads/Blip`, then Open / Show.
4. **Small.** Voice notes up to 60 s. Photos up to 5 MB. Files up to 10 MB. (Until P2P lands
   these go through the office network or the Blip server; the limits keep the server light.)
5. **Nothing asks twice.** One card per person, updated in place; no repeated pings.
6. **Calm.** No typing indicators, no "online now" pressure, no read receipts on text. Photos,
   voice notes and files do tell the sender *Opened* / *Played* / *Saved*, so they know it landed.

## Chat window

One window per buddy (title: their name). **Small by default** (460 × 172): their pet, name,
status, the last line, the composer, and **Chat** to open the whole conversation (460 × 620,
**Less** goes back). It opens full by itself only when there's something unread. The window keeps
its bottom edge where it is when it grows, so it never jumps off the pet. Sending from the small window
(a note, photos/files, a voice note) closes it, like the old quick message box; the full view stays
open.

```
┌──────────────────────────────────────┐
│ [pet] shaba                 [📞 Call] │
│       ● Available · nearby           │
├──────────────────────────────────────┤
│               Today                  │
│ ┌──────────────┐                     │
│ │ lunch?       │                     │
│ └──────────────┘                     │
│ ┌──────────────────┐                 │
│ │ ▶ ▂▅▇▃▂▅▆▃▂ 0:12 │                 │
│ └──────────────────┘                 │
│ 10 min ago                           │
│ ─────────────── New ──────────────── │
│                     ┌──────────────┐ │
│                     │ yes, 1:30    │ │
│                     └──────────────┘ │
│                                  now │
│        📞 shaba called · 2 min ago    │
├──────────────────────────────────────┤
│ [+] [ Type a message…      ] [🎤] [➤] │
└──────────────────────────────────────┘
```

- **Bubbles:** theirs on the left (surface colour, thin line), mine on the right (accent-soft).
  Rounded 10, max ~75 % of the width.
- **Grouping:** lines from the same side within 5 minutes sit close together; the time shows once,
  under the last one.
- **Times:** `now`, `4 min ago`, `14:05` (today, over an hour), `Yesterday 14:05`, `Mon 14:05`
  (this week), `3 Dec`. They refresh while the window is open.
- **Day dividers:** `Today`, `Yesterday`, `Mon 1 Dec`, centred and muted.
- **New divider:** an accent line marked *New* above the first unread line when the window opens.
- **Calls** show as one centred muted line with a phone icon, not a bubble.
- **Voice note:** play icon, little level bars, length. While playing the bars fill up. Then:
  *Voice note · Played*. Mine: *Voice note 0:12 · Sent / Played*.
- **Photo:** image icon, *Photo · 340 KB*, **View once** button. The viewer is its own window
  (no save button) and says the photo is gone once it's closed. Then: *Photo · Opened*.
- **File:** file icon, name, size, **Save** button → saved to `Downloads/Blip`, then **Show**
  (opens the folder). Mine: *Sent* → *Saved by shaba*.
- **Sending / receiving:** a thin progress bar inside the bubble (*Sending 45 %*). Failure:
  *Couldn't send* + **Retry**.
- **Composer:** `+` (pick photos or files), the text field, mic, send. Dropping files on the window
  or **Ctrl+V** (Cmd+V on a Mac) adds them too: copied files, or a copied picture such as a
  screenshot (pasted as PNG, or JPEG if that's too big). Nothing goes out until **Send**: what's
  added waits above the composer as small previews / file names, each with an x.
- **Recording:** the field turns into a red dot, `0:07 / 1:00` and a level bar, with **Cancel**
  and **Send**. Stops by itself at 1:00.
- **Limits** only show when hit, as one muted line above the composer: *Photos up to 5 MB*.

## Unread and many people at once

- **Card per person:** a message from shaba shows one card, `shaba`, with the latest line. More
  from shaba while it's up updates the same card: `shaba · 3 new`. Different people get their
  own cards (the existing card stack). Buttons: **Reply** (opens the chat) and **OK** (marks read).
- **Chat already open:** no card, just the soft ding; the line appears in the window.
- **Menu:** the blue message button on a person shows a small red count. The Office header says
  `2 new` when anything is unread.
- **Buddies window:** the old Inbox becomes **Chats**: one row per person with their pet, name,
  the last line, how long ago, and an unread count. Click opens the chat.
- Opening a chat marks everything in it read.

## Wire messages (additions)

Older pets ignore types they don't know, so text keeps working with them.

| Type | Body | Notes |
| --- | --- | --- |
| `msg` | `{text, mid}` | `mid` is new (old pets send none) |
| `media` | `{mid, kind: voice\|photo\|file, name, size, dur, sha, parts}` | sent first |
| `media_part` | `{mid, i, d}` | `d` = base64 of up to 12 KB, in order, each acked |
| `media_seen` | `{mid, how: played\|opened\|saved}` | back to the sender |

Parts are sent one after another on a background thread. On the office network each part is a
normal acked message; through the server they're paced (~100 a second, well under its limit).
The receiver checks the SHA-256 before showing it. Unfinished transfers are dropped after
2 minutes. Received media waits in `<data>/media/` until it's played, opened or saved, and is
deleted after that or after 24 hours.
