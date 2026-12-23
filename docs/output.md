**Output modes**
================

NoAr sends the channel out in one of these modes, set in **Settings › Output**:
HLS, a stream (RTMP, SRT or UDP), [NDI](ndi.md) or a
[DeckLink card](video-cards.md) (SDI/HDMI). Next to it, up to eight
[extra outputs](#extra-outputs) send the program to more places at once.

## Stream

The streaming output sends the channel to a streaming server over **RTMP(S)**
(in FLV), **SRT** or **UDP** (in MPEG-TS). Encoding, muxing and the transport
all go through GStreamer.

**Remember that you need a streaming server as a destination if you want to use this mode.**

The **custom** stream type writes one of the container formats NoAr knows
(`mpegts`, `flv`, `matroska`, `webm`, `mp4` or `mov`) to an RTMP(S), SRT, UDP
or TCP address. Not every format, codec and transport combination is tested;
check yours on a test server before using it on air. DeckLink cards and NDI
have output modes of their own ([video cards](video-cards.md), [NDI](ndi.md)).

For example, you can use:

- [SRS](https://github.com/ossrs/srs)
- [OvenMediaEngine](https://www.ovenmediaengine.com/ome)
- [Nginx-RTMP](https://www.digitalocean.com/community/tutorials/how-to-set-up-a-video-streaming-server-using-nginx-rtmp-on-ubuntu-20-04)
- [Ant-Media-Server](https://github.com/ant-media/Ant-Media-Server)

Of course, you can also use media platforms that support streaming input.

### Container metadata

The advanced output settings accept global container metadata as key/value
pairs. For example, `title` and `copyright` can identify a recording or stream.
For MPEG-TS, set `service_name` and `service_provider` to advertise the DVB
service description. These tags are separate from muxer and protocol options.
An empty map leaves the muxer's defaults. Which other tags survive depends on
the selected muxer; HLS playlist tags are not generated automatically from
container metadata.

### Protocol options

Advanced stream settings include a protocol-option map. These values are
applied when NoAr opens the network transport (SRT options go into the
`srt://` address GStreamer's SRT sink reads; UDP and TCP options become
properties of the GStreamer sink) and are separate from muxer options such as
MPEG-TS or FLV settings. Common examples are an SRT latency of
`2000000` microseconds and a UDP packet size of `1316` bytes.

Supported transports are RTMP/RTMPS, SRT, UDP and TCP. NoAr knows each
transport's options and their usual aliases (for SRT, `latency`,
`passphrase`, `pbkeylen`, `streamid`, `pkt_size` and others), and rejects names
it does not know.

Custom TLS URLs do not currently support the additional protocol-options field;
existing URLs without these options remain usable.

Unknown options, values outside their supported ranges, protocol mismatches,
and timeout options NoAr manages itself are rejected before the output is
restarted. Protocol options cannot be used for HLS or local-file
outputs. SRT passphrases and other values are stored and returned unchanged by
the authenticated configuration API; protect access to NoAr and its
database accordingly.

Option types, numeric ranges, and symbolic values are validated when the
settings are saved, without connecting to the destination. NoAr also
protects the output lifecycle: listener mode is not allowed in protocol options,
timeouts remain managed, and SRT connection and close waits are limited to ten
seconds. Constraints only the transport can judge (such as passphrase
requirements) are checked when the transport opens,
not when saving. Unused user options also cause an error on open.
Do not add whitespace to option names. String values,
including leading or trailing spaces in passphrases, are preserved.

For SRT, UDP, and TCP, conflicting values in the URL query and protocol options
are rejected, including supported option aliases. Configure each setting in
only one place, or use identical values in both. HTTP(S) and RTMP(S) queries
remain application parameters and are not compared with protocol options.
Existing URLs without additional protocol options remain unchanged.

## HLS

In this mode, NoAr writes an HLS playlist and media segments into the configured public directory. HLS is commonly used for browser playback and works well with web servers or CDNs.

HLS output is currently the default, mostly because it works out of the box and
doesn't need a streaming target. By default, it writes playlists and segments
to `live/` below the configured channel public directory. The built-in preview
URL is `/public/{channel-id}/live/{playlist}`; for example,
`/public/1/live/master.m3u8`.

The base stream is configured directly in the output settings. Additional HLS variants can be configured as adaptive renditions; they extend the base stream instead of replacing it. A master playlist is generated only when WebVTT subtitles are enabled or when additional variants are configured.

**It is recommended to serve the HLS stream with nginx or another web server,
and not with NoAr itself, which serves it for previewing.**

## Extra outputs

Next to its main output, a channel can send the program to up to eight more
places at the same time, in **Settings › Output › Extra outputs**: another
HLS output (with its own adaptive versions), an SRT, RTMP, UDP or custom
stream, an NDI source or a DeckLink card. For example, HLS for the web, SRT
with ad breaks to a FAST platform and RTMP to YouTube, or SDI to master
control and SRT as a backup.

- **Encoding.** An HLS or stream output sends what the main output encodes,
  at no cost: the same picture, codecs and bit rates. With **Its own**
  encoding it encodes the program again, at its own size, codecs and bit
  rates, which takes the CPU of one more encode. The page says how many times
  the channel encodes the program. NDI and DeckLink take the program
  uncompressed and cost no encode; a DeckLink card converts it to its mode,
  whose frame rate must be the channel's. An output on the main encoding
  must be able to carry the main output's codecs: RTMP needs H.264 and AAC,
  for example.
- **Failures.** An extra output never stops the channel. When one fails (its
  HLS folder cannot be written, a card is missing, its encoder stops), it
  alone stops, the Player says why, and it opens again after 5 s, then up to
  every minute. An output on the main encoding starts again at a key frame,
  asked for at once. Network streams reconnect by themselves, as the main one
  does ([When the destination is down](#when-the-destination-is-down)).
- **Ad breaks.** An SRT, UDP, custom MPEG-TS or HLS output can mark the breaks
  with SCTE-35, also when the main output cannot carry them (RTMP, NDI, SDI):
  see [Ad breaks](ad_breaks.md).
- **HLS.** An extra HLS output writes to its own folder below the channel's
  public folder, served at `/public/{channel-id}/{folder}/{playlist}.m3u8`
  (`master.m3u8` with more than one version). The folder `live` belongs to the
  main output. WebVTT subtitles go to every HLS output when they are on. HLS
  outputs on the main encoding cut their segments at its key frames: one
  every two seconds, or every second when a segment length is odd.

Two outputs cannot use the same HLS folder, NDI name or DeckLink card. The
desktop window has no extra outputs. Saving a change to them restarts the
playout, as for the main output.

Under the preview, the Player lists each extra output and how it reaches its
destination, and [`/health`](api.md#health-check) lists their states; a
stopped extra output does not make the channel unhealthy.

## Player preview

Whatever the output mode (HLS, RTMP, SRT, UDP), the Player shows NoAr's own
copy of the encoded output: the first rendition is also sent, as MPEG-TS, to
a local UDP port, and the browser receives it from
[`/api/preview/{id}`](api.md#live-preview) about a second behind the air.
Nothing is encoded twice. Browsers without live Media Source playback (older
iPhones) fall back to the HLS output, when the channel has one.

The preview does not depend on the destination being reachable: see
[When the destination is down](#when-the-destination-is-down). When the
browser cannot play the preview, the Player shows the reason instead of a
black picture.

With a playlist, the picture carries no labels: under the mouse, the quality
switch and full screen (also a double click on the picture) show at its top,
and the preview's own volume at its bottom. That volume is only for the
browser listening; the channel's volume is in **Settings › Audio**. The audio
meter sits at the picture's bottom right.

### Light and High quality

The Player opens the preview in **Light** quality: 640×360, 15 frames per
second, about 0.6 Mb/s with the sound, so it plays on a slow connection
(a phone, a VPN, the studio Wi-Fi). **High** sends the output itself, with its
picture and bit rate. The switch is on the preview (with a playlist, under
the mouse), and the browser remembers the choice.

Light is encoded by NoAr from the preview copy, only while someone watches it
in Light, and stops a moment after the last viewer leaves. It takes some CPU
on the server (a 360p H.264 encode); it never touches what goes on air. The
API address is `/api/preview/{id}?quality=light`.

## When the destination is down

For SRT, RTMP and UDP outputs, the connection to the destination runs on its
own: the playout, the Player preview, the recording and the record of what
aired keep going whatever happens to it. Under the preview, the Player says
how the output reaches its destination:

| Line under the preview | Meaning |
| --- | --- |
| *Output: sending to …* | Connected and sending. |
| *Output: connecting to …* | Calling the destination (SRT caller, RTMP). |
| *Output: waiting for a receiver on …* | An SRT output in **listener** mode (`?mode=listener`) waiting for a receiver to call. |
| *Output: no connection to … (error)* | The last attempt failed or the connection dropped; NoAr tries again after 1 s, then up to every 10 s. |

When the destination comes back (the RTMP server restarts, the receiver
connects), it gets the stream from the next key frame; an RTMP server gets
the stream header and codec settings again first. Addresses in that line and
in the log leave out passwords, query strings and the RTMP stream key.

Data that cannot go out is dropped rather than held, so a slow link never
slows the playout: past about 8 MB waiting (some 10 s of a typical channel)
the destination skips ahead to the next key frame.

Before NoAr 1.2, a destination that refused the connection stopped the
channel, which restarted every few seconds with a black preview, and an SRT
listener held the whole output until a receiver connected.

This covers every network output written as MPEG-TS or FLV, whatever the
protocol. An output with another muxer (for example RTSP) still opens
directly, and a failure there restarts the playout as before.

The outside preview address in Settings › General is optional. Set it only to
check the output another way, such as the public HLS of a CDN; the Player then
shows a *Direct / Address* switch.
