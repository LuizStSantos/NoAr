-- Outputs that carry the program next to the main one (multi output): more
-- HLS, SRT, RTMP, UDP, NDI or DeckLink destinations, each with its own
-- settings. They send the main output's encoded stream unless own_encoding
-- is on, and never stop the channel when they fail.
CREATE TABLE config_output_extra (
    id INTEGER PRIMARY KEY,
    config_id INTEGER NOT NULL,
    position INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    label TEXT NOT NULL DEFAULT '',
    mode TEXT NOT NULL DEFAULT 'stream' CHECK (mode IN ('hls', 'stream', 'ndi', 'sdi')),
    stream_url TEXT NOT NULL DEFAULT '',
    stream_type TEXT NOT NULL DEFAULT 'srt',
    stream_format TEXT NOT NULL DEFAULT '',
    hls_folder TEXT NOT NULL DEFAULT '',
    hls_playlist_name TEXT NOT NULL DEFAULT 'stream',
    hls_segment_duration INTEGER NOT NULL DEFAULT 6,
    hls_list_size INTEGER NOT NULL DEFAULT 600,
    hls_variants TEXT NOT NULL DEFAULT '',
    own_encoding INTEGER NOT NULL DEFAULT 0 CHECK (own_encoding IN (0, 1)),
    width INTEGER NOT NULL DEFAULT 1280,
    height INTEGER NOT NULL DEFAULT 720,
    video_codec TEXT NOT NULL DEFAULT 'libx264',
    video_options TEXT NOT NULL DEFAULT '{}',
    audio_codec TEXT NOT NULL DEFAULT 'aac',
    audio_options TEXT NOT NULL DEFAULT '{}',
    audio_bitrate INTEGER NOT NULL DEFAULT 128,
    audio_sample_rate INTEGER NOT NULL DEFAULT 48000,
    protocol_options TEXT NOT NULL DEFAULT '{}',
    muxer_options TEXT NOT NULL DEFAULT '{}',
    metadata_options TEXT NOT NULL DEFAULT '{}',
    scte35 INTEGER NOT NULL DEFAULT 0 CHECK (scte35 IN (0, 1)),
    FOREIGN KEY (config_id) REFERENCES config (id) ON UPDATE CASCADE ON DELETE CASCADE
);

CREATE INDEX config_output_extra_config ON config_output_extra (config_id, position);
