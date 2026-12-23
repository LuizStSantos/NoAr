# External live sources

NoAr uses GStreamer as its playback engine. It reads live sources from external
servers such as MediaMTX; it does not accept encoder publications or start RTMP
or SRT input listeners. There is no Live ingest settings page.

Publish the encoder to MediaMTX first, then create a `.live` source in NoAr
containing the URL that reads that publication. Use that source in a live event
on the Schedule page. The existing event settings control its start, duration,
source checks, retries and return to the programme in Clock or Continue mode.

For example, with a MediaMTX path named `studio`:

```text
srt://mediamtx:8890?streamid=read:studio
```

The hostname must resolve from the NoAr container. `localhost` inside that
container refers to NoAr itself. When MediaMTX is on another machine, use its
reachable hostname or IP address. SRT requires UDP connectivity to MediaMTX.
RTMP and RTSP client URLs are also supported when their native plugins exist.
The Scheduler also accepts HLS HTTP(S) and UDP MPEG-TS URLs. Playback uses
GStreamer's `uridecodebin3` and adaptive `hlsdemux2`; `audiorate` normalizes
incoming audio timestamps before the common playout timeline. It preserves
continuous samples through small FLV/PCR timestamp differences while normal
source-loss and output continuity handling remain active.

Prefer SRT or RTSP to HLS for a live. GStreamer 1.26's `hlsdemux2` can abort
the whole NoAr process when a server answers two playlist requests about
1 ms apart ([GStreamer issue 5551](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/issues/5551)).
The channel then goes off air until Docker restarts the container. This
happened in testing with MediaMTX's HLS, which also offers every path over
SRT and RTSP. The older `hlsdemux` is no way out: it does not read MediaMTX's
fMP4 HLS. [Issue 68](https://github.com/LuizStSantos/NoAr/issues/68) follows
the fix.
The Scheduler explicitly marks live events during preloading, including HTTP
URLs. This keeps HLS at the live edge without treating ordinary HTTP video
files as live or losing the event's live context when an input is reopened.

NoAr's SRT client defaults to caller mode. Do not put `mode=listener`, `listen=1`
or RTMP listener options in a live source. For saved SRT URL options, legacy
latency values remain in microseconds and are converted to GStreamer's units.

An SRT live whose address sets no `latency` is read with 1 s of latency, so
packets lost on the way can be sent again in time. GStreamer's own default,
125 ms, is too short for most internet links: there the live's picture breaks
up and stutters. Set `latency` (in microseconds) in the address to choose
another value, for example `srt://media.example.com:8890?streamid=read:live&latency=2000000`
for 2 s on a poor link, or a lower one on a local network. The encoder's link
to the ingest server has its own latency, set on the encoder.
Stream IDs and passphrases are URL-encoded when passed to the native plugin.

The output encoder, muxer and transport stay open while input pipelines change.
If a live source fails, the scheduler regains control to run its waiting and
retry policy. An unavailable output reconnects independently of source changes.

A live that keeps sending one track but stops sending the other for 6 s counts
as lost and is opened again: sound alone does not keep a live with a picture
on air, nor a picture alone a live with sound. When an MPEG-TS encoder adds its
picture back to its sound, GStreamer 1.26 delivers the new picture but no
longer the sound; opening the source again brings both back. A live ends at
its end time even when one of its tracks has stopped: the other track gets
0.25 s to reach the end, and the rest is filled with the last picture or with
silence.

Existing databases retain historical input settings and aired-report rows.
Those settings are not returned by the configuration API, changed by ordinary
settings saves, or activated at startup. Reports can still show historical
entries identified as ingest. No destructive database migration is required.
