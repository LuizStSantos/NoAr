**NoAr documentation**
================

The [README](../README.md) and [Docker](docker.md) are all the install needs.
The pages below describe each part of NoAr. The interface is in Brazilian
Portuguese and English; menus are named here in English.

## Install and run

- **[Docker](docker.md)**: install, data folders, ports, updates and a
  forgotten admin password. Docker is the only supported install.
- **[Versions and releases](releasing.md)**: what a version number means and
  which image tag to pin.
- **[Settings](settings.md)**: what each page of Settings holds and who sees
  it.

## Programming

- **[Scheduler](scheduler.md)**: breaks, clips, lives and graphics at a set
  time over the running programme.
- **[Playlist generation](playlist_gen.md)**: fill days from folders or a
  template.
- **[Folder mode](folder_mode.md)**: play the videos of a folder instead of
  daily playlists.
- **[Assembled programs](programs.md)**: a program delivered in blocks
  assembled once, with commercial breaks between the blocks, then dragged into
  playlists or scheduled as one item.
- **[Commercials and idents folders](commercials.md)**: clips that play as
  commercials everywhere, out of the guide and without the logo; idents and
  promos kept out of the guide; and breaks inside a video.
- **[Videos from a URL](remote_source.md)**: playlist entries that point to a
  remote file or stream.

## Media

- **[Storage and downloads](storage.md)**: upload media, artwork and subtitle
  sidecars, and download files stored on the server.
- **[Trimming videos](trim.md)**: cut the slate, bars or black off a video
  once in Storage, and it comes in trimmed in every playlist, the Scheduler,
  folder mode and the playlist generator.
- **[Converting uploaded videos](uploads.md)**: videos converted to the
  output format when they are uploaded, so the playout does less on air.
- **[S3 storage](s3_storage.md)**: keep a channel's storage the same as a
  folder of an S3 bucket (AWS S3, MinIO, R2...), both ways.

## Output

- **[Output modes](output.md)**: HLS and RTMP, SRT or UDP streams, extra
  outputs to several places at once, the Player preview, and why a
  destination that is down never stops the channel.
- **[NDI](ndi.md)**: the program as an NDI source on the local network, and
  NDI sources as lives.
- **[Video cards](video-cards.md)**: the program on a Blackmagic DeckLink
  card (SDI/HDMI), and capture cards as lives.
- **[Ad breaks (SCTE-35)](ad_breaks.md)**: breaks marked in the SRT or UDP
  output for FAST platforms and ad servers, including breaks marked inside a
  video, and how to check them.
- **[Closed captions](closed_captions.md)**: WebVTT files as HLS subtitles.

## Graphics

- **[Logo and graphics](logo.md)**: templates made in the Composer (logo,
  ticker, L-shape, lower thirds), putting them on and off air by hand, at a
  time, from cues in a video or by API, and the logo in the guide.
- **[Graphics data sources](graphics-data-sources.md)**: CSV, spreadsheets,
  RSS/Atom and JSON feeding the fields of templates.

## Lives

- **[External live sources](live_ingest.md)**: lives read from an ingest
  server such as MediaMTX, over SRT, RTMP, RTSP, HLS or UDP.
- **[Live sources on an unstable network](ingest_error.md)**: what happens
  when a live signal drops, how to make it sturdier and how to test it.

## Guide and report

- **[XMLTV guide](xmltv.md)**: the programme guide built from the playlists
  and the `.nfo` sheets, with artwork.
- **[Report](report.md)**: what actually aired and what is still to come.

## Integration

- **[API](api.md)**: everything the web interface does, for scripts and
  other systems.
- **[HTTP push notifications](notifications.md)**: log alerts to ntfy and
  similar services.
- **[External tasks](external_tasks.md)**: run a script when a clip starts.

## Development

- **[Development](developer.md)**: build and run NoAr from source.
- **[Architecture and maintenance](maintenance.md)**: source ownership, state
  boundaries, extension recipes and regression checks across the project.
- **[Graphics architecture and maintenance](graphics-maintenance.md)**: the
  sources, state and checks of the Graphics domain.
- **[SCTE-35 study](scte35.md)**: what SCTE-35 is, the signal NoAr settled
  on, what Pluto TV and Samsung TV Plus ask, and the plan for MediaMTX.
