//! A light copy of a live input for the web interface, to check a signal
//! before it airs. The input opens the way the air opens it, and the copy is
//! encoded small (H.264 and AAC in MPEG-TS) only while someone watches it.
//!
//! The air comes first. Before it opens a live, every preview closes, so a
//! source that takes one reader (an encoder that accepts one caller, a
//! capture card) is free for it. While the air holds a capture card or a UDP
//! or RIST port, a preview of that kind is refused: it would take the device
//! or the packets from the air.

use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    net::IpAddr,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use ::gstreamer as gst;
use anyhow::{Context, Result, anyhow, ensure};
use gst::prelude::*;
use gstreamer_app as gst_app;
use log::info;
use url::Url;

use crate::{
    frame::{AudioFrame, VideoFrame},
    input::gstreamer::{FrameEvent, Source},
    output::packed_video_buffer,
    preview_quality::{AUDIO_ENCODER, LightPreview, PipelineShutdown},
    utils::{config::OutputConfig, helper::is_network_url},
};

/// How long the air waits for the previews it closes.
const YIELD_WAIT: Duration = Duration::from_secs(3);

/// How far the copy may run ahead of the wall clock. A recorded source (HLS
/// on demand) is sent in real time rather than as fast as it decodes.
const AHEAD: Duration = Duration::from_millis(300);

/// How long one read of the input waits, so a stop is seen promptly.
const READ_STEP: Duration = Duration::from_millis(100);

const SAMPLE_RATE: u32 = 48_000;
const VIDEO: usize = 0;
const AUDIO: usize = 1;

/// The previews running and the exclusive inputs the air holds.
struct Registry {
    previews: Vec<Arc<Watcher>>,
    /// The kind of each capture card or listening port open on air.
    air: Vec<&'static str>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    previews: Vec::new(),
    air: Vec::new(),
});

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Watcher {
    stop: Arc<AtomicBool>,
    /// Set once the preview has closed its input.
    closed: AtomicBool,
    /// Set when the air asked it to close.
    yielded: AtomicBool,
}

/// The preview was refused: the air holds this capture card or port.
#[derive(Debug)]
pub struct InputOnAir(&'static str);

impl fmt::Display for InputOnAir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the air is using a {} input; only one reader can hold it",
            self.0
        )
    }
}

impl Error for InputOnAir {}

/// Why a preview ended without an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewEnd {
    /// The viewer left, or `stop` was set.
    Stopped,
    /// The air opened a live and needed the input.
    Yielded,
    /// The input ended.
    InputEnded,
}

/// The kind of input that one reader holds: a capture card, or a port this
/// server listens on (UDP or RTP unicast, RIST). `None` for the others,
/// which a media server or a multicast group serves to several readers.
fn exclusive_kind(path: &str) -> Option<&'static str> {
    let (scheme, _) = path.split_once("://")?;

    match scheme.to_ascii_lowercase().as_str() {
        "decklink" => Some("DeckLink"),
        "v4l2" => Some("V4L2"),
        "rist" => Some("RIST"),
        "udp" if !is_multicast(path) => Some("UDP"),
        "rtp" if !is_multicast(path) => Some("RTP"),
        _ => None,
    }
}

fn is_multicast(path: &str) -> bool {
    Url::parse(path)
        .ok()
        .and_then(|url| {
            url.host_str()
                .map(|host| host.trim_matches(['[', ']']).to_owned())
        })
        .and_then(|host| host.parse::<IpAddr>().ok())
        .is_some_and(|address| address.is_multicast())
}

/// Held by the air with each live input it opens.
pub(crate) struct AirInput {
    kind: Option<&'static str>,
}

impl AirInput {
    /// Close every preview so the air has the source to itself, and keep
    /// inputs of an exclusive kind from being previewed while it is open.
    /// `None` for a file, which the air shares with anyone.
    pub(crate) fn claim(path: &str) -> Option<Self> {
        if !is_network_url(path) {
            return None;
        }

        let kind = exclusive_kind(path);
        let watchers = {
            let mut registry = registry();

            if let Some(kind) = kind {
                registry.air.push(kind);
            }

            registry.previews.clone()
        };

        for watcher in &watchers {
            watcher.yielded.store(true, Ordering::Release);
            watcher.stop.store(true, Ordering::Release);
        }

        let deadline = Instant::now() + YIELD_WAIT;

        while watchers
            .iter()
            .any(|watcher| !watcher.closed.load(Ordering::Acquire))
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(20));
        }

        if !watchers.is_empty() {
            info!(
                "Closed {} live preview(s) before a live input opens on air",
                watchers.len()
            );
        }

        Some(Self { kind })
    }
}

impl Drop for AirInput {
    fn drop(&mut self) {
        let Some(kind) = self.kind else {
            return;
        };
        let mut registry = registry();

        if let Some(index) = registry.air.iter().position(|held| *held == kind) {
            registry.air.swap_remove(index);
        }
    }
}

/// A running preview, listed so that the air can close it.
struct Registration(Arc<Watcher>);

impl Registration {
    fn new(path: &str, stop: Arc<AtomicBool>) -> Result<Self> {
        let watcher = Arc::new(Watcher {
            stop,
            closed: AtomicBool::new(false),
            yielded: AtomicBool::new(false),
        });
        let mut registry = registry();

        if let Some(kind) = exclusive_kind(path)
            && registry.air.contains(&kind)
        {
            return Err(InputOnAir(kind).into());
        }

        registry.previews.push(Arc::clone(&watcher));

        Ok(Self(watcher))
    }

    fn yielded(&self) -> bool {
        self.0.yielded.load(Ordering::Acquire)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        registry()
            .previews
            .retain(|watcher| !Arc::ptr_eq(watcher, &self.0));
        self.0.closed.store(true, Ordering::Release);
    }
}

/// Send a light copy of the live input at `path` to `deliver` until `stop`
/// is set, `deliver` returns `false`, the air needs the input or the input
/// ends. Each delivery is whole MPEG-TS packets.
pub fn preview_live_input<F>(
    path: &str,
    mut deliver: F,
    settings: LightPreview,
    stop: Arc<AtomicBool>,
) -> Result<PreviewEnd>
where
    F: FnMut(Vec<u8>) -> bool,
{
    settings.check()?;
    crate::gstreamer::init()?;

    // Declared before the input so that it is dropped after it: the air
    // waits for `closed`, which must mean the device or port is free.
    let registration = Registration::new(path, Arc::clone(&stop))?;
    let config = OutputConfig::new(settings.width, settings.height, settings.fps, SAMPLE_RATE);
    let opened = Source::open_with_options_and_cancel(
        path,
        &config,
        &BTreeMap::new(),
        &BTreeMap::new(),
        Arc::clone(&stop),
    );
    let ended = || {
        if registration.yielded() {
            PreviewEnd::Yielded
        } else {
            PreviewEnd::Stopped
        }
    };

    let mut source = match opened {
        Ok(source) => source,
        Err(_) if stop.load(Ordering::Acquire) => return Ok(ended()),
        Err(error) => return Err(error.context("opening the live input")),
    };

    source.start(None)?;

    let info = source.info();

    ensure!(
        info.has_video || info.has_audio,
        "the live input has no audio or video"
    );

    let mut encoder = Encoder::new(&settings, info.has_video, info.has_audio)?;
    let mut timeline = Timeline::default();

    while !stop.load(Ordering::Acquire) {
        let event = match source.next(READ_STEP) {
            Ok(event) => event,
            Err(_) if stop.load(Ordering::Acquire) => break,
            Err(error) => return Err(error.context("reading the live input")),
        };

        match event {
            Some(FrameEvent::Video(frame)) => {
                let length = 1_000_000_000 / u64::from(settings.fps);
                let stamp = frame
                    .pts()
                    .map(|pts| nanoseconds(pts, u64::from(settings.fps)));

                if let Some(at) = timeline.place(VIDEO, stamp, length) {
                    timeline.pace(at, &stop);
                    encoder.push_video(&frame, at, length)?;
                }
            }
            Some(FrameEvent::Audio(frame)) => {
                let length = frame.samples() as u64 * 1_000_000_000 / u64::from(SAMPLE_RATE);
                let stamp = frame
                    .pts()
                    .map(|pts| nanoseconds(pts, u64::from(SAMPLE_RATE)));

                if let Some(at) = timeline.place(AUDIO, stamp, length) {
                    timeline.pace(at, &stop);
                    encoder.push_audio(&frame, at, length)?;
                }
            }
            None if source.is_eos() => return Ok(PreviewEnd::InputEnded),
            None => {}
        }

        encoder.check_bus()?;

        while let Some(bytes) = encoder.pull()? {
            if !deliver(bytes) {
                stop.store(true, Ordering::Release);
                break;
            }
        }
    }

    Ok(ended())
}

/// A frame time, counted in units of `1 / rate` second, in nanoseconds.
fn nanoseconds(pts: i64, rate: u64) -> u64 {
    (u128::from(pts.max(0).unsigned_abs()) * 1_000_000_000 / u128::from(rate)) as u64
}

/// Puts both tracks on one timeline that starts at the first frame, never
/// lets a track go back, and holds a source that decodes faster than real
/// time to the wall clock.
#[derive(Default)]
struct Timeline {
    origin: Option<u64>,
    started: Option<Instant>,
    /// Where each track's next buffer may start.
    next: [u64; 2],
}

impl Timeline {
    /// The buffer's time on the copy's timeline, or `None` for one from
    /// before the first frame of the other track.
    fn place(&mut self, track: usize, stamp: Option<u64>, length: u64) -> Option<u64> {
        let at = match stamp {
            Some(stamp) => {
                let origin = *self.origin.get_or_insert(stamp);

                stamp.checked_sub(origin)?
            }
            None => self.next[track],
        };
        let at = at.max(self.next[track]);

        self.next[track] = at + length;

        Some(at)
    }

    fn pace(&mut self, at: u64, stop: &AtomicBool) {
        let started = *self.started.get_or_insert_with(Instant::now);
        let due = Duration::from_nanos(at);

        while !stop.load(Ordering::Acquire) {
            let ahead = due.saturating_sub(started.elapsed());

            if ahead <= AHEAD {
                break;
            }

            thread::sleep((ahead - AHEAD).min(READ_STEP));
        }
    }
}

/// Raw pictures and sound in, the light copy's MPEG-TS out.
struct Encoder {
    _shutdown: PipelineShutdown,
    pipeline: gst::Pipeline,
    video: Option<gst_app::AppSrc>,
    audio: Option<gst_app::AppSrc>,
    out: gst_app::AppSink,
    gate: ProgramGate,
}

impl Encoder {
    fn new(settings: &LightPreview, video: bool, audio: bool) -> Result<Self> {
        let tracks = usize::from(video) + usize::from(audio);
        let mut description =
            String::from("mpegtsmux name=mux alignment=7 ! appsink name=out sync=false");

        if video {
            description.push_str(&format!(
                " appsrc name=video is-live=true format=time \
                 caps=\"video/x-raw,format=I420,width={},height={},framerate={}/1,pixel-aspect-ratio=1/1\" ! \
                 queue ! {} ! mux.",
                settings.width,
                settings.height,
                settings.fps,
                settings.video_encoder()
            ));
        }

        if audio {
            description.push_str(&format!(
                " appsrc name=audio is-live=true format=time \
                 caps=\"audio/x-raw,format=F32LE,layout=interleaved,channels=2,rate={SAMPLE_RATE}\" ! \
                 queue ! audioconvert ! {AUDIO_ENCODER} ! mux."
            ));
        }

        let pipeline = gst::parse::launch(&description)?
            .downcast::<gst::Pipeline>()
            .map_err(|_| anyhow!("the live preview is not a pipeline"))?;
        let shutdown = PipelineShutdown(pipeline.clone());
        let source = |name: &str| -> Result<Option<gst_app::AppSrc>> {
            pipeline
                .by_name(name)
                .map(|element| {
                    element
                        .downcast::<gst_app::AppSrc>()
                        .map_err(|_| anyhow!("the live preview's {name} input has the wrong type"))
                })
                .transpose()
        };
        let video = source("video")?;
        let audio = source("audio")?;
        let out = pipeline
            .by_name("out")
            .context("the live preview has no output")?
            .downcast::<gst_app::AppSink>()
            .map_err(|_| anyhow!("the live preview's output has the wrong type"))?;
        pipeline.set_state(gst::State::Playing)?;

        Ok(Self {
            _shutdown: shutdown,
            pipeline,
            video,
            audio,
            out,
            gate: ProgramGate::new(tracks),
        })
    }

    fn push_video(&self, frame: &VideoFrame, at: u64, length: u64) -> Result<()> {
        let Some(input) = &self.video else {
            return Ok(());
        };
        let mut buffer = packed_video_buffer(frame)?;
        let writable = buffer.get_mut().context("the picture buffer is shared")?;

        writable.set_pts(gst::ClockTime::from_nseconds(at));
        writable.set_duration(gst::ClockTime::from_nseconds(length));
        input
            .push_buffer(buffer)
            .map_err(|flow| anyhow!("the live preview refused a picture: {flow:?}"))?;

        Ok(())
    }

    fn push_audio(&self, frame: &AudioFrame, at: u64, length: u64) -> Result<()> {
        let Some(input) = &self.audio else {
            return Ok(());
        };
        let mut bytes = Vec::with_capacity(frame.samples() * 8);

        for index in 0..frame.samples() {
            for channel in 0..2 {
                let sample = frame.plane(channel)[index];

                bytes.extend_from_slice(
                    &if sample.is_finite() { sample } else { 0.0 }.to_le_bytes(),
                );
            }
        }

        let mut buffer = gst::Buffer::from_mut_slice(bytes);
        let writable = buffer.get_mut().context("the sound buffer is shared")?;

        writable.set_pts(gst::ClockTime::from_nseconds(at));
        writable.set_duration(gst::ClockTime::from_nseconds(length));
        input
            .push_buffer(buffer)
            .map_err(|flow| anyhow!("the live preview refused sound: {flow:?}"))?;

        Ok(())
    }

    /// The next encoded bytes, if any are ready.
    fn pull(&mut self) -> Result<Option<Vec<u8>>> {
        while let Some(sample) = self.out.try_pull_sample(gst::ClockTime::ZERO) {
            let buffer = sample
                .buffer()
                .context("the live preview output has no buffer")?;
            let map = buffer.map_readable()?;

            if let Some(bytes) = self.gate.pass(map.as_slice()) {
                return Ok(Some(bytes));
            }
        }

        Ok(None)
    }

    fn check_bus(&self) -> Result<()> {
        let bus = self.pipeline.bus().context("the live preview has no bus")?;

        for message in bus.iter() {
            if let gst::MessageView::Error(error) = message.view() {
                return Err(anyhow!(
                    "encoding the live preview failed: {} ({:?})",
                    error.error(),
                    error.debug()
                ));
            }
        }

        Ok(())
    }
}

const TS_PACKET: usize = 188;

/// Holds the copy back until the muxer's program table lists every track.
///
/// The muxer starts with the first track it has and adds the other to its
/// table when that one arrives. A browser player sets up its tracks from the
/// first table it reads and cannot add one later, so the copy starts at the
/// first complete table, after the latest program association table.
struct ProgramGate {
    tracks: usize,
    open: bool,
    association: Option<[u8; TS_PACKET]>,
    table_pid: Option<u16>,
}

impl ProgramGate {
    fn new(tracks: usize) -> Self {
        Self {
            tracks,
            open: false,
            association: None,
            table_pid: None,
        }
    }

    fn pass(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        if self.open {
            return Some(bytes.to_vec());
        }

        for (index, packet) in bytes.as_chunks::<TS_PACKET>().0.iter().enumerate() {
            let Some((pid, section)) = psi_section(packet) else {
                continue;
            };

            if pid == 0 && section.first() == Some(&0x00) {
                self.table_pid = first_program_table(section);
                self.association = Some(*packet);
            } else if Some(pid) == self.table_pid
                && section.first() == Some(&0x02)
                && table_streams(section) >= self.tracks
                && let Some(association) = self.association
            {
                self.open = true;

                let mut sent = association.to_vec();

                sent.extend_from_slice(&bytes[index * TS_PACKET..]);

                return Some(sent);
            }
        }

        None
    }
}

/// The PID of a packet that starts a table section, and the section.
fn psi_section(packet: &[u8; TS_PACKET]) -> Option<(u16, &[u8])> {
    let starts = packet[1] & 0x40 != 0;
    let adaptation = (packet[3] >> 4) & 0x03;

    if packet[0] != 0x47 || !starts || adaptation & 0x01 == 0 {
        return None;
    }

    let pid = (u16::from(packet[1] & 0x1f) << 8) | u16::from(packet[2]);
    let payload = if adaptation & 0x02 != 0 {
        4 + 1 + usize::from(packet[4])
    } else {
        4
    };
    let pointer = usize::from(*packet.get(payload)?);

    Some((pid, packet.get(payload + 1 + pointer..)?))
}

/// The bytes of a section after its header, up to its checksum.
fn section_body(section: &[u8], header: usize) -> &[u8] {
    let length = section.get(1..3).map_or(0, |bytes| {
        (usize::from(bytes[0] & 0x0f) << 8) | usize::from(bytes[1])
    });
    let end = (3 + length).saturating_sub(4).min(section.len());

    section.get(header..end).unwrap_or_default()
}

/// The PID of the first program's table, from the program association table.
fn first_program_table(association: &[u8]) -> Option<u16> {
    section_body(association, 8)
        .as_chunks::<4>()
        .0
        .iter()
        .find_map(|entry| {
            let program = (u16::from(entry[0]) << 8) | u16::from(entry[1]);

            (program != 0).then(|| (u16::from(entry[2] & 0x1f) << 8) | u16::from(entry[3]))
        })
}

/// How many elementary streams a program table lists.
fn table_streams(table: &[u8]) -> usize {
    let info = table.get(10..12).map_or(0, |bytes| {
        (usize::from(bytes[0] & 0x0f) << 8) | usize::from(bytes[1])
    });
    let streams = section_body(table, 12);
    let mut at = info;
    let mut count = 0;

    while let Some(entry) = streams.get(at..at + 5) {
        count += 1;
        at += 5 + ((usize::from(entry[3] & 0x0f) << 8) | usize::from(entry[4]));
    }

    count
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn fixture() -> String {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests_assets/storage/media_mix/av_sync.mp4")
            .to_string_lossy()
            .into_owned()
    }

    /// How many elementary streams the first program table (PMT) lists.
    fn first_program_streams(bytes: &[u8]) -> Option<usize> {
        let mut table_pid = None;

        for packet in bytes.as_chunks::<TS_PACKET>().0 {
            let Some((pid, section)) = psi_section(packet) else {
                continue;
            };

            if pid == 0 {
                table_pid = first_program_table(section);
            } else if Some(pid) == table_pid {
                return Some(table_streams(section));
            }
        }

        None
    }

    fn packet(pid: u16, section: &[u8]) -> [u8; TS_PACKET] {
        let mut packet = [0xff; TS_PACKET];

        packet[..5].copy_from_slice(&[0x47, 0x40 | (pid >> 8) as u8, pid as u8, 0x10, 0x00]);
        packet[5..5 + section.len()].copy_from_slice(section);

        packet
    }

    /// A program table with one entry per stream type, and a dummy checksum.
    fn table(streams: &[u8]) -> Vec<u8> {
        let length = 9 + 5 * streams.len() + 4;
        let mut section = vec![
            0x02,
            0xb0,
            length as u8,
            0,
            1,
            0xc1,
            0,
            0,
            0xe1,
            0x00,
            0xf0,
            0,
        ];

        for (index, kind) in streams.iter().enumerate() {
            section.extend_from_slice(&[*kind, 0xe1, index as u8, 0xf0, 0]);
        }

        section.extend_from_slice(&[0; 4]);

        section
    }

    #[test]
    fn the_copy_starts_at_a_program_table_with_every_track() {
        // Program 1, its table on PID 0x1000.
        let association = packet(
            0,
            &[
                0x00, 0xb0, 13, 0, 1, 0xc1, 0, 0, 0, 1, 0xf0, 0x00, 0, 0, 0, 0,
            ],
        );
        let sound_only = packet(0x1000, &table(&[0x0f]));
        let both = packet(0x1000, &table(&[0x1b, 0x0f]));
        let media = [0x47, 0x01, 0x00, 0x10]
            .into_iter()
            .chain([0; 184])
            .collect::<Vec<_>>();
        let mut gate = ProgramGate::new(2);

        assert_eq!(table_streams(psi_section(&both).unwrap().1), 2);
        assert_eq!(gate.pass(&[association, sound_only].concat()), None);
        assert_eq!(gate.pass(&media), None);

        let first = gate
            .pass(&[both.as_slice(), &media].concat())
            .expect("both tracks");

        assert_eq!(first, [association.as_slice(), &both, &media].concat());
        assert_eq!(gate.pass(&media), Some(media.clone()));
    }

    #[test]
    fn knows_the_inputs_one_reader_holds() {
        assert_eq!(
            exclusive_kind("decklink://1?mode=1080i50"),
            Some("DeckLink")
        );
        assert_eq!(exclusive_kind("v4l2:///dev/video0"), Some("V4L2"));
        assert_eq!(exclusive_kind("udp://0.0.0.0:5000"), Some("UDP"));
        assert_eq!(exclusive_kind("UDP://:5000"), Some("UDP"));
        assert_eq!(exclusive_kind("rist://0.0.0.0:6000"), Some("RIST"));
        assert_eq!(exclusive_kind("udp://239.1.1.1:5000"), None);
        assert_eq!(exclusive_kind("udp://@239.1.1.1:5000"), None);
        assert_eq!(exclusive_kind("udp://[ff02::1]:5000"), None);
        assert_eq!(
            exclusive_kind("srt://media.example:8890?streamid=read:live"),
            None
        );
        assert_eq!(exclusive_kind("rtmp://media.example/live/game"), None);
        assert_eq!(exclusive_kind("ndi://STUDIO (Camera 1)"), None);
        assert_eq!(exclusive_kind("/media/clip.mp4"), None);
    }

    #[test]
    fn timeline_starts_at_the_first_frame_and_never_goes_back() {
        let mut timeline = Timeline::default();

        assert_eq!(timeline.place(AUDIO, Some(1_000), 40), Some(0));
        // A picture from before the sound began is left out.
        assert_eq!(timeline.place(VIDEO, Some(960), 40), None);
        assert_eq!(timeline.place(VIDEO, Some(1_000), 40), Some(0));
        assert_eq!(timeline.place(VIDEO, Some(1_040), 40), Some(40));
        // A stamp that goes back follows on from the last picture.
        assert_eq!(timeline.place(VIDEO, Some(1_010), 40), Some(80));
        assert_eq!(timeline.place(AUDIO, None, 40), Some(40));
    }

    /// One test, so that the shared registry sees one preview at a time.
    #[test]
    fn a_preview_streams_the_light_copy_and_gives_way_to_the_air() {
        // A file plays as a live input would, in real time. Another test's
        // playout may open a live meanwhile and close the preview: try again.
        let mut attempts = 0;
        let (end, bytes, took) = loop {
            let bytes = Arc::new(Mutex::new(Vec::<u8>::new()));
            let sink = Arc::clone(&bytes);
            let started = Instant::now();
            let end = preview_live_input(
                &fixture(),
                move |chunk| {
                    let mut bytes = sink.lock().unwrap();
                    bytes.extend_from_slice(&chunk);

                    bytes.len() < 60_000
                },
                LightPreview::default(),
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap_or_else(|error| panic!("{error:#}"));

            attempts += 1;

            if end != PreviewEnd::Yielded || attempts == 3 {
                break (end, bytes.lock().unwrap().clone(), started.elapsed());
            }
        };

        assert_eq!(end, PreviewEnd::Stopped, "the viewer had enough");
        assert!(bytes.len() >= 60_000, "only {} bytes", bytes.len());
        assert_eq!(bytes[0], 0x47, "not MPEG-TS");
        assert_eq!(bytes.len() % 188, 0, "not whole MPEG-TS packets");
        assert_eq!(
            first_program_streams(&bytes),
            Some(2),
            "the first program table must list the picture and the sound"
        );
        // About 0.6 Mb/s: 60 kB is most of a second of the copy.
        assert!(
            took > Duration::from_millis(300),
            "the copy was not paced to real time"
        );

        // The air takes a live: the preview closes before the air opens it.
        let stop = Arc::new(AtomicBool::new(false));
        let preview = thread::spawn({
            let stop = Arc::clone(&stop);
            move || preview_live_input(&fixture(), |_| true, LightPreview::default(), stop)
        });
        let deadline = Instant::now() + Duration::from_secs(10);

        while registry().previews.is_empty() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }

        let air = AirInput::claim("udp://0.0.0.0:5000").expect("a live input is held");

        assert!(registry().previews.is_empty(), "the preview is still open");
        assert_eq!(
            preview
                .join()
                .unwrap()
                .unwrap_or_else(|error| panic!("{error:#}")),
            PreviewEnd::Yielded
        );

        // While the air holds the port, a preview of it is refused.
        let refused = preview_live_input(
            "udp://0.0.0.0:5000",
            |_| true,
            LightPreview::default(),
            stop,
        )
        .expect_err("the air holds the port");

        assert!(
            refused.downcast_ref::<InputOnAir>().is_some(),
            "{refused:#}"
        );
        drop(air);
    }
}
