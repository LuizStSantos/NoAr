**Commercials and idents folders**
================

Mark a folder as a commercials folder and everything in it, subfolders
included, plays as a commercial wherever it is used: in the daily playlists, in
folder mode, in scheduled events and in days made with Generate. Nothing has to
be marked clip by clip, and what was scheduled before the folder was marked
follows the rule too.

A commercial:

- is not listed in the [XMLTV guide](xmltv.md): its time is added to the
  programme around it, like any ad;
- takes the logo off while it plays. The logo comes back, with its fade, on the
  next clip that is not a commercial, also after a scheduled break that
  interrupted a programme.

With [SCTE-35](ad_breaks.md) on, each run of commercials is also marked as
an ad break in the SRT or UDP output, for a FAST platform or an ad server to
replace.

Scheduled events made only of commercials never show in the guide; their
"show in the guide" switch is off and locked in the Scheduler.

## A break inside a video

When a programme file has a commercial break edited into it, take the logo
off for that stretch with two graphics cues: in **Storage**, open the video's
**Trim, graphics and breaks in this video** (or the same button in the playlist's
clip editor), choose the **Graphics** tab, and add **Template off** with the
logo template where the break starts and **Template on** where it ends. The
times are seconds of the video itself, so they hold whatever part of the video
a playlist plays ([docs](logo.md#graphics-inside-a-video)).

The cues are kept next to the video in `<name>.marks.json`, like its `.nfo`
sheet, and follow it when it is renamed, moved or deleted in Storage:

```json
{ "graphics": [{ "at": 750.0, "action": "out", "template_id": 1 },
               { "at": 990.5, "action": "take", "template_id": 1 }] }
```

Videos with marks show a "marks" tag in Storage. A live with a
break of its own takes the logo off with the [graphics commands](api.md#graphics-commands) instead.

The same panel marks the break itself for SCTE-35, so FAST platforms and ad
servers can replace it: see
[breaks marked inside a video](ad_breaks.md#breaks-marked-inside-a-video).

## Marking a folder

In **Storage**, open the folder and choose **Mark as a commercials
folder** (offered on folders without a program sheet). The folder gets a
"commercial" tag in the folder tree and in the Player's library, and the switch on
its card removes the mark.

The mark is the hidden file `.comercial` inside the folder, so it stays when the
folder is renamed or moved. The storage root itself cannot be marked.

## Idents folders

An idents folder keeps its clips out of the guide and takes the logo off like
a commercials folder, but opens no break. Every video in it and its subfolders
is an ident or promo, as if its marks had **Ident or promo** ticked:

- it is not listed in the [XMLTV guide](xmltv.md): its time goes to the
  programme before it, or to the one after it when it opens the day;
- the logo goes off while it plays and fades back in on the next clip that is
  neither an ident nor a commercial; an always-on template goes off with it
  when it has **Leaves with the logo in idents and commercials** ticked
  ([logo](logo.md#where-the-logo-goes-off-by-itself));
- it never sends an SCTE-35 break, and it is not an ad in the playlist.

In **Storage**, open the folder and choose **Mark as an idents folder**. The
folder gets an "idents" tag in the folder tree and in the Player's library,
and the switch on its card removes the mark. The mark is the hidden file
`.vinheta` inside the folder. The storage root itself cannot be marked.

To leave one video out of the guide without moving it, tick **Ident or
promo** in its marks instead.

## API

| Method | Endpoint | Purpose |
| --- | --- | --- |
| `PUT` | `/api/file/{id}/commercial` | Mark or unmark a folder: `{"path": "Breaks", "commercial": true}` |
| `PUT` | `/api/file/{id}/ident` | Mark or unmark an idents folder: `{"path": "Vinhetas", "ident": true}` |
| `POST` | `/api/file/{id}/browse` | Lists `commercial_folders` and `ident_folders` among the subfolders, and `commercial` and `ident`, the marked folders the browsed folder lies in |
| `POST` | `/api/playlist/{id}/programs` | Tells, per clip, whether it is a `commercial` or an `insert` (ident or promo) |
