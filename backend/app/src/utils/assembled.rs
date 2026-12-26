//! Assembled programs: one `.program` file in the storage holds a programme's
//! blocks in order and the commercial breaks between them, under the title
//! the operator chose.
//!
//! ```json
//! {
//!   "title": "Jornal da Noite — ep. 12",
//!   "segments": [
//!     { "kind": "block", "source": "Recebidos/jornal/b1.mp4", "in": 0.0, "out": 1320.5 },
//!     { "kind": "break", "clips": [{ "source": "Comerciais/a.mp4", "in": 0.0, "out": 30.0 }] },
//!     { "kind": "block", "source": "Recebidos/jornal/b2.mp4", "in": 0.0, "out": 1104.0 }
//!   ]
//! }
//! ```
//!
//! Playlists and scheduled events point to the file, so a change to it
//! applies to every airing still to come: the playout expands it into its
//! clips when it plays, and playlists read back with its current length and
//! title. The guide shows it as one programme; the as-run log lists every
//! clip. Break clips come from a commercials folder, so they play and are
//! signalled (SCTE-35) like any commercial.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    file::norm_abs_path,
    player::utils::Media,
    utils::{commercial::CommercialFolders, errors::ServiceError},
};

pub const PROGRAM_EXTENSION: &str = "program";
/// A program file is a short list; anything larger is not one.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_CLIPS: usize = 500;
const MAX_TITLE_CHARS: usize = 200;
/// Longest program: a whole broadcast day.
const MAX_SECONDS: f64 = 24.0 * 3600.0;

/// A clip of a program, with the part that airs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgramClip {
    /// Relative to the storage.
    pub source: String,
    #[serde(rename = "in", default)]
    pub seek: f64,
    #[serde(default)]
    pub out: f64,
    /// Length of the whole file, so the part that airs follows a trim made
    /// in Storage after the program was saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<f64>,
}

impl ProgramClip {
    pub fn length(&self) -> f64 {
        (self.out - self.seek).max(0.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Segment {
    /// A part of the programme itself.
    Block {
        #[serde(flatten)]
        clip: ProgramClip,
    },
    /// Commercials between blocks.
    Break { clips: Vec<ProgramClip> },
    /// A live of the storage (its `.live` file) for `out` seconds, read at
    /// its current address when it airs.
    Live {
        #[serde(flatten)]
        clip: ProgramClip,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgramFile {
    pub title: String,
    pub segments: Vec<Segment>,
}

impl ProgramFile {
    /// Every clip in airing order, and whether it is a commercial.
    pub fn clips(&self) -> Vec<(&ProgramClip, bool)> {
        self.segments
            .iter()
            .flat_map(|segment| match segment {
                Segment::Block { clip } | Segment::Live { clip } => vec![(clip, false)],
                Segment::Break { clips } => clips.iter().map(|clip| (clip, true)).collect(),
            })
            .collect()
    }

    /// The files of its blocks: the programme itself, without its breaks.
    pub fn block_files(&self, storage: &Path) -> Vec<PathBuf> {
        self.segments
            .iter()
            .filter_map(|segment| match segment {
                Segment::Block { clip } => Some(absolute(storage, &clip.source)),
                Segment::Break { .. } | Segment::Live { .. } => None,
            })
            .collect()
    }

    /// How long it airs, breaks included.
    pub fn duration(&self) -> f64 {
        self.clips().iter().map(|(clip, _)| clip.length()).sum()
    }

    /// Takes each clip's trim as it is now in Storage. Clips of programs
    /// saved before their file length was kept stay as saved.
    fn follow_trims(&mut self, storage: &Path) {
        for segment in &mut self.segments {
            let clips: Vec<&mut ProgramClip> = match segment {
                Segment::Block { clip } => vec![clip],
                Segment::Break { clips } => clips.iter_mut().collect(),
                Segment::Live { .. } => vec![],
            };
            for clip in clips {
                let Some(file) = clip.file else { continue };
                let (seek, length) =
                    crate::utils::logo_marks::read_marks_sync(&absolute(storage, &clip.source))
                        .trimmed(file);
                clip.seek = seek;
                clip.out = seek + length;
            }
        }
    }
}

/// Whether a playlist or event source names a program file.
pub fn is_program(source: &str) -> bool {
    Path::new(source)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(PROGRAM_EXTENSION))
}

fn parse(contents: &str) -> Result<ProgramFile, String> {
    serde_json::from_str(contents).map_err(|error| format!("not a program file: {error}"))
}

/// Reads a program file; used while a playlist is prepared for airing.
pub fn read_program_sync(path: &Path) -> Result<ProgramFile, String> {
    let size = std::fs::metadata(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(format!(
            "{} is too large for a program file",
            path.display()
        ));
    }
    let contents = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    parse(&contents)
}

/// A program as it airs now: its file, with each clip's current trim.
pub fn read_current_program_sync(storage: &Path, path: &Path) -> Result<ProgramFile, String> {
    let mut program = read_program_sync(path)?;
    program.follow_trims(storage);
    Ok(program)
}

/// [`read_current_program_sync`] off the async workers.
pub async fn read_current_program(
    storage: &Path,
    path: &Path,
) -> Result<ProgramFile, ServiceError> {
    let storage = storage.to_path_buf();
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || read_current_program_sync(&storage, &path))
        .await
        .map_err(|error| ServiceError::Conflict(error.to_string()))?
        .map_err(ServiceError::BadRequest)
}

pub async fn read_program(path: &Path) -> Result<ProgramFile, ServiceError> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || read_program_sync(&path))
        .await
        .map_err(|error| ServiceError::Conflict(error.to_string()))?
        .map_err(ServiceError::BadRequest)
}

fn absolute(storage: &Path, source: &str) -> PathBuf {
    let path = Path::new(source);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        storage.join(path)
    }
}

/// Replaces the playlist entries that name a program file with its clips:
/// the blocks under the program's title, the break clips as commercials.
/// An entry whose file cannot be read stays, so its slot keeps its length
/// and fails over like any unreadable clip.
pub fn expand_playlist(storage: &Path, entries: Vec<Media>) -> Vec<Media> {
    let mut expanded = Vec::with_capacity(entries.len());

    for entry in entries {
        if !is_program(&entry.source) {
            expanded.push(entry);
            continue;
        }
        let program = match read_current_program_sync(storage, &absolute(storage, &entry.source)) {
            Ok(program) => program,
            Err(error) => {
                log::error!("Program {} cannot be aired: {error}", entry.source);
                expanded.push(entry);
                continue;
            }
        };
        for (clip, commercial) in program.clips() {
            let mut media = entry.clone();
            media.source = clip.source.clone();
            media.audio = String::new();
            // Each clip keeps its own marks from the storage.
            media.marks = None;
            media.probe = None;
            media.probe_audio = None;
            media.seek = clip.seek;
            media.out = clip.out;
            media.duration = clip.out;
            media.ad = commercial;
            media.title = (!commercial).then(|| program.title.clone());
            expanded.push(media);
        }
    }

    expanded
}

/// Gives playlist entries that name a program file its current length and
/// title, so an edit shows in the playlist editor and the guide.
pub fn refresh_entries(storage: &Path, entries: &mut [Media]) {
    for entry in entries.iter_mut().filter(|entry| is_program(&entry.source)) {
        match read_current_program_sync(storage, &absolute(storage, &entry.source)) {
            Ok(program) => {
                let length = program.duration();
                entry.seek = 0.0;
                entry.out = length;
                entry.duration = length;
                entry.title = Some(program.title);
                entry.ad = false;
            }
            Err(error) => log::warn!("Program {}: {error}", entry.source),
        }
    }
}

/// The clips a scheduled event plays: its sources, with each program file
/// replaced by its clips (relative to the storage).
pub async fn expand_sources(storage: &Path, sources: &[String]) -> Vec<String> {
    expand_sources_with_lengths(storage, sources)
        .await
        .into_iter()
        .map(|(source, _)| source)
        .collect()
}

/// [`expand_sources`], with how long each live of a program airs (a clip's
/// length comes from the clip itself).
pub async fn expand_sources_with_lengths(
    storage: &Path,
    sources: &[String],
) -> Vec<(String, Option<f64>)> {
    let mut expanded = Vec::with_capacity(sources.len());

    for source in sources {
        if !is_program(source) {
            expanded.push((source.clone(), None));
            continue;
        }
        match read_current_program(storage, &absolute(storage, source)).await {
            Ok(program) => expanded.extend(program.segments.iter().flat_map(|segment| {
                match segment {
                    Segment::Block { clip } => vec![(clip.source.clone(), None)],
                    Segment::Live { clip } => vec![(clip.source.clone(), Some(clip.length()))],
                    Segment::Break { clips } => clips
                        .iter()
                        .map(|clip| (clip.source.clone(), None))
                        .collect(),
                }
            })),
            Err(error) => log::error!("Scheduled program {source} cannot be aired: {error:?}"),
        }
    }

    expanded
}

/// A program as the editor sends it: the clips by path; their lengths are
/// read here.
#[derive(Debug, Clone, Deserialize)]
pub struct ProgramInput {
    pub title: String,
    pub segments: Vec<SegmentInput>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SegmentInput {
    Block {
        source: String,
    },
    Break {
        clips: Vec<String>,
    },
    /// A live's `.live` file and how many seconds it airs.
    Live {
        source: String,
        duration: f64,
    },
}

fn bad(message: impl Into<String>) -> ServiceError {
    ServiceError::BadRequest(message.into())
}

/// Checks a program and reads the part of each clip that airs (its saved
/// trim): every clip is a media file of the storage, breaks hold only
/// commercials, and it has at least one block.
pub async fn prepare_program(
    storage: &Path,
    input: ProgramInput,
) -> Result<ProgramFile, ServiceError> {
    let title = input.title.trim().to_string();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(bad(format!(
            "a program needs a title of 1 to {MAX_TITLE_CHARS} characters"
        )));
    }
    if !input.segments.iter().any(|segment| {
        matches!(
            segment,
            SegmentInput::Block { .. } | SegmentInput::Live { .. }
        )
    }) {
        return Err(bad("a program needs at least one block or live"));
    }
    let clip_count: usize = input
        .segments
        .iter()
        .map(|segment| match segment {
            SegmentInput::Block { .. } | SegmentInput::Live { .. } => 1,
            SegmentInput::Break { clips } => clips.len(),
        })
        .sum();
    if clip_count > MAX_CLIPS {
        return Err(bad(format!("a program holds at most {MAX_CLIPS} clips")));
    }

    let mut commercials = CommercialFolders::new(storage);
    let mut segments = Vec::with_capacity(input.segments.len());

    for segment in input.segments {
        match segment {
            SegmentInput::Block { source } => {
                let clip = read_clip(storage, &source).await?;
                if commercials.contains(&clip.source) {
                    return Err(bad(format!(
                        "'{source}' is a commercial; put it in a break"
                    )));
                }
                segments.push(Segment::Block { clip });
            }
            SegmentInput::Break { clips } => {
                if clips.is_empty() {
                    return Err(bad("a break needs at least one commercial"));
                }
                let mut read = Vec::with_capacity(clips.len());
                for source in clips {
                    let clip = read_clip(storage, &source).await?;
                    if !commercials.contains(&clip.source) {
                        return Err(bad(format!(
                            "'{source}' is not in a commercials folder; breaks hold commercials"
                        )));
                    }
                    read.push(clip);
                }
                segments.push(Segment::Break { clips: read });
            }
            SegmentInput::Live { source, duration } => {
                if !duration.is_finite() || !(1.0..=MAX_SECONDS).contains(&duration) {
                    return Err(bad(format!(
                        "the live '{source}' needs a length of 1 s to 24 h"
                    )));
                }
                let (path, _, relative) = norm_abs_path(storage, &source)?;
                if !crate::utils::schedule::live::is_live_file(&relative) || !path.is_file() {
                    return Err(bad(format!("'{source}' is not a live of the storage")));
                }
                crate::utils::schedule::live::read_live_url(&path).await?;
                segments.push(Segment::Live {
                    clip: ProgramClip {
                        source: relative,
                        seek: 0.0,
                        out: duration,
                        file: None,
                    },
                });
            }
        }
    }

    let program = ProgramFile { title, segments };
    if program.duration() > MAX_SECONDS {
        return Err(bad("a program can run 24 hours at most"));
    }
    Ok(program)
}

async fn read_clip(storage: &Path, source: &str) -> Result<ProgramClip, ServiceError> {
    let (path, _, relative) = norm_abs_path(storage, source)?;
    if is_program(&relative) || relative.to_lowercase().ends_with(".live") {
        return Err(bad(format!("'{source}' cannot be part of a program")));
    }
    if !path.is_file() {
        return Err(bad(format!("'{source}' is not a file in the storage")));
    }
    let file = crate::utils::schedule::clip_duration(&path)
        .await
        .ok_or_else(|| bad(format!("cannot read the length of '{relative}'")))?;
    let (seek, length) = crate::utils::logo_marks::read_marks(&path)
        .await
        .trimmed(file);
    Ok(ProgramClip {
        source: relative,
        seek,
        out: seek + length,
        file: Some(file),
    })
}

/// Saves a program file at `path` (relative to the storage, ending in
/// `.program`) after checking it, replacing an older version.
pub async fn save_program(
    storage: &Path,
    path: &str,
    input: ProgramInput,
) -> Result<ProgramFile, ServiceError> {
    if !is_program(path) {
        return Err(bad(format!(
            "a program file name ends in .{PROGRAM_EXTENSION}"
        )));
    }
    let (target, _, _) = norm_abs_path(storage, path)?;
    let folder = target
        .parent()
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| bad("the program's folder does not exist"))?;
    let program = prepare_program(storage, input).await?;
    let json = serde_json::to_string_pretty(&program)
        .map_err(|error| ServiceError::Conflict(error.to_string()))?;
    // Written beside it and renamed, so a playout never reads half a file.
    let temporary = folder.join(format!(
        ".{}.tmp",
        target
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default()
    ));
    tokio::fs::write(&temporary, json).await?;
    tokio::fs::rename(&temporary, &target).await?;
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program() -> ProgramFile {
        let clip = |source: &str, seek: f64, out: f64| ProgramClip {
            source: source.to_string(),
            seek,
            out,
            file: None,
        };
        ProgramFile {
            title: "Jornal".to_string(),
            segments: vec![
                Segment::Block {
                    clip: clip("show/b1.mp4", 2.0, 602.0),
                },
                Segment::Break {
                    clips: vec![clip("ads/a.mp4", 0.0, 30.0), clip("ads/b.mp4", 0.0, 15.0)],
                },
                Segment::Block {
                    clip: clip("show/b2.mp4", 0.0, 500.0),
                },
            ],
        }
    }

    #[test]
    fn a_trim_made_after_saving_applies_to_the_program() {
        let storage =
            std::env::temp_dir().join(format!("noar-program-trim-{}", std::process::id()));
        std::fs::create_dir_all(storage.join("show")).unwrap();
        let program = ProgramFile {
            title: "Jornal".to_string(),
            segments: vec![Segment::Block {
                clip: ProgramClip {
                    source: "show/b1.mp4".to_string(),
                    seek: 0.0,
                    out: 600.0,
                    file: Some(600.0),
                },
            }],
        };
        let path = storage.join("Jornal.program");
        std::fs::write(&path, serde_json::to_string(&program).unwrap()).unwrap();
        assert_eq!(
            read_current_program_sync(&storage, &path)
                .unwrap()
                .duration(),
            600.0
        );

        // Trimmed in Storage afterwards: the program airs the new part.
        std::fs::write(
            storage.join("show/b1.marks.json"),
            r#"{"hide": [], "trim": {"from": 10.0, "to": 550.0}}"#,
        )
        .unwrap();
        let current = read_current_program_sync(&storage, &path).unwrap();
        assert_eq!(current.duration(), 540.0);
        let aired = expand_playlist(
            &storage,
            vec![Media {
                source: "Jornal.program".to_string(),
                ..Media::default()
            }],
        );
        assert_eq!((aired[0].seek, aired[0].out), (10.0, 550.0));

        // The trim removed again: the whole file.
        std::fs::remove_file(storage.join("show/b1.marks.json")).unwrap();
        assert_eq!(
            read_current_program_sync(&storage, &path)
                .unwrap()
                .duration(),
            600.0
        );

        std::fs::remove_dir_all(storage).unwrap();
    }

    #[test]
    fn the_file_format_reads_back_and_totals_its_clips() {
        let program = program();
        let json = serde_json::to_string(&program).unwrap();
        assert!(json.contains("\"kind\":\"block\""), "{json}");
        assert!(json.contains("\"in\":2.0"), "{json}");
        assert_eq!(parse(&json).unwrap(), program);
        assert_eq!(program.duration(), 600.0 + 45.0 + 500.0);
        let kinds: Vec<bool> = program.clips().iter().map(|(_, ad)| *ad).collect();
        assert_eq!(kinds, [false, true, true, false]);
        assert!(is_program("Programas/Jornal ep 12.program"));
        assert!(is_program("x.PROGRAM"));
        assert!(!is_program("x.mp4"));
    }

    #[test]
    fn playlists_air_the_clips_and_show_the_programme() {
        let storage = std::env::temp_dir().join(format!("noar-assembled-{}", std::process::id()));
        std::fs::create_dir_all(storage.join("Programas")).unwrap();
        std::fs::write(
            storage.join("Programas/Jornal.program"),
            serde_json::to_string(&program()).unwrap(),
        )
        .unwrap();

        let entry = Media {
            source: "Programas/Jornal.program".to_string(),
            out: 10.0,
            duration: 10.0,
            ..Media::default()
        };
        let other = Media {
            source: "clip.mp4".to_string(),
            out: 5.0,
            duration: 5.0,
            ..Media::default()
        };

        let mut entries = vec![entry.clone(), other.clone()];
        refresh_entries(&storage, &mut entries);
        assert_eq!(entries[0].out, 1145.0);
        assert_eq!(entries[0].title.as_deref(), Some("Jornal"));
        assert_eq!(entries[1], other);

        let expanded = expand_playlist(&storage, vec![entry, other.clone()]);
        let sources: Vec<&str> = expanded.iter().map(|m| m.source.as_str()).collect();
        assert_eq!(
            sources,
            [
                "show/b1.mp4",
                "ads/a.mp4",
                "ads/b.mp4",
                "show/b2.mp4",
                "clip.mp4"
            ]
        );
        assert_eq!((expanded[0].seek, expanded[0].out), (2.0, 602.0));
        assert!(expanded[1].ad && expanded[2].ad && !expanded[3].ad);
        assert_eq!(expanded[0].title.as_deref(), Some("Jornal"));
        assert_eq!(expanded[1].title, None);

        // A live part goes into the playlist as the live's file, for its length.
        let with_live = ProgramFile {
            title: "Jornal".to_string(),
            segments: vec![
                Segment::Block {
                    clip: ProgramClip {
                        source: "show/b1.mp4".to_string(),
                        seek: 0.0,
                        out: 600.0,
                        file: None,
                    },
                },
                Segment::Live {
                    clip: ProgramClip {
                        source: "Lives/Jornal/signal.live".to_string(),
                        seek: 0.0,
                        out: 1800.0,
                        file: None,
                    },
                },
            ],
        };
        let json = serde_json::to_string(&with_live).unwrap();
        assert!(json.contains("\"kind\":\"live\""), "{json}");
        assert_eq!(parse(&json).unwrap(), with_live);
        assert_eq!(with_live.duration(), 2400.0);
        std::fs::write(storage.join("Programas/Live.program"), &json).unwrap();
        let aired = expand_playlist(
            &storage,
            vec![Media {
                source: "Programas/Live.program".to_string(),
                ..Media::default()
            }],
        );
        assert_eq!(aired[1].source, "Lives/Jornal/signal.live");
        assert_eq!((aired[1].seek, aired[1].out), (0.0, 1800.0));
        assert!(!aired[1].ad);

        // A missing program stays as it was, keeping its slot.
        let missing = Media {
            source: "Programas/Gone.program".to_string(),
            out: 10.0,
            ..Media::default()
        };
        assert_eq!(
            expand_playlist(&storage, vec![missing.clone()]),
            vec![missing]
        );

        std::fs::remove_dir_all(storage).unwrap();
    }
}
