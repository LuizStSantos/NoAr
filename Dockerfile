# NoAr image: builds the web interface and the server, then ships them on a
# slim Debian with the native GStreamer runtime and codec plugins.
#
#   docker compose up -d
#
# The first visit to http://<server>:8787 opens the setup page.

ARG NODE_IMAGE=node:24-trixie-slim
ARG RUST_IMAGE=rust:1.99.1-slim-trixie
ARG RUNTIME_IMAGE=debian:trixie-slim

# Keep independent input/output sockets safe when their shared SRT runtime is
# initialized and released. Debian's SRT 1.5.4 misses a startup reference; use
# the corrected release with the same GnuTLS ABI.
FROM ${RUNTIME_IMAGE} AS srt-build
RUN --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export APT_CONFIG=/tmp/noar-apt.conf; \
        printf 'Acquire::https::CaInfo "/run/secrets/proxy_ca";\n' > "$APT_CONFIG"; \
        sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
    fi; \
    apt-get update && \
    apt-get install -y --no-install-recommends \
        ca-certificates cmake curl g++ libgnutls28-dev make pkg-config && \
    rm -rf /var/lib/apt/lists/* /tmp/noar-apt.conf
COPY docker/srt /src/srt
RUN --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export CURL_CA_BUNDLE=/run/secrets/proxy_ca; \
    fi; \
    sh /src/srt/build.sh /opt/noar-srt && \
    cc -Wall -Wextra -Werror /src/srt/test-lifecycle.c \
        -I/opt/noar-srt/include -L/opt/noar-srt/lib \
        -Wl,-rpath,/opt/noar-srt/lib -lsrt-gnutls -o /tmp/test-srt-lifecycle && \
    timeout 30 /tmp/test-srt-lifecycle

# GStreamer core and gst-plugins-base 1.26.11 over Debian's 1.26.2: in 1.26.2,
# decodebin3 aborts the process when a live MPEG-TS source changes its streams
# (an encoder dropping its video, or adding it back). The other plugin sets
# stay Debian's.
FROM ${RUNTIME_IMAGE} AS gstreamer-build
RUN --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export APT_CONFIG=/tmp/noar-apt.conf; \
        printf 'Acquire::https::CaInfo "/run/secrets/proxy_ca";\n' > "$APT_CONFIG"; \
        sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
    fi; \
    apt-get update && \
    apt-get install -y --no-install-recommends \
        bison ca-certificates curl flex g++ gcc meson ninja-build pkg-config xz-utils \
        libglib2.0-dev \
        libavcodec-dev libavfilter-dev libavformat-dev libavutil-dev \
        libogg-dev libopus-dev liborc-0.4-dev libpango1.0-dev libtheora-dev libvorbis-dev && \
    rm -rf /var/lib/apt/lists/* /tmp/noar-apt.conf
COPY docker/gstreamer /src/gstreamer
RUN --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export CURL_CA_BUNDLE=/run/secrets/proxy_ca; \
    fi; \
    sh /src/gstreamer/build.sh /opt/noar-gst

# --- Web interface -----------------------------------------------------------
FROM ${NODE_IMAGE} AS frontend
WORKDIR /src

COPY package.json package-lock.json ./
RUN --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export NODE_EXTRA_CA_CERTS=/run/secrets/proxy_ca; \
    fi; \
    npm ci --no-audit --no-fund

COPY tsconfig.json vite.config.ts ./
COPY frontend ./frontend
RUN npm run build

# --- Server ------------------------------------------------------------------
FROM ${RUST_IMAGE} AS backend
ENV DEBIAN_FRONTEND=noninteractive

RUN --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export APT_CONFIG=/tmp/noar-apt.conf; \
        printf 'Acquire::https::CaInfo "/run/secrets/proxy_ca";\n' > "$APT_CONFIG"; \
        sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
    fi; \
    apt-get update && \
    apt-get install -y --no-install-recommends \
        libgstreamer1.0-dev \
        libgstreamer-plugins-base1.0-dev \
        libgstreamer-plugins-bad1.0-dev \
        pkg-config && \
    pkg-config --atleast-version=1.26 gstreamer-1.0 && \
    pkg-config --atleast-version=1.26 gstreamer-app-1.0 && \
    pkg-config --atleast-version=1.26 gstreamer-audio-1.0 && \
    pkg-config --atleast-version=1.26 gstreamer-video-1.0 && \
    pkg-config --atleast-version=1.26 gstreamer-pbutils-1.0 && \
    pkg-config --atleast-version=1.26 gstreamer-mpegts-1.0 && \
    rm -rf /var/lib/apt/lists/* /tmp/noar-apt.conf

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo ./.cargo
COPY backend ./backend
COPY migrations ./migrations
COPY --from=frontend /src/frontend/dist ./frontend/dist

ENV NOAR_FRONTEND_PREBUILT=1
# The commit being built, so NoAr can tell when a newer image is published.
ARG NOAR_COMMIT=""
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export CARGO_HTTP_CAINFO=/run/secrets/proxy_ca; \
    fi; \
    cargo build --release --locked --package noar --no-default-features --features embed_frontend && \
    install -m 755 target/release/noar /usr/local/bin/noar

# Record which Debian packages provide the shared libraries the binary needs,
# so the runtime image installs those in addition to dynamically loaded plugins.
RUN ldd /usr/local/bin/noar \
        | awk '/=> \// { print $3 }' \
        | xargs -r realpath \
        | xargs -r dpkg -S 2>/dev/null \
        | cut -d: -f1 \
        | sort -u > /runtime-packages.txt && \
    cat /runtime-packages.txt

# --- Runtime -----------------------------------------------------------------
FROM ${RUNTIME_IMAGE}
ENV DEBIAN_FRONTEND=noninteractive

COPY --from=backend /runtime-packages.txt /tmp/runtime-packages.txt
RUN --mount=type=secret,id=proxy_ca,mode=0444 \
    if [ -f /run/secrets/proxy_ca ]; then \
        export APT_CONFIG=/tmp/noar-apt.conf; \
        printf 'Acquire::https::CaInfo "/run/secrets/proxy_ca";\n' > "$APT_CONFIG"; \
        sed -i 's|http://deb.debian.org|https://deb.debian.org|g' /etc/apt/sources.list.d/debian.sources; \
    fi; \
    apt-get update && \
    apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
        fonts-dejavu-core \
        glib-networking \
        gstreamer1.0-tools \
        gstreamer1.0-plugins-base \
        gstreamer1.0-plugins-good \
        gstreamer1.0-plugins-bad \
        gstreamer1.0-plugins-ugly \
        gstreamer1.0-libav \
        tini \
        tzdata \
        $(cat /tmp/runtime-packages.txt) && \
    rm -rf /var/lib/apt/lists/* /tmp/runtime-packages.txt /tmp/noar-apt.conf

# GStreamer core and base 1.26.11 replace Debian's 1.26.2 files in place.
COPY --from=gstreamer-build /opt/noar-gst/usr/ /usr/

# Prefer the corrected GnuTLS library over Debian's affected build.
# Keep the package-provided dependencies installed and record its provenance.
COPY --from=srt-build /opt/noar-srt/lib/libsrt-gnutls.so* /usr/local/lib/
COPY --from=srt-build /opt/noar-srt/share/noar/srt-build.txt /usr/local/share/noar/srt-build.txt
COPY --from=srt-build /opt/noar-srt/share/licenses/noar-srt /usr/local/share/licenses/noar-srt
RUN ldconfig && \
    export GST_REGISTRY=/tmp/noar-gstreamer-registry.bin && \
    gst-inspect-1.0 --version | grep -q 'GStreamer 1.26.11' && \
    gst-inspect-1.0 uridecodebin3 | grep -q 'Version.*1.26.11' && \
    gst-inspect-1.0 avdec_h264 | grep -q 'Version.*1.26.11' && \
    for factory in appsrc appsink uridecodebin uridecodebin3 hlsdemux2 videoconvert videoscale videorate \
        audioconvert audioresample audiorate x264enc avenc_aac h264parse aacparse \
        mpegtsmux tsdemux srtsrc srtsink rtmp2src rtmp2sink flvmux \
        qtdemux qtmux matroskamux splitmuxsink; do \
        gst-inspect-1.0 "$factory" >/dev/null || exit 1; \
    done && \
    rm -f /tmp/noar-gstreamer-registry.bin

COPY --from=backend /usr/local/bin/noar /usr/local/libexec/noar

# NoAr runs as the user noar, 1000:1000 unless NOAR_UID and NOAR_GID say
# otherwise. The entrypoint starts as root to set the time zone and give
# NoAr the files under /data; `noar` then drops root, with the groups of the
# devices given to the container, also when run with `docker exec`.
# NOAR_UID=0 keeps root. See docs/docker.md, "User".
RUN groupadd --gid 1000 noar && \
    useradd --uid 1000 --gid noar --home-dir /home/noar --create-home \
        --shell /usr/sbin/nologin noar
COPY --chmod=755 docker/runtime/entrypoint.sh /usr/local/bin/noar-entrypoint
COPY --chmod=755 docker/runtime/noar.sh /usr/local/bin/noar

# Default overlay logo and WebVTT placeholder copied into new storages.
COPY assets/dummy.vtt assets/logo.png /usr/share/noar/

# Everything NoAr keeps lives under /data: mount it as a volume. The
# NOAR_SETUP_* paths only fill the setup page; each channel keeps the paths
# saved for it.
ENV DB=/data/db/noar.db \
    NOAR_SETUP_STORAGE=/data/media \
    NOAR_SETUP_PLAYLISTS=/data/playlists \
    NOAR_SETUP_PUBLIC=/data/public \
    NOAR_SETUP_LOGS=/data/logs \
    NOAR_HEALTHCHECK_URL=http://127.0.0.1:8787/health \
    TZ=UTC

RUN mkdir -p /data/db /data/media /data/playlists /data/public /data/logs && \
    chown -R noar:noar /data
VOLUME ["/data"]
WORKDIR /data

EXPOSE 8787

# Healthy while the web server answers, whatever it answers: /health says 503
# when a channel is off air, and a tool that restarts unhealthy containers
# would then take every channel down for one. Watch the channels with a
# monitor on /health instead (see docs/docker.md, "Container health").
HEALTHCHECK --interval=30s --timeout=5s --start-period=120s --retries=3 \
    CMD curl --silent --output /dev/null --max-time 4 "$NOAR_HEALTHCHECK_URL" || exit 1

ENTRYPOINT ["tini", "--", "noar-entrypoint"]
CMD ["--listen", "0.0.0.0:8787"]
