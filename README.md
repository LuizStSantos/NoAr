<p align="center">
  <img src="site/favicon.svg" width="72" height="72" alt="NoAr logo" />
</p>

<h1 align="center">NoAr</h1>

<p align="center">
  <strong>Your TV channel on air 24/7, run from the browser.</strong>
</p>

<p align="center">
  <a href="https://github.com/LuizStSantos/NoAr/releases/latest"><img src="https://img.shields.io/github/v/release/LuizStSantos/NoAr" alt="Latest release" /></a>
  <a href="https://www.gnu.org/licenses/gpl-3.0"><img src="https://img.shields.io/badge/License-GPLv3-blue.svg" alt="License: GPL v3" /></a>
  <a href="https://luizstsantos.github.io/NoAr/"><img src="https://img.shields.io/badge/website-NoAr-orange" alt="Website" /></a>
</p>

NoAr is free, self-hosted **playout** software: it turns your videos and a
daily schedule into a TV channel that never stops.

You put the videos in, plan the day, and NoAr does the rest:

- it plays the playlist without gaps, and fills any hole with filler clips;
- it goes to breaks and live shows on time;
- it keeps the logo and graphics on screen;
- it sends the channel to the web, to streaming platforms and to broadcast
  equipment, to several of them at once;
- it publishes the programme guide for IPTV apps and reports what aired.

Everything is done from a web page, by one person or a whole team.

![The Player: the channel on air, what comes next and the controls, with the day's playlist under them](docs/images/player.png)

## Who it is for

Web TV and IPTV channels, **FAST** channels (with SCTE-35 ad breaks for ad
replacement), community, university and church channels, and corporate or
in-house TV: anyone who needs a channel that runs around the clock without
someone pressing play.

## How it works

```mermaid
flowchart LR
    media["Videos<br/>(server disk, synced with S3)"] --> plan
    live["Live shows<br/>SRT · RTMP · HLS · UDP · NDI · SDI"] --> plan
    plan["Playlists<br/>and Scheduler"] --> noar
    noar["NoAr<br/>graphics · ad breaks · loudness"] --> web["HLS for the web"]
    noar --> stream["SRT · RTMP · UDP<br/>to platforms"]
    noar --> broadcast["NDI · SDI / HDMI<br/>to broadcast gear"]
    noar --> guide["XMLTV guide<br/>and as-run report"]
```

1. **Bring the media.** Upload videos in **Storage**, or keep the library in
   an S3 bucket that NoAr syncs both ways. Program folders carry their guide
   sheet and artwork.
2. **Plan the day.** Build the day's playlist in the **Player**, under what
   is on air, by dragging programmes, or generate it from folders; or let NoAr play a folder on its own. Put breaks,
   clips, lives and graphics at set times in the **Scheduler**.
3. **Go on air.** NoAr plays the day, switches to lives and back, inserts
   logos, lower thirds and tickers, and marks the ad breaks for ad
   replacement.
4. **Reach the audience.** One main output and up to eight extra outputs at
   the same time: HLS, SRT, RTMP, UDP, NDI or an SDI/HDMI card. A destination
   that fails never stops the channel.
5. **Follow it.** Watch the output in the **Player**, get alerts by e-mail or
   push, and see in the **Report** what actually aired and when.

## Quick start

You need a Linux server with Docker and the Compose plugin.

```sh
git clone https://github.com/LuizStSantos/NoAr.git
cd NoAr
docker compose pull
docker compose up -d --no-build
```

Open `http://<server>:8787`, create the admin user on the setup page and keep
the suggested folders. Upload a few videos in **Storage**, add them to today's
playlist in the **Player** and start the channel there. The HLS output plays at
the address shown in **Settings › Output**.

[Install and configuration details](#install-with-docker) are further down.

## A tour

The screens below are real captures of a demo channel, **Example TV**, made
of synthetic videos and graphics. They show the interface in English and in
dark mode; it also speaks Brazilian Portuguese and has a light mode.

| | |
|---|---|
| **Playlist**, in the Player under the air: the library on the left, the day on the right. Drag programmes in, select, move, mark breaks; it shows how much of the day is left to fill. Drag the library's edge to widen it for long file names.<br/><a href="docs/images/builder.png"><img src="docs/images/builder.png" alt="Building a playlist" /></a> | **Scheduler**: breaks, lives and graphics at set times over whatever is on air, on one timeline with the day's programme.<br/><a href="docs/images/scheduler.png"><img src="docs/images/scheduler.png" alt="Scheduler" /></a> |
| **Graphics on air**: fill a template's fields, compare the preview with the real program and put it on air.<br/><a href="docs/images/onair.png"><img src="docs/images/onair.png" alt="Graphics on air" /></a> | **Composer**: design logos, lower thirds, clocks and tickers as layers, with animations and fields to fill.<br/><a href="docs/images/composer.png"><img src="docs/images/composer.png" alt="Composer" /></a> |
| **Storage**: program folders with their guide sheet, poster and episodes, ready for the guide.<br/><a href="docs/images/storage.png"><img src="docs/images/storage.png" alt="Storage" /></a> | **Marks in a video**: trim it once, and mark its ad breaks and graphics cues on one timeline.<br/><a href="docs/images/marks.png"><img src="docs/images/marks.png" alt="Marks in a video" /></a> |
| **Extra outputs**: send the program to more places at once, each on the main encoding or its own.<br/><a href="docs/images/extra-outputs.png"><img src="docs/images/extra-outputs.png" alt="Extra outputs" /></a> | **S3 storage**: keep the library in an S3 bucket (AWS, MinIO, R2...), synced both ways.<br/><a href="docs/images/s3.png"><img src="docs/images/s3.png" alt="S3 storage" /></a> |
| **Report**: what aired with its actual times and how each item ended, as PDF or spreadsheet.<br/><a href="docs/images/report.png"><img src="docs/images/report.png" alt="Report" /></a> | **External control**: keys and ready-to-copy commands for lives, graphics and ad breaks from encoders, vMix, OBS or a Stream Deck.<br/><a href="docs/images/remote.png"><img src="docs/images/remote.png" alt="External control" /></a> |

<details>
<summary><strong>More screens</strong></summary>

**Adding a programme to the playlist**: its next episode, the whole folder or
the videos you pick, at the end, after the selection or at a time.

![Adding a program folder](docs/images/program-folder.png)

**Assembled program**: a programme delivered in blocks becomes one item with
its commercial breaks.

![Editing an assembled program](docs/images/program-editor.png)

**Graphics templates**: your templates in your own groups, with the logo,
ticker and L-shape assignments.

![Graphics templates](docs/images/graphics.png)

**Data sources**: CSV, RSS/Atom or JSON feeding template fields such as prices,
scores and headlines.

![Graphics data sources](docs/images/data-sources.png)

**Settings › Output**: HLS, a stream, NDI or an SDI/HDMI card, with the video
and audio encoding.

![Output settings](docs/images/settings.png)

**Sign in**

![Sign in](docs/images/login.png)

</details>

## Features

**Playing out**
- Daily playlists with their own day start, built in the **Player** under
  what is on air and editable while it airs, or
  **folder mode**, which plays a folder without a playlist
  ([docs](docs/folder_mode.md)). Filler clips cover anything missing.
- **Playlist generator** from folders or by time blocks, reviewed before
  saving ([docs](docs/playlist_gen.md)); import from text or m3u.
- **Assembled programs**: blocks and breaks played as one programme
  ([docs](docs/programs.md)).
- **Scheduler**: breaks, clips and lives at a time, once or on chosen days,
  waiting for the clip to end or cutting in, then resuming the programme or
  following the clock ([docs](docs/scheduler.md)).
- **Live shows** pulled from an ingest server such as MediaMTX over SRT,
  RTMP, RTSP, HLS or UDP, from NDI or a capture card
  ([docs](docs/live_ingest.md)); videos from a URL
  ([docs](docs/remote_source.md)).

**Outputs**
- **HLS** with adaptive versions, **SRT**, **RTMP** and **UDP** streams,
  **NDI** ([docs](docs/ndi.md)) and **Blackmagic DeckLink** SDI/HDMI cards
  ([docs](docs/video-cards.md)).
- **Extra outputs**: up to eight more destinations at the same time, on the
  main encoding at no extra CPU or with their own size and codecs. One that
  fails stops alone and tries again ([docs](docs/output.md#extra-outputs)).
- A destination that is down never stops the channel: NoAr reconnects and
  the Player says why ([docs](docs/output.md#when-the-destination-is-down)).
- Loudness normalization, an audio meter, recording of the output and WebVTT
  subtitles in HLS ([docs](docs/closed_captions.md)).

**Graphics**
- **Composer**: text, images, animated GIF/WebP, shapes, clocks and a video
  window as layers, with animations, uploaded fonts and fields to fill.
- **Logo, ticker and L-shape**, always on air or assigned per channel
  ([docs](docs/logo.md)).
- **Data sources**: CSV, Google Sheets, RSS/Atom and JSON feeding fields, with
  the last good values kept when a source fails
  ([docs](docs/graphics-data-sources.md)).
- Graphics put on air by hand, at a time in the Scheduler, by cues inside a
  video, or by API from encoders and control panels.

**Ads and the guide**
- **SCTE-35** ad breaks in SRT/UDP (and, experimentally, HLS) for FAST
  platforms and ad servers: commercial runs, breaks marked in a video, by
  hand or by API ([docs](docs/ad_breaks.md), [study](docs/scte35.md)).
- **Commercials folders** play out of the guide and without the logo
  ([docs](docs/commercials.md)).
- **XMLTV guide** built from the playlists and each programme's `.nfo` sheet,
  with posters, episode images and credits ([docs](docs/xmltv.md)).
- **Report** of what aired and what is coming, as PDF or spreadsheet
  ([docs](docs/report.md)).

**Media**
- Uploads that resume and keep going in the background; conversion to the
  output format once ([docs](docs/uploads.md)); trimming once, in the browser
  ([docs](docs/trim.md)); downloads ([docs](docs/storage.md)).
- **S3 storage**: the library kept the same as an S3 bucket, both ways; the
  playout still plays the local copy ([docs](docs/s3_storage.md)).

**Operation**
- Several channels on one server, users with roles and per-page access, and
  an **activity log** of who did what ([docs](docs/api.md#activity)).
- **Alerts** by e-mail and push (ntfy) ([docs](docs/notifications.md)), a
  live log, a `/health` check, and scripts run when a clip starts
  ([docs](docs/external_tasks.md)).
- A **REST API** for everything ([docs](docs/api.md)), and updates installed
  from the browser.

## Install with Docker

Docker is the only supported install. The commands in
[Quick start](#quick-start) download the published image
(`ghcr.io/luizstsantos/noar:latest`, the newest release) instead of compiling
NoAr on the server. Without `--no-build`, Compose builds the image from the
source when it cannot download it, which takes a long time.

Everything NoAr stores lives in `./data` next to `docker-compose.yml`:

| Folder           | Content                                                        |
| ---------------- | -------------------------------------------------------------- |
| `data/media`     | Media storage: videos, program folders with `.nfo` and artwork |
| `data/playlists` | Daily playlists                                                |
| `data/public`    | HLS output                                                     |
| `data/db`        | Database                                                       |
| `data/logs`      | Channel logs                                                   |

Set your time zone in `docker-compose.yml` (`TZ`, default
`America/Sao_Paulo`). Live sources connect to an external server, so NoAr
publishes no input ports. More in [docs/docker.md](docs/docker.md).

Update from **Settings › Updates** (with the `noar-updater` service on, see
[docs/docker.md](docs/docker.md#updates)), or on the server:

```sh
docker compose pull && docker compose up -d --no-build
```

Forgot the admin password? Set a new one from the server with
`docker exec -it noar noar --user-set`; see
[docs/docker.md](docs/docker.md#forgotten-admin-password).

## Versions

NoAr follows [Semantic Versioning](https://semver.org); every release is
listed in [CHANGELOG.md](CHANGELOG.md). The images on
`ghcr.io/luizstsantos/noar` are tagged:

| Tag            | What it is                                           |
| -------------- | ---------------------------------------------------- |
| `latest`       | The newest stable release                            |
| `3.7`, `3.7.0` | A release line (gets its fixes) or one exact release |
| `main`         | The development build, not for air                   |
| `sha-…`        | One commit, for tests                                |

To stay on a release line, pin it in `docker-compose.yml`, for example
`ghcr.io/luizstsantos/noar:3.7`. See [docs/releasing.md](docs/releasing.md).

## Documentation

Each feature has a page in [docs](docs/README.md). For the install, this
README and [docs/docker.md](docs/docker.md) are all you need.

## Development

See [docs/developer.md](docs/developer.md) for builds and
[Architecture and maintenance](docs/maintenance.md) for module ownership and
regression checks. The workspace has two crates: `noar`, the server and web
interface (the binary is `noar`), and `noar-engine`, which decodes, composites
and encodes with GStreamer. The README screenshots are rebuilt with the
[screenshot guide](qa/screenshots/README.md).

## License and credits

NoAr is free software under the [GNU GPL v3](LICENSE). It is derived from
ffplayout, by Jonathan Baecker and its contributors, also under the GPL v3;
the original copyright and history are kept in this repository. If you
distribute NoAr, or a modified version, you must make its source code
available under the same license.
