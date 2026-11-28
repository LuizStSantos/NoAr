//! Outputs that carry the program next to the main one ([`ExtraOutput`]).
//!
//! An extra output sends the main output's encoded stream, encodes the
//! program again for itself, or takes it uncompressed (NDI, a DeckLink
//! card). It never stops the channel: when it fails, it alone stops, its
//! status says why, and it is opened again after a pause that grows to a
//! minute.

use std::{
    sync::{Arc, PoisonError},
    time::{Duration, Instant},
};

use ::gstreamer as gst;
use anyhow::{Context, Result};

use super::{AUDIO_BACKLOG, Destination, Encoder, VIDEO_BACKLOG, configure_rendition, feed};
use crate::{
    output::{
        gst_hls::HlsPlaylist, hls, link::public_address, ndi::NdiSink, scte35::SpliceControl,
        video_card::DeckLinkSink, vtt::VttCue,
    },
    utils::config::{ExtraOutput, ExtraTarget, OutputConfig},
};

/// The first pause before an extra output that failed is opened again.
const FIRST_RETRY: Duration = if cfg!(test) {
    Duration::from_millis(300)
} else {
    Duration::from_secs(5)
};
/// The longest pause between two tries.
const LAST_RETRY: Duration = Duration::from_secs(60);
/// How often an extra output that drops frames is reported again.
const BEHIND_WARNING: Duration = Duration::from_secs(30);

/// Which SCTE-35 control an extra output marks the breaks with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpliceRole {
    /// The channel's own: no output before it carries SCTE-35, so it is the
    /// one that announces each break and reports it.
    Main,
    /// A copy that follows the channel's plan and measures its own muxer.
    Copy,
}

pub(super) struct Extra {
    spec: ExtraOutput,
    splice: Option<SpliceRole>,
    running: Option<Running>,
    retry_at: Option<Instant>,
    pause: Duration,
    behind_warned: Option<Instant>,
}

#[derive(Default)]
struct Running {
    /// Destinations fed by the main output's encoder.
    shared: Vec<Arc<Destination>>,
    /// Encoders of its own, each with its destination.
    encoders: Vec<Encoder>,
    ndi: Option<NdiSink>,
    decklink: Option<DeckLinkSink>,
    /// A frame could not be given to it.
    failure: Option<String>,
}

/// The extra outputs of `config`, each with the SCTE-35 control it uses:
/// the channel's own for the first that carries SCTE-35 when the main
/// output does not, a copy for the others.
pub(super) fn plan(config: &OutputConfig, main_carries_scte35: bool) -> Vec<Extra> {
    let mut main_taken = main_carries_scte35;

    config
        .extra_outputs
        .iter()
        .cloned()
        .map(|spec| {
            let carries = config.scte35.is_some() && spec.scte35 && spec.target.carries_scte35();
            let splice = carries.then(|| {
                if main_taken {
                    SpliceRole::Copy
                } else {
                    main_taken = true;
                    SpliceRole::Main
                }
            });

            Extra {
                spec,
                splice,
                running: None,
                retry_at: None,
                pause: FIRST_RETRY,
                behind_warned: None,
            }
        })
        .collect()
}

/// Whether an extra output of `config` marks breaks with SCTE-35.
pub(super) fn any_carries_scte35(config: &OutputConfig) -> bool {
    config.scte35.is_some()
        && config
            .extra_outputs
            .iter()
            .any(|spec| spec.scte35 && spec.target.carries_scte35())
}

/// Key frames, in frames, for an encoder whose stream an HLS output with
/// `segment_seconds` cuts into segments.
pub(super) fn hls_keyframe_interval(fps: u32, segment_seconds: u32) -> u32 {
    fps.saturating_mul(if segment_seconds.is_multiple_of(2) {
        2
    } else {
        1
    })
}

/// The key frame interval of the main encoder when an extra HLS output
/// cuts its segments from it.
pub(super) fn shared_hls_keyframes(config: &OutputConfig) -> Option<u32> {
    config
        .extra_outputs
        .iter()
        .find_map(|spec| match &spec.target {
            ExtraTarget::Hls {
                segment_seconds, ..
            } if spec.encoding.is_none() => {
                Some(hls_keyframe_interval(config.fps, *segment_seconds))
            }
            _ => None,
        })
}

impl Extra {
    /// Whether it needs the main output's encoder.
    pub(super) fn shares_main_encode(&self) -> bool {
        self.spec.target.is_encoded() && self.spec.encoding.is_none()
    }

    fn name(&self) -> String {
        format!("Extra output \"{}\"", self.spec.label)
    }

    /// Where it sends the program, without secrets.
    fn destination(&self) -> String {
        match &self.spec.target {
            ExtraTarget::Stream { url, .. } => public_address(url),
            ExtraTarget::Hls { path, .. } => path.clone(),
            ExtraTarget::Ndi { name } => format!("NDI {name}"),
            ExtraTarget::DeckLink { address } => address.clone(),
        }
    }

    /// A network stream says how it is connected by itself.
    fn reports_its_link(&self) -> bool {
        matches!(&self.spec.target, ExtraTarget::Stream { url, .. } if url.contains("://"))
    }

    /// Opens it; when that fails, it waits for its next try.
    pub(super) fn start(&mut self, config: &OutputConfig, primary: Option<&Encoder>) {
        let again = self.retry_at.is_some();

        match self.open(config, primary) {
            Ok(running) => {
                self.running = Some(running);
                self.retry_at = None;
                self.pause = FIRST_RETRY;
                if !self.reports_its_link() {
                    self.spec.status.running(self.destination());
                }
                if again {
                    log::info!("{} is on again", self.name());
                }
            }
            Err(error) => self.failed(format!("{error:#}")),
        }
    }

    fn failed(&mut self, error: String) {
        log::error!(
            "{} stopped: {error}. It opens again in {} s; the other outputs go on",
            self.name(),
            self.pause.as_secs()
        );
        self.spec.status.failed(self.destination(), error);
        self.retry_at = Some(Instant::now() + self.pause);
        self.pause = (self.pause * 2).min(LAST_RETRY);
    }

    fn encoding(&self, config: &OutputConfig) -> OutputConfig {
        let mut encoding = config.clone();
        encoding.extra_outputs.clear();
        encoding.recording = None;
        encoding.preview_url = None;
        if let Some(own) = &self.spec.encoding {
            own.apply(&mut encoding);
        }

        encoding
    }

    fn splice_control(&self, config: &OutputConfig) -> Option<SpliceControl> {
        self.splice.map(|role| match role {
            SpliceRole::Main => config.splice_control.clone(),
            SpliceRole::Copy => config.splice_control.rendition(),
        })
    }

    fn open(&self, config: &OutputConfig, primary: Option<&Encoder>) -> Result<Running> {
        let mut running = Running::default();
        let shared = self.spec.encoding.is_none();

        match &self.spec.target {
            ExtraTarget::Ndi { name } => running.ndi = Some(NdiSink::open(name, config)?),
            ExtraTarget::DeckLink { address } => {
                running.decklink = Some(DeckLinkSink::open(address, config)?);
            }
            ExtraTarget::Stream {
                url,
                muxer,
                protocol_options,
                muxer_options,
                metadata_options,
            } => {
                crate::validate_muxer_options(muxer, muxer_options).map_err(anyhow::Error::msg)?;
                crate::validate_output_metadata(metadata_options).map_err(anyhow::Error::msg)?;
                let mut encoding = self.encoding(config);
                encoding.protocol_options = protocol_options.clone();
                encoding.muxer_options = muxer_options.clone();
                encoding.metadata_options = metadata_options.clone();
                encoding.output_link = self.spec.status.clone();
                let destination = Destination::stream(
                    url,
                    &encoding,
                    muxer,
                    true,
                    self.name(),
                    self.splice_control(config).map(|control| (control, true)),
                )?;
                running.attach(destination, &encoding, config, primary, shared, None)?;
            }
            ExtraTarget::Hls {
                path,
                variants,
                subtitle,
                segment_seconds,
                list_size,
                muxer_options,
                metadata_options,
            } => {
                hls::validate_variants(variants)?;
                let keyframes = Some(hls_keyframe_interval(config.fps, *segment_seconds));
                let master = variants.len() > 1 || subtitle.is_some();
                let base_control = self.splice_control(config);
                let mut base = self.encoding(config);
                base.muxer_options = muxer_options.clone();
                base.metadata_options = metadata_options.clone();
                if let Some(control) = &base_control {
                    // The playlist tags and the segment cuts follow the
                    // control that announces the breaks in the base stream.
                    base.splice_control = control.clone();
                }
                let mut manifest = Vec::new();

                for (index, variant) in variants.iter().enumerate() {
                    let mut rendition = base.clone();
                    let on_main_encoder = index == 0 && shared;
                    // As on the main HLS output, one rendition keeps its own
                    // rate control; renditions of a master playlist use the
                    // bit rate they are listed with.
                    if index > 0 || (master && !on_main_encoder) {
                        configure_rendition(&mut rendition, variant);
                    }
                    let playlist = if master {
                        hls::resolved_variant_playlist_path(path, &variant.name)?
                    } else {
                        path.clone()
                    };
                    let control = if index == 0 {
                        base_control.clone()
                    } else {
                        base_control
                            .as_ref()
                            .map(|_| config.splice_control.rendition())
                    };
                    let label = if variants.len() > 1 {
                        format!("{} ({})", self.name(), variant.name)
                    } else {
                        self.name()
                    };
                    let destination = Destination::hls(
                        &playlist,
                        &rendition,
                        *segment_seconds,
                        *list_size,
                        subtitle.clone(),
                        None,
                        control.map(|control| (control, true)),
                        true,
                        label,
                    )?;
                    running.attach(
                        destination,
                        &rendition,
                        config,
                        primary,
                        on_main_encoder,
                        keyframes,
                    )?;
                    manifest.push((
                        variant.name.clone(),
                        rendition.width,
                        rendition.height,
                        variant.video_bitrate + variant.audio_bitrate,
                    ));
                }
                if master {
                    HlsPlaylist::write_master(path, &manifest, subtitle.as_ref())?;
                }
            }
        }

        Ok(running)
    }

    /// Stops it, and takes its destinations off the main output's encoder.
    fn stop(&mut self, primary: Option<&Encoder>) {
        if let Some(running) = self.running.take()
            && let Some(primary) = primary
        {
            primary.detach(&running.shared);
        }
    }

    /// Checks that it still runs, and opens it again when its pause is over.
    pub(super) fn poll(&mut self, config: &OutputConfig, primary: Option<&Encoder>) {
        if let Some(running) = self.running.as_mut() {
            if let Err(error) = running.check() {
                self.stop(primary);
                self.failed(error);
            }
        } else if self.retry_at.is_some_and(|at| Instant::now() >= at) {
            self.start(config, primary);
        }
    }

    /// Gives it a picture: its own encoders, NDI and the card.
    pub(super) fn push_video(&mut self, buffer: &gst::Buffer) {
        let dropped = self.running.as_mut().is_some_and(|running| {
            running.push(
                buffer,
                |encoder| &encoder.video,
                VIDEO_BACKLOG,
                |sink, buffer| sink.push_video(buffer),
            )
        });
        if dropped {
            self.warn_behind();
        }
    }

    /// Gives it sound, as [`Self::push_video`].
    pub(super) fn push_audio(&mut self, buffer: &gst::Buffer) {
        let dropped = self.running.as_mut().is_some_and(|running| {
            running.push(
                buffer,
                |encoder| &encoder.audio,
                AUDIO_BACKLOG,
                |sink, buffer| sink.push_audio(buffer),
            )
        });
        if dropped {
            self.warn_behind();
        }
    }

    fn warn_behind(&mut self) {
        let now = Instant::now();
        if self
            .behind_warned
            .is_none_or(|at| now.duration_since(at) >= BEHIND_WARNING)
        {
            self.behind_warned = Some(now);
            log::warn!(
                "{} falls behind real time and drops frames; the other outputs go on. Use a faster encoder preset, a lower resolution or the main output's encoding.",
                self.name()
            );
        }
    }

    /// Asks its own encoders for a key frame at `running_time`.
    pub(super) fn force_key_unit(&self, running_time: gst::ClockTime) {
        if let Some(running) = &self.running {
            for encoder in &running.encoders {
                encoder.force_key_unit(running_time);
            }
        }
    }

    /// Adds a subtitle cue to its own HLS renditions; those on the main
    /// output's encoder get it from there.
    pub(super) fn add_cue(&self, cue: &VttCue) {
        if let Some(running) = &self.running {
            for encoder in &running.encoders {
                encoder.add_cue(cue);
            }
        }
    }

    /// Ends it at the end of the playout. Its destinations on the main
    /// output's encoder end with that encoder.
    pub(super) fn finish(&mut self) {
        if let Some(mut running) = self.running.take() {
            for encoder in &mut running.encoders {
                if let Err(error) = encoder.finish() {
                    log::warn!("{} finalization: {error:#}", self.name());
                }
            }
            for result in [
                running.ndi.as_ref().map(NdiSink::finish),
                running.decklink.as_ref().map(DeckLinkSink::finish),
            ]
            .into_iter()
            .flatten()
            {
                if let Err(error) = result {
                    log::warn!("{} finalization: {error:#}", self.name());
                }
            }
        }
        self.spec.status.idle();
    }
}

/// An uncompressed output: NDI or a DeckLink card.
trait RawSink {
    fn push_video(&self, buffer: gst::Buffer) -> Result<()>;
    fn push_audio(&self, buffer: gst::Buffer) -> Result<()>;
}

impl RawSink for NdiSink {
    fn push_video(&self, buffer: gst::Buffer) -> Result<()> {
        NdiSink::push_video(self, buffer)
    }

    fn push_audio(&self, buffer: gst::Buffer) -> Result<()> {
        NdiSink::push_audio(self, buffer)
    }
}

impl RawSink for DeckLinkSink {
    fn push_video(&self, buffer: gst::Buffer) -> Result<()> {
        DeckLinkSink::push_video(self, buffer)
    }

    fn push_audio(&self, buffer: gst::Buffer) -> Result<()> {
        DeckLinkSink::push_audio(self, buffer)
    }
}

impl Running {
    fn attach(
        &mut self,
        destination: Arc<Destination>,
        encoding: &OutputConfig,
        program: &OutputConfig,
        primary: Option<&Encoder>,
        on_main_encoder: bool,
        keyframes: Option<u32>,
    ) -> Result<()> {
        if on_main_encoder {
            primary
                .context("the main output has no encoded stream to share")?
                .attach(destination.clone());
            self.shared.push(destination);
        } else {
            let encoder = Encoder::new(encoding, program.width, program.height, true, keyframes)?;
            encoder.attach(destination);
            self.encoders.push(encoder);
        }

        Ok(())
    }

    /// Gives `buffer` to the input `input` picks of each own encoder, and to
    /// the uncompressed outputs. True when an encoder was behind and skipped
    /// it.
    fn push(
        &mut self,
        buffer: &gst::Buffer,
        input: impl Fn(&Encoder) -> &gstreamer_app::AppSrc,
        limit: u64,
        raw: impl Fn(&dyn RawSink, gst::Buffer) -> Result<()>,
    ) -> bool {
        let mut dropped = false;

        for encoder in self.encoders.iter().filter(|encoder| !encoder.disabled) {
            match feed(input(encoder), buffer, limit, false, "extra output") {
                Ok(pushed) => dropped |= !pushed,
                Err(error) => {
                    self.failure.get_or_insert(format!("{error:#}"));
                }
            }
        }
        let sinks = [
            self.ndi.as_ref().map(|sink| sink as &dyn RawSink),
            self.decklink.as_ref().map(|sink| sink as &dyn RawSink),
        ];
        for sink in sinks.into_iter().flatten() {
            if let Err(error) = raw(sink, buffer.clone()) {
                self.failure.get_or_insert(format!("{error:#}"));
            }
        }

        dropped
    }

    /// Why it stopped, if it did.
    fn check(&mut self) -> Result<(), String> {
        if let Some(failure) = self.failure.take() {
            return Err(failure);
        }
        for destination in &self.shared {
            if let Some(failure) = destination.failure() {
                return Err(failure);
            }
        }
        for encoder in &mut self.encoders {
            encoder.poll().map_err(|error| format!("{error:#}"))?;
            let destinations = encoder
                .destinations
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let Some(failure) = destinations.iter().find_map(|d| d.failure()) {
                return Err(failure);
            }
        }
        if let Some(ndi) = &self.ndi {
            ndi.poll().map_err(|error| format!("{error:#}"))?;
        }
        if let Some(decklink) = &self.decklink {
            decklink.poll().map_err(|error| format!("{error:#}"))?;
        }

        Ok(())
    }
}
