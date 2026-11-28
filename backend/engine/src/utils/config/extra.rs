//! Outputs that carry the program at the same time as the main output.

use std::collections::BTreeMap;

use super::{AudioOptions, HlsSubtitle, HlsVariant, VideoOptions};

/// One more destination of the program, next to the main output. It never
/// stops the channel: when it fails it stops alone, says why in its status,
/// and is opened again a little later.
#[derive(Debug, Clone)]
pub struct ExtraOutput {
    /// How the log and the status name it.
    pub label: String,
    pub target: ExtraTarget,
    /// A picture size and codecs of its own. `None` sends what the main
    /// output encodes, without encoding again.
    pub encoding: Option<ExtraEncoding>,
    /// Marks the ad breaks with SCTE-35; only MPEG-TS and HLS carry it.
    pub scte35: bool,
    /// How it reaches its destination; outlasts a playout restart.
    pub status: crate::OutputLink,
}

/// Where an extra output sends the program.
#[derive(Debug, Clone)]
pub enum ExtraTarget {
    /// `muxer` (`mpegts`, `flv`, ...) sent to a network address, or written
    /// to a file.
    Stream {
        url: String,
        muxer: String,
        protocol_options: BTreeMap<String, String>,
        muxer_options: BTreeMap<String, String>,
        metadata_options: BTreeMap<String, String>,
    },
    /// An HLS playlist and its segments, at `path`. The first variant is the
    /// base rendition; with more than one, a master playlist goes next to
    /// them.
    Hls {
        path: String,
        variants: Vec<HlsVariant>,
        subtitle: Option<HlsSubtitle>,
        segment_seconds: u32,
        list_size: u32,
        muxer_options: BTreeMap<String, String>,
        metadata_options: BTreeMap<String, String>,
    },
    /// The uncompressed program as an NDI source.
    Ndi { name: String },
    /// The uncompressed program on a DeckLink card (`decklink://N?mode=…`).
    DeckLink { address: String },
}

impl ExtraTarget {
    /// Whether the program is encoded for it; NDI and DeckLink take it
    /// uncompressed.
    pub fn is_encoded(&self) -> bool {
        matches!(self, Self::Stream { .. } | Self::Hls { .. })
    }

    /// Whether it can carry SCTE-35: MPEG-TS and HLS.
    pub fn carries_scte35(&self) -> bool {
        match self {
            Self::Stream { muxer, .. } => muxer == "mpegts",
            Self::Hls { .. } => true,
            Self::Ndi { .. } | Self::DeckLink { .. } => false,
        }
    }
}

/// An encoding of its own for an extra output.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraEncoding {
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub video_options: VideoOptions,
    pub audio_codec: String,
    pub audio_options: AudioOptions,
    /// In bits per second.
    pub audio_bitrate: u64,
    /// The encoded sample rate, when it differs from the engine's.
    pub output_sample_rate: Option<u32>,
}

impl ExtraEncoding {
    /// `config` with this encoding instead of its own.
    pub(crate) fn apply(&self, config: &mut super::OutputConfig) {
        config.width = self.width;
        config.height = self.height;
        config.video_codec = self.video_codec.clone();
        config.video_options = self.video_options.clone();
        config.audio_codec = self.audio_codec.clone();
        config.audio_options = self.audio_options.clone();
        config.audio_bitrate = self.audio_bitrate;
        config.output_sample_rate = self.output_sample_rate;
    }
}
