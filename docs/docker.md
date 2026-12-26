**Docker**
================

NoAr ships as a single container. `docker-compose.yml` in the repository root
has everything a normal installation needs.

## First start

```sh
docker compose pull
docker compose up -d --no-build
docker compose logs -f
```

`pull` downloads the published image (`latest`, the newest release; see
[Image tags](releasing.md#image-tags)), so nothing is compiled on the server.
The service also has a `build` section: without `--no-build`, Compose builds
the image from the source when it cannot download it (for example a private
package without `docker login ghcr.io`), which takes a long time. To build
from the source on purpose: `docker compose build && docker compose up -d`.

Open `http://<server>:8787`. The setup page asks for the admin user and shows
the data paths, already pointing at the `/data` volume:

| Setting | Path in the container |
| --- | --- |
| Logging | `/data/logs` |
| Playlists | `/data/playlists` |
| Public (HLS) | `/data/public` |
| Storage | `/data/media` |

Keep them unless you mount other volumes. With *shared storage* enabled, each
channel gets its own subfolder (`/data/media/1`, `/data/media/2`, ...).

## SRT continuity

The image includes GnuTLS SRT 1.5.5 with corrected session lifecycle so
closing a scheduled live input does not destroy the channel's existing SRT
output connection.
The loader selects `/usr/local/lib/libsrt-gnutls.so.1.5`; the distribution
package version can still report 1.5.4. Build provenance is recorded in
`/usr/local/share/noar/srt-build.txt`. Native GStreamer SRT plugins use this
library. The image includes GStreamer 1.26, codec/container plugins and TLS
support. Its GStreamer core, gst-plugins-base and gst-libav are 1.26.11, built
from the release sources over Debian's 1.26.2 (`docker/gstreamer/build.sh`):
in 1.26.2, `decodebin3` aborted the whole process when a live MPEG-TS source
changed its streams, such as an encoder dropping its video or adding it back
to its sound, and `avdec_h264`
aborted it on video whose width is not a multiple of 16 (854×480, for
example). The good, bad and ugly plugin sets stay Debian's packages. Build provenance is recorded in
`/usr/local/share/noar/gstreamer-build.txt`. NoAr itself does not link the FFmpeg libraries; they are present
only through `gstreamer1.0-libav`, GStreamer's plugin for the codecs it does
not have natively (MPEG-2, ProRes and others).

Before deploying a candidate image, test repeated playlist/live/playlist
transitions with synthetic sources and disposable MediaMTX and VLC instances.
Confirm that the publisher and reader connections remain active and frames
continue arriving. A successful library test is not a complete playout test.
Keep the previous image digest available for rollback; do not update an
on-air container's libraries in place.

## Data

The container keeps everything under `/data`, mounted from `./data`. Back up
that folder to back up NoAr. To use media that already lives elsewhere on the
server, mount it inside the storage, for example:

```yaml
    volumes:
      - ./data:/data
      - /srv/videos:/data/media/1/videos:ro
```

## User

NoAr does not run as root in the container. It runs as the user `noar`,
`1000:1000` unless `NOAR_UID` and `NOAR_GID` give another user and group:

```yaml
    environment:
      NOAR_UID: 1001
      NOAR_GID: 1001
```

The container starts as root only to get ready, then starts NoAr as that
user:

- **Its files.** Everything under `/data` that is not the user's yet
  becomes theirs: on the first start after an update from an image that ran
  NoAr as root, and for any file added as root since. On the server, the
  files of `./data` then belong to `1000:1000`, so set `NOAR_UID` and
  `NOAR_GID` to your own user (`id -u`, `id -g`) to keep them yours. The
  database folder (`DB`) is included when it is outside `/data`.
- **Volumes mounted inside `/data`**, such as the server's media
  ([Data](#data)), are left as they are. NoAr plays what it can read there;
  uploads, moves and deletions in them need the folder to be writable by
  NoAr's user. The log says at start which mounted folders it cannot write:
  give them to that user, or set `NOAR_UID` and `NOAR_GID` to their owner.
  A volume mounted `:ro` is not reported.
- **Devices** given to the container (render nodes for VA-API, sound cards,
  video capture, DeckLink cards) are used with their own groups: NoAr gets
  the group of each one, whatever its number on the server. NVIDIA devices
  need nothing more.

`docker exec noar noar ...` (such as `--user-set` or `-g`) runs as the same
user, so the files it writes stay NoAr's. NoAr runs without capabilities and
cannot gain any (`no_new_privs`).

`NOAR_UID: 0` keeps NoAr running as root, as older images did. NoAr also
keeps root by itself, and says so in the log, when its user cannot write the
database folder even after the change of owner: rootless Docker, or a share
that refuses it. Starting the container with `user:` runs everything,
NoAr included, as that user, without the preparation: the time zone of `TZ`
and the change of owner are skipped.

## Ports

| Port | Use |
| --- | --- |
| `8787/tcp` | Web interface, API, HLS (`/public/...`) and XMLTV (`/xmltv/...`) |

NoAr does not host RTMP/SRT input listeners. Publish sources to MediaMTX or
another ingest server, then configure their client URLs as scheduled lives in
NoAr. These outgoing connections need no published input port on NoAr.

## No DNS server

NoAr looks up every name it reaches: GitHub for the update check, an S3
server, and a live, an output or a mail server given by name. Docker gives the
container its DNS servers once, when the container starts. On the server's
network (`network_mode: host`, as with [NDI](ndi.md)) it copies the server's
`/etc/resolv.conf`; on a Compose network its own resolver keeps the servers
that file lists. If the server's network writes that file only after Docker
has started NoAr (`dhcpcd` after a reboot, for example), NoAr is left with
none until the container starts again. The update check then fails with
`dns error ... Temporary failure in name resolution`, and *Settings › Updates*
and the home page say that the server has no DNS server.

To see it, on the server:

```sh
docker exec noar sh -c 'grep nameserver /etc/resolv.conf; getent hosts api.github.com'
```

No `nameserver` line and no address means that NoAr has no DNS server.
`docker restart noar` takes the servers the server has now, until the next
reboot. To fix it for good, give the `noar` service its DNS servers, your
network's first (often the router) and a public one after it, then run
`docker compose up -d`:

```yaml
services:
  noar:
    dns:
      - 192.168.1.1
      - 1.1.1.1
```

Public servers alone do not know the names of your own network (such as
`mediamtx.lan`), so list your network's first. With NDI,
`docker/ndi/enable-ndi.sh` writes these lines in `docker-compose.override.yml`
itself; an override written by an older version gets them when the script
runs again with `--compose-only`.

## Container health

`docker ps` shows the NoAr container as `healthy` while its web server
answers. Every 30 seconds the image asks `NOAR_HEALTHCHECK_URL` from inside
the container; three requests in a row without an answer within 5 seconds
make it `unhealthy`. The first two minutes after a start do not count.

Any answer counts, on purpose. `/health` answers `503` when a channel is off
air, frozen or failed, and a tool that restarts unhealthy containers (Docker
Swarm, an autoheal container) would then stop every channel because of one.
The health check only says that NoAr itself is alive; to know whether the
channels are on air, point an uptime monitor at
[`/health`](api.md#health-check). With plain Docker Compose an `unhealthy`
container is only shown as such: nothing restarts it.

If NoAr listens on another port inside the container (a `command:` with
another `--listen`), set `NOAR_HEALTHCHECK_URL` to match, or turn the check
off in `docker-compose.yml`:

```yaml
services:
  noar:
    healthcheck:
      disable: true
```

## Interface security headers

The pages of the interface are served with a content security policy: a page
runs only the scripts NoAr serves itself, with nothing inline, nothing
evaluated and no plugins. The interface keeps its session in the browser, so
this is what stops a script that got into a page from taking the session.
What the pages show is left open, because artwork, previews and live sources
may be on other servers. The interface's files are also sent with
`X-Content-Type-Options: nosniff` and `Referrer-Policy: same-origin`.

By default any page may show the interface inside a frame, as before. To
keep other sites from framing it (a page that lays its own buttons over the
Player, for example), set `NOAR_FRAME_ANCESTORS` in `docker-compose.yml`:

```yaml
    environment:
      # Only NoAr's own pages:
      NOAR_FRAME_ANCESTORS: "'self'"
      # Or NoAr and a panel that embeds it:
      # NOAR_FRAME_ANCESTORS: "'self' https://panel.example.org"
```

Entries are `'self'`, `'none'`, `*` or addresses, separated by spaces or
commas; one that is not a source is left out with a warning in the log. A
reverse proxy that adds a content security policy of its own narrows this
one: a page then has to pass both.

## Restarting

*Settings › Server and e-mail › Restart NoAr* (global administrators) stops
every channel and starts NoAr again inside the same process, so the container
keeps running and no restart policy is involved. The channels that were on
air start again by themselves, and a scheduled event on air resumes where it
was. To restart only one channel's playout, use the playout card at the top
of the settings menu.

## Time zone

Set `TZ` in `docker-compose.yml` before the first start. Playlists, schedules
and the guide follow the channel time zone, and new channels take it from
`TZ`. Channels that already exist keep theirs; change it in the channel
settings.

## Environment

The image sets these variables:

| Variable | Default | Purpose |
| --- | --- | --- |
| `DB` | `/data/db/noar.db` | Database file |
| `NOAR_SETUP_STORAGE` | `/data/media` | Storage path suggested on the setup page |
| `NOAR_SETUP_PLAYLISTS` | `/data/playlists` | Playlist path suggested on the setup page |
| `NOAR_SETUP_PUBLIC` | `/data/public` | HLS path suggested on the setup page |
| `NOAR_SETUP_LOGS` | `/data/logs` | Log path suggested on the setup page |
| `NOAR_HEALTHCHECK_URL` | `http://127.0.0.1:8787/health` | Address the container health check asks (below) |
| `TZ` | `UTC` (`America/Sao_Paulo` in the compose file) | Time zone |
| `NOAR_UID`, `NOAR_GID` | `1000` | User and group NoAr runs as; `NOAR_UID` `0` keeps root ([User](#user)) |

After the setup, each channel uses the paths saved for it; change them in
the channel settings. Do not set `STORAGE`, `PLAYLISTS`, `PUBLIC` or `LOGS`:
they override the paths of every channel.

## NVIDIA encoding and decoding (NVENC, NVDEC)

With an NVIDIA card, NoAr can encode its output on the card instead of the
processor: choose **H.264 · NVIDIA** (`h264_nvenc`) or **H.265 · NVIDIA**
(`hevc_nvenc`) as the video codec in Settings › Output. The image already has
GStreamer's NVIDIA plugin (`nvh264enc`, `nvh265enc`, from
`gstreamer1.0-plugins-bad`); the card's driver libraries come from the host
when the container is given the card.

The same card also decodes the clips, with nothing to set. The plugin's
decoders (`nvh264dec`, `nvh265dec`) rank above the software ones
(`primary + 1`), so GStreamer picks them for H.264 and H.265 clips whenever
the container sees the card. Clips the card cannot decode, such as 10-bit or
4:2:2 H.264, stay on the processor. Scaling, the frame rate, the logo,
graphics and the L-shape always run on the processor.

1. On the server, install the NVIDIA driver (`nvidia-smi` must work) and the
   [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html),
   then let Docker use it:

   ```sh
   sudo nvidia-ctk runtime configure --runtime=docker
   sudo systemctl restart docker
   ```

2. In `docker-compose.yml`, uncomment the NVIDIA lines of the `noar` service
   (the `NVIDIA_DRIVER_CAPABILITIES` variable and the `deploy` block). The
   `video` capability gives the container the encoder and decoder libraries.

3. Recreate the container and check that GStreamer sees the card:

   ```sh
   docker compose up -d --no-build
   docker exec noar nvidia-smi
   docker exec noar gst-inspect-1.0 nvh264enc | head -5
   ```

   The NVIDIA codecs appear in Settings › Output only when the last command
   finds the element.

4. To see that the card decodes as well, check the decoder, then watch the
   card while the channel is on air:

   ```sh
   docker exec noar gst-inspect-1.0 nvh264dec | grep -E 'Long-name|Rank'
   nvidia-smi pmon -s u -c 5
   ```

   The first command shows `NVDEC H.264 Decoder` with rank `primary + 1`. In
   the second, the `noar` process shows its share of the card's encoder
   (`enc`) and decoder (`dec`) while a clip plays.

GeForce cards limit how many encodes run at once (8 on current drivers);
professional cards do not. Run a new encoder on a test server for a while
before airing with it.

Tested on an NVIDIA T400 (Ubuntu 24.04, the image's GStreamer 1.26.2, an
NVIDIA output codec): one channel used about 9% of the card's encoder and
1–3% of its decoder, and `noar` was the only process on the card. Report what
you find on other cards.

## Prebuilt image

Each release publishes `ghcr.io/luizstsantos/noar:X.Y.Z`, `:X.Y` and
`:latest` through GitHub Actions, and every push to `main` publishes `:main`
(see [Image tags](releasing.md#image-tags)). While the package is private on
GitHub, servers need `docker login ghcr.io` first; make it public in the
package settings to skip that. `docker compose pull && docker compose up -d
--no-build` updates to the newest release without building.

## Updates

NoAr checks every six hours whether a newer image was published: it asks the
GitHub API for the newest stable release whose image was built (the `latest`
image) and compares its commit with the one NoAr was built from (the image
build passes it in as the `NOAR_COMMIT` build argument). A newer image lights a dot on Settings and a
notice on the home page for the global administrator; **Settings › Updates**
lists what changed and shows the command that updates the server. The check
can be turned off on that page, and **Check now** runs it at once.

A fork that publishes its own image sets `NOAR_UPDATE_REPOSITORY=owner/repo`
on the container so the check looks there. An image built locally has no
commit to compare: the page then only shows the newest published one.

### Updating from the settings

The `noar-updater` service of `docker-compose.yml` installs a new version
when the page asks: it runs [Watchtower](https://github.com/nicholas-fedor/watchtower)
with only its HTTP API on, so it never updates anything by itself. It is the
only container that talks to Docker; NoAr only calls its API with a token.
Turn it on once, in the folder of `docker-compose.yml`:

```sh
echo "COMPOSE_PROFILES=updater" >> .env
echo "NOAR_UPDATER_TOKEN=$(openssl rand -hex 24)" >> .env
docker compose up -d
```

Settings › Updates then shows **Updater connected**, and offers:

- **Update now**: the updater pulls the newest image and replaces the NoAr
  container. The channels go off air for a few seconds; a Scheduler event on
  air goes back on air where it was. The page waits and reloads by itself.
- **Schedule**: the same at the next given time of the server clock. If NoAr
  is off at that time, the scheduled update is dropped rather than run late.
- **Update on its own**: every day at the given time, when a new version is
  out.

`docker-compose.yml` names one Watchtower version, by tag and digest, that
was tried with NoAr: it does not change unless the file does, and the
updater never updates itself. A NoAr release that moves to a newer one says
so in its notes; copy the new `image:` line of the `noar-updater` service
into your `docker-compose.yml`, then run `docker compose up -d`.

### If an update goes wrong

Before a new version changes the database, NoAr copies it next to itself, as
`noar.db.pre-update-<date>-<time>-v<N>.bak` in the database folder
(`/data/db` in the container); the three newest copies are kept. To go back:
stop the container, run the previous image tag again, and put the copy in
place of `noar.db` (removing `noar.db-wal` and `noar.db-shm` beside it). If
the copy cannot be made, for example on a full disk, the log says so and the
update goes on.

#### Restoring before graphics conversion (00029)

Migrations `00029` and `00030` are normal sqlx migrations. Startup then converts every
channel's logo and L-shape to templates in one transaction.
It leaves the old graphics columns intact, but the new application no longer
reads them after conversion. Logo/L-shape/ticker editing now opens Composer;
legacy configuration writes update the same layers and bindings. The quick
scenes of earlier versions were removed in 3.0. Migration 00030 also upgrades existing
00029 templates once, preserving edited layers on subsequent starts. Clock
support is not part of this conversion.

Keeping old columns does **not** make an upgraded database usable by an old
binary: sqlx rejects migrations unknown to that binary. Released 2.2.1 knows
through `00027`, so even a database with `00028` already needs restoration.
Rollback means restoring the **pre-update database and previous image
together**. Changes made after the backup, including edited templates, are
not included in the restored database.

Before updating, record the current image digest and keep a database backup.
After startup, confirm the pre-update `.bak` file exists beside the database
and record its exact name and pre-update migration version. Verify the file
itself rather than relying only on console messages. Automatic backups are best effort,
keep only three copies, and run only when sqlx migrations are pending. A
failed conversion can leave the schema migrations applied; a retry does not create another
pre-update copy. Keep the first successful copy separately.

For the default Compose bind mount (`./data:/data`), restore as follows,
substituting the verified backup filename and recorded image digest:

```sh
docker compose stop noar
# Preserve the stopped upgraded database and any SQLite sidecars together.
mkdir -p rollback-saved
cp -a data/db/. rollback-saved/
cp data/db/noar.db.pre-update-<date>-<time>-v27.bak data/db/noar.db
rm -f data/db/noar.db-wal data/db/noar.db-shm
```

Run these commands with the permissions needed by the installation. Preserve
the database's owner and mode. Set `services.noar.image` in a Compose override
to the recorded digest, for example
`ghcr.io/luizstsantos/noar@sha256:<previous-image-digest>`, then run
`docker compose up -d --no-build noar`. Check `/health`, login, configuration
and the real output before resuming normal operation. Never restore a file
while either version is using that database. Custom `DB` paths and named
volumes need the equivalent steps at their actual database location.

This procedure does not choose a release version or authorize publishing an image; see the
[release compatibility policy](releasing.md#what-each-number-means).

The updater only replaces containers labelled
`com.centurylinklabs.watchtower.enable: "true"`, which the compose file puts
on NoAr. A private image needs the `docker login ghcr.io` credentials mounted
into the updater (the line is in the compose file, commented out).

## Forgotten admin password

The password can be set again from the server, without losing anything and
without stopping the channels:

```sh
docker exec -it noar noar --user-set
```

It asks for the **username** (the existing one, to change its password), the
new **password**, the **email** and whether to keep **two-factor
authentication**. Answer *no* there unless the server's mail (SMTP) works:
with it on, signing in waits for a code sent by mail. Sign in with the new
password right away. Without the prompts:

```sh
docker exec -it noar noar --user-set -u admin -m admin@example.org -p 'new password' --two-factor false
```

(this one leaves the password in the shell history). A username that does
not exist yet creates another global administrator, which can then change or
remove the old account in **Settings › Users**. Outside Docker, run
`noar --user-set --db /path/to/noar.db` on the server.

If signing in then fails with *"Could not sign in right now"* (*"Não foi
possível entrar agora"*), wait a minute and try once: sign-in allows three
attempts a minute from one address, and ten failed attempts for one username
in 15 minutes, from any address, stop that username for the rest of the 15
minutes. A wrong password says so instead. Keeping
a session open (the browser renewing its access every few minutes) allows 30
renewals a minute from one address, so a team behind one office address stays
signed in; a renewal the server cannot answer right away does not sign anyone
out.

## Behind a reverse proxy

Forward `X-Forwarded-Proto` and `X-Forwarded-Host` so XMLTV image links use
the public address, and `X-Forwarded-For` so NoAr sees each client's address
for login rate limits and file links. Unless `NOAR_TRUSTED_PROXIES` names your
proxies (below), NoAr believes `X-Forwarded-For` only from a proxy on the same
host or on a private network (loopback, 10/8,
172.16/12, 192.168/16, link-local, fc00::/7); a client connecting from the
internet is identified by its own address. A device on the private network,
though, can also send the header and choose the address it is counted as;
the per-username sign-in limit above still holds for it.

To believe only your proxy, name it in `NOAR_TRUSTED_PROXIES`: addresses or
networks, separated by commas or spaces, for example
`NOAR_TRUSTED_PROXIES: 172.18.0.0/16` for a proxy container on that Docker
network, or the proxy's address. A proxy on the same host (loopback) is always
believed. With Docker's published port, a proxy on the host that connects to
`127.0.0.1:8787` reaches NoAr from the Docker network's gateway (for example
`172.17.0.1`): name that address. Entries that are not an address or network
are left out with a warning in the log. A minimal nginx location:

```nginx
location / {
    proxy_pass http://127.0.0.1:8787;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header X-Forwarded-Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_http_version 1.1;
    proxy_set_header Connection "";
    proxy_buffering off;
}
```

### Uploaded graphics fonts

Composer's **Upload font** stores validated TTF/OTF bytes with channel metadata
in SQLite (migration 00032), and registers them again when the backend starts.
Back up/restore the database to retain those assets. Do not install them into a
running container or expect uploaded fonts to appear as Storage files. Duplicate
filenames create independent immutable assets. A channel accepts up to 32 fonts,
10 MiB each; deleting templates preserves them, and this stage does not provide
a font deletion command. Use fonts whose license permits your intended usage.
