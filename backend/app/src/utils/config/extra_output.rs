//! Outputs that carry the program next to the main one (multi output).

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Output, OutputMode, StreamType,
    output::{
        default_audio_bitrate, default_audio_codec, default_hls_list_size,
        default_hls_playlist_name, default_hls_segment_duration, default_output_audio_sample_rate,
        default_video_codec,
    },
};
use crate::db::models;

/// The most extra outputs a channel can have: each one costs at least a
/// muxer, and one with its own encoding a whole encoder.
pub const MAX_EXTRA_OUTPUTS: usize = 8;

/// The folder of the main HLS output, below the channel's public folder.
const MAIN_HLS_FOLDER: &str = "live";

/// An output that carries the program next to the main one: another HLS,
/// SRT, RTMP, UDP, NDI or DeckLink destination. It sends the main output's
/// encoded stream unless `own_encoding` is on, and when it fails, it alone
/// stops and is opened again.
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, export_to = "playout_config.d.ts")]
pub struct ExtraOutput {
    /// 0 for an output that is not saved yet.
    #[serde(default)]
    pub id: i32,
    /// Names it on the page, in the Player and in the log.
    pub label: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// `hls`, `stream`, `ndi` or `sdi`.
    pub mode: OutputMode,
    /// The address of a stream, the NDI source name or the DeckLink card
    /// (`decklink://N?mode=…`).
    #[serde(default)]
    pub stream_url: String,
    #[serde(default)]
    pub stream_type: StreamType,
    #[serde(default)]
    pub stream_format: String,
    /// The folder of an HLS output, below the channel's public folder.
    #[serde(default)]
    pub hls_folder: String,
    #[serde(default = "default_hls_playlist_name")]
    pub hls_playlist_name: String,
    #[serde(default = "default_hls_segment_duration")]
    pub hls_segment_duration: u32,
    #[serde(default = "default_hls_list_size")]
    pub hls_list_size: u32,
    /// More HLS renditions, as for the main output.
    #[serde(default)]
    pub hls_variants: Vec<String>,
    /// Encodes the program again with the settings below, instead of
    /// sending the main output's encoded stream.
    #[serde(default)]
    pub own_encoding: bool,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_video_codec")]
    pub video_codec: String,
    #[serde(default)]
    pub video_options: BTreeMap<String, String>,
    #[serde(default = "default_audio_codec")]
    pub audio_codec: String,
    #[serde(default)]
    pub audio_options: BTreeMap<String, String>,
    #[serde(default = "default_audio_bitrate")]
    pub audio_bitrate: u32,
    #[serde(default = "default_output_audio_sample_rate")]
    pub audio_sample_rate: u32,
    #[serde(default)]
    pub protocol_options: BTreeMap<String, String>,
    #[serde(default)]
    pub muxer_options: BTreeMap<String, String>,
    #[serde(default)]
    pub metadata_options: BTreeMap<String, String>,
    /// Marks the ad breaks with SCTE-35 (MPEG-TS over SRT, UDP or a custom
    /// address, and HLS), when Settings › Ad breaks marks them.
    #[serde(default)]
    pub scte35: bool,
}

const fn enabled() -> bool {
    true
}

const fn default_width() -> u32 {
    1280
}

const fn default_height() -> u32 {
    720
}

fn options(text: &str) -> BTreeMap<String, String> {
    serde_json::from_str(text).unwrap_or_default()
}

fn json(options: &BTreeMap<String, String>) -> String {
    serde_json::to_string(options).unwrap_or_else(|_| "{}".to_string())
}

impl ExtraOutput {
    pub fn from_row(row: models::ExtraOutput) -> Self {
        Self {
            id: row.id,
            label: row.label,
            enabled: row.enabled,
            mode: row.mode.parse().unwrap_or(OutputMode::Stream),
            stream_url: row.stream_url,
            stream_type: row.stream_type.parse().unwrap_or_default(),
            stream_format: row.stream_format,
            hls_folder: row.hls_folder,
            hls_playlist_name: row.hls_playlist_name,
            hls_segment_duration: u32::try_from(row.hls_segment_duration)
                .unwrap_or_else(|_| default_hls_segment_duration()),
            hls_list_size: u32::try_from(row.hls_list_size)
                .unwrap_or_else(|_| default_hls_list_size()),
            hls_variants: row
                .hls_variants
                .split(';')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_string)
                .collect(),
            own_encoding: row.own_encoding,
            width: u32::try_from(row.width).unwrap_or_else(|_| default_width()),
            height: u32::try_from(row.height).unwrap_or_else(|_| default_height()),
            video_options: Some(options(&row.video_options))
                .filter(|options| !options.is_empty())
                .unwrap_or_else(|| noar_engine::video_option_defaults(&row.video_codec)),
            video_codec: row.video_codec,
            audio_codec: row.audio_codec,
            audio_options: options(&row.audio_options),
            audio_bitrate: u32::try_from(row.audio_bitrate)
                .unwrap_or_else(|_| default_audio_bitrate()),
            audio_sample_rate: u32::try_from(row.audio_sample_rate)
                .unwrap_or_else(|_| default_output_audio_sample_rate()),
            protocol_options: options(&row.protocol_options),
            muxer_options: options(&row.muxer_options),
            metadata_options: options(&row.metadata_options),
            scte35: row.scte35,
        }
    }

    pub fn to_row(&self) -> models::ExtraOutput {
        models::ExtraOutput {
            id: self.id,
            position: 0,
            enabled: self.enabled,
            label: self.label.trim().to_string(),
            mode: self.mode.to_string(),
            stream_url: self.stream_url.trim().to_string(),
            stream_type: match self.stream_type {
                StreamType::Rtmp => "rtmp",
                StreamType::Srt => "srt",
                StreamType::Udp => "udp",
                StreamType::Custom => "custom",
            }
            .to_string(),
            stream_format: self.stream_format.trim().to_string(),
            hls_folder: self.hls_folder.trim().to_string(),
            hls_playlist_name: self.hls_playlist_name.trim().to_string(),
            hls_segment_duration: i64::from(self.hls_segment_duration),
            hls_list_size: i64::from(self.hls_list_size),
            hls_variants: self.hls_variants.join(";"),
            own_encoding: self.own_encoding,
            width: i64::from(self.width),
            height: i64::from(self.height),
            video_codec: self.video_codec.clone(),
            video_options: json(&self.video_options),
            audio_codec: self.audio_codec.clone(),
            audio_options: json(&self.audio_options),
            audio_bitrate: i64::from(self.audio_bitrate),
            audio_sample_rate: i64::from(self.audio_sample_rate),
            protocol_options: json(&self.protocol_options),
            muxer_options: json(&self.muxer_options),
            metadata_options: json(&self.metadata_options),
            scte35: self.scte35,
        }
    }

    /// Whether the program is encoded for it; NDI and DeckLink take it
    /// uncompressed.
    fn encoded(&self) -> bool {
        matches!(self.mode, OutputMode::HLS | OutputMode::Stream)
    }

    /// Whether it can carry SCTE-35: MPEG-TS (SRT, UDP, a custom `mpegts`
    /// address) and HLS.
    pub fn carries_scte35(&self) -> bool {
        match self.mode {
            OutputMode::HLS => true,
            OutputMode::Stream => match self.stream_type {
                StreamType::Srt | StreamType::Udp => true,
                StreamType::Custom => self.stream_format.trim() == "mpegts",
                StreamType::Rtmp => false,
            },
            _ => false,
        }
    }

    /// It as a main output would be, with the main output's frame rate and,
    /// unless it has its own, its encoding: checked the same way.
    fn as_output(&self, main: &Output) -> Output {
        let own = self.own_encoding && self.encoded();

        Output {
            id: self.id,
            mode: self.mode.clone(),
            stream_url: self.stream_url.trim().to_string(),
            stream_type: self.stream_type,
            stream_format: self.stream_format.trim().to_string(),
            hls_playlist_name: self.hls_playlist_name.trim().to_string(),
            hls_segment_duration: self.hls_segment_duration,
            hls_list_size: self.hls_list_size,
            desktop_fullscreen: false,
            width: if own { self.width } else { main.width },
            height: if own { self.height } else { main.height },
            fps: main.fps,
            video_codec: if own {
                self.video_codec.clone()
            } else {
                main.video_codec.clone()
            },
            video_options: if own {
                self.video_options.clone()
            } else {
                main.video_options.clone()
            },
            protocol_options: self.protocol_options.clone(),
            muxer_options: self.muxer_options.clone(),
            metadata_options: self.metadata_options.clone(),
            audio_codec: if own {
                self.audio_codec.clone()
            } else {
                main.audio_codec.clone()
            },
            audio_options: if own {
                self.audio_options.clone()
            } else {
                main.audio_options.clone()
            },
            audio_bitrate: if own {
                self.audio_bitrate
            } else {
                main.audio_bitrate
            },
            audio_sample_rate: if own {
                self.audio_sample_rate
            } else {
                main.audio_sample_rate
            },
            hls_variants: self.hls_variants.clone(),
        }
    }

    /// Checks it on its own; [`validate_extra_outputs`] checks the outputs
    /// together.
    pub fn validate(&self, main: &Output) -> Result<(), String> {
        let label = self.label.trim();
        if label.is_empty() {
            return Err("an extra output needs a name".to_string());
        }
        if label.chars().count() > 64 {
            return Err(format!(
                "the name of extra output {label:?} is longer than 64 characters"
            ));
        }
        let fail = |error: String| format!("extra output {label:?}: {error}");

        if self.mode == OutputMode::Desktop {
            return Err(fail("the desktop window cannot be an extra output".into()));
        }
        if self.own_encoding && !self.encoded() {
            return Err(fail(
                "NDI and DeckLink take the program uncompressed, without an encoding of their own"
                    .into(),
            ));
        }
        if self.scte35 && !self.carries_scte35() {
            return Err(fail(
                "SCTE-35 travels only in MPEG-TS (SRT, UDP) and HLS".into(),
            ));
        }
        if self.mode == OutputMode::HLS {
            validate_hls_folder(self.hls_folder.trim()).map_err(fail)?;
        }

        self.as_output(main).validate().map_err(fail)
    }

    /// The folder an HLS output writes in, under the channel's `public`
    /// folder. Its segments are not media to play.
    pub fn hls_directory(&self, public: &Path) -> Option<PathBuf> {
        let folder = self.hls_folder.trim();

        (self.mode == OutputMode::HLS && !folder.is_empty()).then(|| public.join(folder))
    }

    /// The engine's description of it. `status` is where it reports how it
    /// reaches its destination.
    pub fn engine(
        &self,
        main: &Output,
        public: &Path,
        subtitle: Option<noar_engine::HlsSubtitle>,
        status: noar_engine::OutputLink,
    ) -> Result<noar_engine::ExtraOutput, String> {
        let output = self.as_output(main);
        let target = match self.mode {
            OutputMode::Stream => noar_engine::ExtraTarget::Stream {
                url: output.stream_url.clone(),
                muxer: self
                    .stream_type
                    .engine_stream_type()
                    .muxer(&output.stream_format)
                    .to_string(),
                protocol_options: output.protocol_options.clone(),
                muxer_options: output.muxer_options.clone(),
                metadata_options: output.metadata_options.clone(),
            },
            OutputMode::HLS => {
                let folder = self
                    .hls_directory(public)
                    .ok_or_else(|| "an HLS folder is required".to_string())?;
                std::fs::create_dir_all(&folder)
                    .map_err(|error| format!("creating {}: {error}", folder.display()))?;
                noar_engine::ExtraTarget::Hls {
                    path: folder
                        .join(format!("{}.m3u8", output.hls_playlist_name))
                        .to_string_lossy()
                        .into_owned(),
                    variants: output.hls_streams()?,
                    subtitle,
                    segment_seconds: output.hls_segment_duration,
                    list_size: output.hls_list_size,
                    muxer_options: output.muxer_options.clone(),
                    metadata_options: output.metadata_options.clone(),
                }
            }
            OutputMode::Ndi => noar_engine::ExtraTarget::Ndi {
                name: output.stream_url.clone(),
            },
            OutputMode::Sdi => noar_engine::ExtraTarget::DeckLink {
                address: output.stream_url.clone(),
            },
            OutputMode::Desktop => {
                return Err("the desktop window cannot be an extra output".to_string());
            }
        };
        let encoding = (self.own_encoding && self.encoded()).then(|| noar_engine::ExtraEncoding {
            width: output.width,
            height: output.height,
            video_codec: output.video_codec.clone(),
            video_options: output.video_options.clone(),
            audio_codec: output.audio_codec.clone(),
            audio_options: output.audio_options.clone(),
            audio_bitrate: u64::from(output.audio_bitrate) * 1_000,
            output_sample_rate: Some(output.audio_sample_rate),
        });

        Ok(noar_engine::ExtraOutput {
            label: self.label.trim().to_string(),
            target,
            encoding,
            scte35: self.scte35,
            status,
        })
    }
}

fn validate_hls_folder(folder: &str) -> Result<(), String> {
    if folder.is_empty() {
        return Err("an HLS output needs a folder".to_string());
    }
    if folder.len() > 64
        || !folder
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err(
            "the HLS folder may only hold ASCII letters, numbers, '_' and '-' (up to 64)"
                .to_string(),
        );
    }
    if folder.eq_ignore_ascii_case(MAIN_HLS_FOLDER) {
        return Err(format!(
            "the HLS folder {MAIN_HLS_FOLDER:?} belongs to the main output"
        ));
    }

    Ok(())
}

/// The DeckLink card and connector of an address, without the mode.
fn card(address: &str) -> String {
    address
        .trim()
        .split_once('?')
        .map_or(address.trim(), |(card, _)| card)
        .to_ascii_lowercase()
}

/// Checks each extra output, and that they do not take what another output
/// uses: a name, an HLS folder, an NDI source name or a DeckLink card.
pub fn validate_extra_outputs(main: &Output, outputs: &[ExtraOutput]) -> Result<(), String> {
    if outputs.len() > MAX_EXTRA_OUTPUTS {
        return Err(format!(
            "a channel can have at most {MAX_EXTRA_OUTPUTS} extra outputs"
        ));
    }
    if main.mode == OutputMode::Desktop && outputs.iter().any(|output| output.enabled) {
        return Err("the desktop window cannot have extra outputs".to_string());
    }

    let mut labels = HashSet::new();
    let mut folders = HashSet::new();
    let mut ndi = HashSet::new();
    let mut cards = HashSet::new();
    match main.mode {
        OutputMode::Ndi => {
            ndi.insert(main.stream_url.trim().to_lowercase());
        }
        OutputMode::Sdi => {
            cards.insert(card(&main.stream_url));
        }
        _ => {}
    }

    for output in outputs {
        output.validate(main)?;
        let label = output.label.trim();

        if !labels.insert(label.to_lowercase()) {
            return Err(format!("two extra outputs are named {label:?}"));
        }
        if !output.enabled {
            continue;
        }
        let taken = match output.mode {
            OutputMode::HLS => !folders.insert(output.hls_folder.trim().to_lowercase()),
            OutputMode::Ndi => !ndi.insert(output.stream_url.trim().to_lowercase()),
            OutputMode::Sdi => !cards.insert(card(&output.stream_url)),
            _ => false,
        };
        if taken {
            return Err(format!(
                "extra output {label:?} uses an HLS folder, NDI name or DeckLink card another output uses"
            ));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main() -> Output {
        Output {
            id: 1,
            mode: OutputMode::Stream,
            stream_url: "srt://127.0.0.1:9000".to_string(),
            stream_type: StreamType::Srt,
            stream_format: String::new(),
            hls_playlist_name: "stream".to_string(),
            hls_segment_duration: 6,
            hls_list_size: 600,
            desktop_fullscreen: false,
            width: 1280,
            height: 720,
            fps: 25.0,
            video_codec: "libx264".to_string(),
            video_options: noar_engine::video_option_defaults("libx264"),
            protocol_options: BTreeMap::new(),
            muxer_options: BTreeMap::new(),
            metadata_options: BTreeMap::new(),
            audio_codec: "aac".to_string(),
            audio_options: BTreeMap::new(),
            audio_bitrate: 128,
            audio_sample_rate: 48_000,
            hls_variants: Vec::new(),
        }
    }

    fn extra(label: &str, mode: OutputMode) -> ExtraOutput {
        let mut row = models::ExtraOutput {
            label: label.to_string(),
            enabled: true,
            mode: mode.to_string(),
            stream_type: "srt".to_string(),
            hls_playlist_name: "stream".to_string(),
            hls_segment_duration: 6,
            hls_list_size: 600,
            width: 640,
            height: 360,
            video_codec: "libx264".to_string(),
            video_options: "{}".to_string(),
            audio_codec: "aac".to_string(),
            audio_options: "{}".to_string(),
            audio_bitrate: 96,
            audio_sample_rate: 48_000,
            protocol_options: "{}".to_string(),
            muxer_options: "{}".to_string(),
            metadata_options: "{}".to_string(),
            ..Default::default()
        };
        row.stream_url = match mode {
            OutputMode::HLS => String::new(),
            OutputMode::Ndi => "NoAr backup".to_string(),
            OutputMode::Sdi => "decklink://1?mode=1080p25".to_string(),
            _ => "srt://192.0.2.10:9000".to_string(),
        };
        row.hls_folder = if mode == OutputMode::HLS {
            "web".to_string()
        } else {
            String::new()
        };
        ExtraOutput::from_row(row)
    }

    #[test]
    fn an_extra_output_is_saved_and_read_back_unchanged() {
        let mut output = extra("Backup", OutputMode::Stream);
        output.own_encoding = true;
        output.scte35 = true;
        output.protocol_options = BTreeMap::from([("latency".into(), "200000".into())]);
        output.hls_variants = vec!["low:640x360:800k:96k".to_string()];

        let read = ExtraOutput::from_row(output.to_row());

        assert_eq!(
            serde_json::to_value(&read).unwrap(),
            serde_json::to_value(&output).unwrap()
        );
    }

    #[test]
    fn scte35_goes_only_where_mpeg_ts_or_hls_goes() {
        let main = main();
        let mut srt = extra("SRT", OutputMode::Stream);
        srt.scte35 = true;
        assert!(srt.validate(&main).is_ok(), "{:?}", srt.validate(&main));

        let mut rtmp = extra("YouTube", OutputMode::Stream);
        rtmp.stream_type = StreamType::Rtmp;
        rtmp.stream_url = "rtmp://a.rtmp.youtube.com/live2/key".to_string();
        assert!(rtmp.validate(&main).is_ok());
        rtmp.scte35 = true;
        assert!(rtmp.validate(&main).unwrap_err().contains("SCTE-35"));

        let mut hls = extra("Web", OutputMode::HLS);
        hls.scte35 = true;
        assert!(hls.validate(&main).is_ok(), "{:?}", hls.validate(&main));
    }

    #[test]
    fn an_extra_output_is_checked_with_the_main_encoding_unless_it_has_its_own() {
        let mut main = main();
        main.video_codec = "nonexistent".to_string();
        let mut output = extra("Backup", OutputMode::Stream);
        // It sends the main output's stream: that codec must suit it.
        assert!(output.validate(&main).unwrap_err().contains("codec"));
        output.own_encoding = true;
        assert!(
            output.validate(&main).is_ok(),
            "{:?}",
            output.validate(&main)
        );
    }

    #[test]
    fn extra_outputs_do_not_share_names_folders_ndi_sources_or_cards() {
        let main = main();
        let hls = extra("Web", OutputMode::HLS);
        assert!(validate_extra_outputs(&main, std::slice::from_ref(&hls)).is_ok());

        let mut same_folder = extra("Web 2", OutputMode::HLS);
        same_folder.hls_folder = "WEB".to_string();
        assert!(validate_extra_outputs(&main, &[hls.clone(), same_folder.clone()]).is_err());
        // Switched off, it takes nothing.
        same_folder.enabled = false;
        assert!(validate_extra_outputs(&main, &[hls.clone(), same_folder]).is_ok());

        let mut live = extra("Live", OutputMode::HLS);
        live.hls_folder = "live".to_string();
        assert!(validate_extra_outputs(&main, &[live]).is_err());

        let named = extra("web", OutputMode::Stream);
        assert!(validate_extra_outputs(&main, &[hls, named]).is_err());

        let mut sdi_main = main.clone();
        sdi_main.mode = OutputMode::Sdi;
        sdi_main.stream_url = "decklink://1?mode=1080p25".to_string();
        let mut card = extra("Card", OutputMode::Sdi);
        card.stream_url = "decklink://1?mode=1080i50".to_string();
        assert!(validate_extra_outputs(&sdi_main, std::slice::from_ref(&card)).is_err());
        card.stream_url = "decklink://2?mode=1080p25".to_string();
        assert!(
            card.validate(&sdi_main).is_ok(),
            "{:?}",
            card.validate(&sdi_main)
        );

        let too_many: Vec<_> = (0..=MAX_EXTRA_OUTPUTS)
            .map(|index| extra(&format!("SRT {index}"), OutputMode::Stream))
            .collect();
        assert!(validate_extra_outputs(&main, &too_many).is_err());
    }

    #[test]
    fn the_desktop_window_has_no_extra_outputs() {
        let mut main = main();
        main.mode = OutputMode::Desktop;
        assert!(validate_extra_outputs(&main, &[extra("SRT", OutputMode::Stream)]).is_err());
        assert!(validate_extra_outputs(&main, &[]).is_ok());
    }
}
