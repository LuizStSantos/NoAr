**Scheduler**
================

The scheduler plays events over whatever is on air: a commercial break, a
clip, or a live source with a start and an end. Events run once or on chosen
weekdays, and the output never stops while they take over.

Open **Scheduler** in the web interface, drag a file or a live onto the
timeline and choose how it goes on air.

When file names are too long for the materials list, drag its right edge to
widen it (or focus the edge and use the arrow keys). The browser keeps the
width; a double click on the edge gives the list its default width back. The
Player's library works the same way.

## How an event enters

| Mode | `entry_mode` | What happens |
| --- | --- | --- |
| Wait for the clip | `after_clip` | The clip on air plays to its end; the event starts right after it. Nothing is cut. |
| Interrupt and return | `interrupt` | The clip on air is cut at the exact time. |

## What happens afterwards

| Mode | `after_mode` | What happens |
| --- | --- | --- |
| Continue where it stopped | `continue` | The programme resumes at the exact point it left, so the rest of the day runs later by the event's length. |
| Back on the clock | `clock` | The programme jumps to what the playlist has at the current time; the part that the event covered is skipped. |

The delay of `continue` lasts until the end of the playlist day: the next
day's playlist starts on time.

If an RTMP or SRT live ingest is on air when an interrupting event is due, the
event waits until the ingest ends.

## Lives

A live is a folder in the storage, normally created from the web interface:
**New live** in Storage (where the folder of a live also shows its address,
a signal test and its next time in the Scheduler) or in the Scheduler. Both ask
only for the name, the signal and the usual length; the Scheduler adds the time
fields. What the guide shows (title, description, genres, rating, poster, wide
image and credits) is the live folder's sheet: open the folder in Storage and
press **Edit sheet**, the same sheet editor as for any program. **Edit signal**
changes the address and the usual length.

To schedule a live that is already saved, drag it from the Scheduler's
**Lives** tab onto the timeline, or click it there. **New live** in the
Scheduler also offers the saved lives at the top, under **Saved live**: pick
one to schedule it with its usual length, or keep **Create a new live**.

To see the signal before it airs, press ▶ on `signal.live` (or its name) in
the folder's file list. NoAr opens the input the way the air opens it and
plays a light copy (640×360, 15 frames per second, about 0.6 Mb/s) in the
browser, with the sound off until **Listen**. The air comes first:
- when the air opens a live, every signal view closes, so that a source that
  takes one reader (an encoder that accepts one caller, a capture card) is
  free for it;
- while the air holds a capture card or a UDP or RIST port this server listens
  on, a view of that kind of input is refused, since it would take the device
  or the packets from the air. Watch it in the Player instead;
- two lives can be watched at once at most.

A live has no part on air to cut and no stretches without the logo: the cut
(✂) and logo-mark (TM) buttons are not shown for `signal.live`, in Storage or
in the Player's clip editor.

```text
Lives/
  Big Match/
    signal.live   one line: the source address
    tvshow.nfo    guide data, as for any program
    poster.jpg    guide poster
    fanart.jpg    wide image
```

Supported addresses: `srt://` (caller), `rtmp://`, `rtmps://`, `http(s)://`
HLS playlists, `udp://`, `rtsp://` and `rist://`. NoAr connects to the source
itself, so no port has to be opened for it.

A live event needs an end time. When it is due, NoAr first checks that the
source answers; the programme is only cut once it does. If the signal is lost
during the live, the channel's filler (or black) airs while NoAr retries; after
the event's retry time (`retry_seconds`, two minutes by default) the programme
continues.

The output never stops for a live source. About ten seconds before a live
starts, NoAr connects to it and keeps receiving, holding only what came since
the last key frame (a second or two), so the switch is immediate. That
connection is also the signal check: the source is called once, which
matters for SRT sources that accept a single caller. If the source is not
ready by then, NoAr keeps trying while the programme or the filler is airing,
and while it connects the last picture stays on screen with silence. The
first clip of an event and the next clip of the playlist are opened the same
way, shortly before their turn, and so is the clip the programme goes back
to, ten seconds before a live or an event ends; the live's connection then
closes beside the clip on air, so leaving a live is as immediate as entering
it. Stopping or restarting the playout ends a
live on air right away; the next start puts it back on air if its time is
not over.

Avoid pointing a live at one of the channel's own [live inputs](live_ingest.md)
(the same port): NoAr would be calling itself. Send the encoder to the live
input instead, which takes over the channel on its own.

## Scheduled graphics

**Schedule graphics** selects a layered template from Composer, with a preview,
manual field values and optional records from its mapped data sources. Names and
groups are the authored library labels. L-shape is a composition with a video
window, not a separate kind of new scheduling form. The programme continues.
Start/end accept seconds; events run once, daily or on selected weekdays.
An end at/before the start ends the next day.

At the start, NoAr resolves the template ID in the event's channel and uses its
current layers. The event stores the ID, field values and record selection, not
a copy of the template. Editing a model therefore affects its next airing.
A temporary airing keeps its rendered take, with ordinary clock/data refresh;
permanent models share their channel controls. Missing/deleted models or missing
artwork/initial data fail that occurrence explicitly in the log, without stopping
the programme or recreating a deleted template. Template deletion warns about
referencing events and preserves those event records. Uploaded font bytes persist
with the database; ordinary system-font/glyph fallback remains unchanged.

Temporary events get their own take ID. End, removal, disable or an event edit
retires only that instance, leaving manual/other scheduled takes alone. An
L-shape window enters/exits with the model; a previous native L-shape remains
available underneath it. The normal follow/wait/skip rule applies to ordinary
graphics. Waiting stays owned by the occurrence: an expired/deleted event cannot
appear later when an L-shape ends.

Logo/ticker assignments and compatible **Always on air** models activate
visibility using their saved fields and source mappings; per-event field/record
overrides are rejected for them. Their startup enabled setting is not changed in
the database. Overlapping schedules share a visibility lease: the first captures
the previous requested state, the last restores it. With unchanged model configuration, a timed event restores that runtime state
even if an operator changed visibility during its interval. Saved configuration
changes are ordinary authoring operations, not a database rollback by the event.
A manual startup enable during deferred fade cleanup supersedes that cleanup. Without an
end, it stays until another command; manually hiding an indefinite permanent
composition relinquishes the lease without undoing the operator's hide.

On playout stop, owned temporary takes leave and permanent leases are restored.
A restart during an interval re-applies it when its end is still ahead. An event
without an end is caught up only within 60 seconds of its start. The worker checks
once per second; this is not a frame-accurate external automation time signal.

Scheduled graphics always select a template. Scheduled logo/L-shape changes
(scene actions) of earlier versions were removed in 3.0: they no longer run, and
saving one without a template answers 400.

Scheduled graphics have their own timeline lane and list. The selected model's
name appears in the summary; edit/remove works from that list on desktop/phone.

## Guide

Events appear in the [XMLTV guide](xmltv.md) at the time they air, and the
programme around them moves the same way the player moves it. Events with
`show_in_guide` off (the default for breaks) are added to the programme they
interrupt instead of being listed; events made only of clips from a
[commercials folder](commercials.md) are never listed and take the logo off
while they play. A live's guide entry uses its folder's `tvshow.nfo`,
poster and wide image.

## API

All routes need a login with access to the channel.

| Method | Endpoint | Purpose |
| --- | --- | --- |
| `GET` | `/api/schedule/{id}?date=YYYY-MM-DD` | Occurrences of a day with their state (`running`, `done`, `failed`) |
| `GET` | `/api/schedule/{id}/events` | All events |
| `POST` | `/api/schedule/{id}` | Add an event |
| `PUT` | `/api/schedule/{id}/{event}` | Change an event |
| `DELETE` | `/api/schedule/{id}/{event}` | Remove an event |
| `POST` | `/api/schedule/{id}/{event}/trigger` | Play an event now, cutting what is on air |
| `POST` | `/api/schedule/{id}/stop` | Stop the event on air and return to the programme |
| `POST` | `/api/schedule/{id}/extend` | Extend the live on air, this airing only: `{"minutes": 30}` from its current end, or `{"until": "13:30"}`. It goes on without a break; the programme comes back at the new end as the event says. Returns the event on air, with `ends_at` |
| `GET` | `/api/schedule/{id}/status` | Event on air, waiting events and the next 24 hours |
| `GET` | `/api/schedule/{id}/grade?date=YYYY-MM-DD` | The day's programme as the guide shows it, with programme names from the `.nfo` sheets and times moved by the scheduled events; today without `date` |
| `GET` | `/api/schedule/{id}/lives` | Lives in the storage |
| `POST` | `/api/schedule/{id}/lives` | Create or update a live: `{"name", "url", "guide": {"title", "plot", "genre", "rating"}}` |
| `PUT` | `/api/schedule/{id}/lives` | Change the address of a live, keeping its guide data: `{"path", "url"}` |
| `POST` | `/api/schedule/{id}/lives/test` | Check a source: `{"url"}` |
| `GET` | `/api/schedule/{id}/lives/preview?path=Lives/x/signal.live` | Watch a live's signal: a light MPEG-TS copy (640×360, 15 frames per second) until the viewer leaves or the air opens a live. `503` when the source does not answer, `429` when two are open already, `409` when the air holds the input (a capture card, or a UDP or RIST port) |
| `GET` | `/api/schedule/{id}/lives/ndi` | NDI sources on the network, to use as `ndi://<name>`; discovery takes about 2 s, and an empty list can also mean mDNS does not reach the server |
| `GET` | `/api/schedule/{id}/graphics` | All scheduled graphics |
| `POST` | `/api/schedule/{id}/graphics` | Add scheduled graphics |
| `PUT` | `/api/schedule/{id}/graphics/{event}` | Change scheduled graphics |
| `DELETE` | `/api/schedule/{id}/graphics/{event}` | Remove scheduled graphics |

An event:

```json
{
  "kind": "media",
  "title": "Break 13h",
  "sources": ["Breaks/block-a.mp4", "Breaks/block-b.mp4"],
  "start_date": "2026-10-14",
  "start_time": "13:00:00",
  "end_time": null,
  "repeat_days": 62,
  "entry_mode": "after_clip",
  "after_mode": "continue",
  "show_in_guide": false,
  "retry_seconds": 120,
  "enabled": true
}
```

`kind` is `media` or `live`; a live takes one `.live` file in `sources` and
needs `end_time` (an end before the start means the next day). `repeat_days`
holds weekday bits: Sunday 1, Monday 2, Tuesday 4, Wednesday 8, Thursday 16,
Friday 32, Saturday 64; `0` plays once on `start_date`, `62` is Monday to
Friday, `127` every day. Paths are relative to the channel storage.

Scheduled model event (migration `00034` and later):

```json
{
  "title": "News sponsor",
  "template": {
    "template_id": 12,
    "values": { "headline": "Live bulletin" },
    "records": { "3": 1 }
  },
  "start_date": "2026-11-08",
  "start_time": "21:00:15",
  "end_time": "21:05:00",
  "repeat_days": 0,
  "enabled": true
}
```

`template_id` must belong to this channel. `records` uses source IDs and zero-based row indexes; nonempty
manual values override mapped values, and empty values use automatic data.
`values` accepts at most 64 fields of 1000 characters; `records` at most 16 sources.
Permanent/assigned-logo/ticker selections require empty `values`/`records` and
use their saved mappings. Responses add the model's name in `template.name`.
Timing/repetition fields and the `/api/schedule/{id}/graphics` routes are
unchanged. A request without `template` is refused.

## Extending or ending a live on air

While a live is on air, the **Now** panel of the Player shows when it ends and
offers **+5**, **+15** and **+30 min**, or **Extend until** a time: a live due
to end at 13:00 can run until 13:30. The change applies to this airing only;
the saved event keeps its times. The live goes on without reconnecting (its
signal is kept connected), and the programme comes back at the new end, where
it stopped or on the clock, as the event says. **End the live and go back to
the programme** ends it at once. Encoders and automation can do the same with
`POST /api/schedule/{id}/extend` and `POST /api/schedule/{id}/stop`.

### Without logging in: the live key

Encoders, Stream Decks and scripts that cannot log in use the channel's
**live key**, created in **Settings › External control**, like the
graphics and SCTE-35 keys (old `/schedule#live-api` links open it). That page has a tutorial with
the addresses of this channel, ready to copy, and examples for curl, vMix,
Stream Deck (Companion) and the API with a login; **By API…** in the Player's
live controls opens it. Without a key these routes answer `403`; renewing
it invalidates the previous one. Send it as `?key=` or in the `X-Live-Key`
header; `GET` works too, for devices that only open URLs.

```sh
curl -X POST 'http://SERVER:8787/live/1/extend?key=KEY&minutes=30'
curl -X POST 'http://SERVER:8787/live/1/extend?key=KEY&until=13:30'
curl -X POST 'http://SERVER:8787/live/1/end?key=KEY'
curl -X POST -H 'X-Live-Key: KEY' 'http://SERVER:8787/live/1/end'
```

`extend` answers the live on air with its new `ends_at`; `end` answers
`null`. Both answer `409` when no live is on air.
