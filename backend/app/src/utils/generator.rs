/// Simple Playlist Generator
///
/// You can call noar -g YYYY-mm-dd - YYYY-mm-dd to generate JSON playlists.
///
/// The generator takes the files from storage, which are set in config, or
/// from the folders, files and programs of a request. It builds its lists on
/// its own: the channel on air keeps its list and its place in it.
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap, HashSet},
    io::Error,
    path::{Path, PathBuf},
    time::SystemTime,
};

use async_walkdir::WalkDir;
use chrono::Timelike;
use lexical_sort::{StringSort, natural_lexical_cmp};
use log::*;
use rand::{RngExt, rng, seq::SliceRandom};
use tokio::fs;
use tokio_stream::StreamExt;

use crate::{
    player::{
        controller::ChannelManager,
        utils::{
            Media, get_date_range, include_file_extension, json_serializer::JsonPlaylist,
            playlist_file_path, sum_durations,
        },
    },
    utils::{
        assembled::{is_program, read_program, refresh_entries},
        commercial::{CommercialFolders, IdentFolders},
        config::{PlayoutConfig, Template},
        logging::Target,
        time_to_sec,
        xmltv::sheet::nearest_program,
    },
};

/// What to generate: the days, and where their clips come from.
#[derive(Clone, Debug, Default)]
pub struct GenerateRequest {
    /// `YYYY-MM-DD` days; `[from, "-", to]` is a range.
    pub dates: Vec<String>,
    /// Blocks of the day; without, the day fills from `paths`.
    pub template: Option<Template>,
    /// Folders, video files or programs to fill the day from; none is the
    /// whole storage.
    pub paths: Vec<PathBuf>,
    /// Idents put before each programme of the day.
    pub idents: Vec<PathBuf>,
    pub shuffle: bool,
    /// The newest files first; wins over `shuffle`.
    pub newest: bool,
    /// Paths, among `paths` or besides them, that give only their newest
    /// programme.
    pub latest: Vec<PathBuf>,
    /// Shuffled, episodes of the same programme do not follow each other.
    pub apart: bool,
}

impl GenerateRequest {
    /// What the command line asks for, through the channel's configuration.
    pub fn from_config(config: &PlayoutConfig) -> Self {
        Self {
            dates: config.general.generate.clone().unwrap_or_default(),
            template: config.general.template.clone(),
            paths: config.storage.paths.clone(),
            idents: vec![],
            shuffle: config.storage.shuffle,
            newest: false,
            latest: vec![],
            apart: false,
        }
    }
}

/// How the clips of a day or block follow each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// Folder after folder, as picked; each folder's files by name.
    ByName,
    Shuffled,
    /// The most recently changed files first.
    Newest,
}

impl Order {
    fn of(shuffle: bool, newest: bool) -> Self {
        if newest {
            Self::Newest
        } else if shuffle {
            Self::Shuffled
        } else {
            Self::ByName
        }
    }
}

/// A clip that adds time to a day: a file that could not be probed has none,
/// and filling a day with such clips would never end.
fn plays(clip: &Media) -> bool {
    clip.length().is_finite() && clip.length() > 0.0
}

/// A clip an ident goes before: not a commercial, nor an ident itself.
fn is_programme(clip: &Media) -> bool {
    !clip.ad && !clip.ident
}

/// The idents put before each programme, taken in turn.
#[derive(Debug, Default)]
struct Idents {
    list: Vec<Media>,
    next: usize,
}

impl Idents {
    fn new(list: Vec<Media>) -> Self {
        Self {
            list: list.into_iter().filter(plays).collect(),
            next: 0,
        }
    }

    /// The ident that goes before `clip`, if any.
    fn before(&self, clip: &Media) -> Option<Media> {
        if self.list.is_empty() || !is_programme(clip) {
            return None;
        }

        Some(self.list[self.next % self.list.len()].clone())
    }

    /// `clip`'s length, with its ident.
    fn with_ident(ident: &Option<Media>, clip: &Media) -> f64 {
        clip.length() + ident.as_ref().map_or(0.0, Media::length)
    }

    /// Puts `ident` at the end of `list`; the next programme takes the next.
    fn lead(&mut self, list: &mut Vec<Media>, ident: Media) {
        list.push(ident);
        self.next += 1;
    }

    /// Puts `clip` at the end of `list`, after its ident.
    fn push(&mut self, list: &mut Vec<Media>, ident: Option<Media>, clip: Media) {
        if let Some(ident) = ident {
            self.lead(list, ident);
        }

        list.push(clip);
    }
}

pub fn random_list(clip_list: Vec<Media>, total_length: f64) -> Vec<Media> {
    random_with_idents(clip_list, &mut Idents::default(), total_length, None, None)
}

fn random_with_idents<'a>(
    clip_list: Vec<Media>,
    idents: &mut Idents,
    total_length: f64,
    shows: Option<&'a Shows>,
    after: Option<&'a PathBuf>,
) -> Vec<Media> {
    let clip_list: Vec<Media> = clip_list.into_iter().filter(plays).collect();

    if clip_list.is_empty() {
        return vec![];
    }

    let mut max_attempts = 10000;
    let mut randomized_clip_list: Vec<Media> = vec![];
    // The clips placed, without their idents, to count how often each airs.
    let mut placed: Vec<Media> = vec![];
    let mut target_duration = 0.0;
    let clip_list_length = clip_list.len();
    let usage_limit = (total_length / sum_durations(&clip_list)).floor() + 1.0;
    let mut last_clip = Media::default();
    // The show of the last programme placed (at first, of the one before
    // the block), with `shows`.
    let mut last_show: Option<&PathBuf> = after.filter(|_| shows.is_some());
    let show_of = |clip: &Media| shows.and_then(|shows| shows.get(&clip.source));
    let times =
        |placed: &[Media], clip: &Media| placed.iter().filter(|&n| n == clip).count() as f64;

    while target_duration < total_length && max_attempts > 0 {
        let index = rand::rng().random_range(0..clip_list_length);
        let selected_clip = clip_list[index].clone();
        let selected_clip_count = times(&placed, &selected_clip);
        let ident = idents.before(&selected_clip);
        let length = Idents::with_ident(&ident, &selected_clip);
        let show = show_of(&selected_clip);
        // The other programmes' clips that still fit here: whether there is
        // one, and one that has not aired its share yet.
        let (other_fits, other_fits_in_share) = if last_show.is_some() {
            clip_list
                .iter()
                .filter(|clip| {
                    show_of(clip).is_some_and(|other| Some(other) != last_show)
                        && target_duration + Idents::with_ident(&idents.before(clip), clip)
                            <= total_length
                })
                .fold((false, false), |(_, in_share), clip| {
                    (true, in_share || times(&placed, clip) < usage_limit)
                })
        } else {
            (false, false)
        };
        // Another programme's episode airs here instead.
        let same_show = last_show.is_some() && show == last_show && other_fits;
        // Past its share, a clip of another programme still goes before a
        // second episode in a row.
        let over_share = selected_clip_count >= usage_limit
            && !(show.is_some()
                && show != last_show
                && last_show.is_some()
                && !other_fits_in_share);

        if over_share
            || last_clip == selected_clip
            || same_show
            || target_duration + length > total_length
        {
            max_attempts -= 1;
            continue;
        }

        target_duration += length;
        placed.push(selected_clip.clone());
        idents.push(&mut randomized_clip_list, ident, selected_clip.clone());
        max_attempts -= 1;

        if let Some(show) = show_of(&selected_clip) {
            last_show = Some(show);
        }

        last_clip = selected_clip;
    }

    randomized_clip_list
}

pub fn ordered_list(clip_list: Vec<Media>, total_length: f64) -> Vec<Media> {
    ordered_with_idents(clip_list, &mut Idents::default(), total_length)
}

fn ordered_with_idents(
    clip_list: Vec<Media>,
    idents: &mut Idents,
    total_length: f64,
) -> Vec<Media> {
    let clip_list: Vec<Media> = clip_list.into_iter().filter(plays).collect();
    let mut index = 0;
    let mut skip_count = 0;
    let mut ordered_clip_list: Vec<Media> = vec![];
    let mut target_duration = 0.0;
    let mut last_clip: Option<Media> = None;
    let clip_list_length = clip_list.len();

    while target_duration < total_length && skip_count < clip_list_length {
        if index == clip_list_length {
            index = 0;
        }

        let selected_clip = clip_list[index].clone();
        let ident = idents.before(&selected_clip);
        let length = Idents::with_ident(&ident, &selected_clip);

        if target_duration + length > total_length || last_clip.as_ref() == Some(&selected_clip) {
            skip_count += 1;
            index += 1;
            continue;
        }

        target_duration += length;
        last_clip = Some(selected_clip.clone());
        idents.push(&mut ordered_clip_list, ident, selected_clip);
        index += 1;
    }

    ordered_clip_list
}

pub async fn filler_list(
    config: &PlayoutConfig,
    manager: &ChannelManager,
    total_length: f64,
) -> Vec<Media> {
    let filler_list: Vec<Media> = manager
        .storage
        .fill_filler_list(config, None)
        .await
        .into_iter()
        .filter(|clip| clip.duration.is_finite() && clip.duration > 0.0)
        .collect();
    let mut index = 0;
    let mut filler_clip_list: Vec<Media> = vec![];
    let mut target_duration = 0.0;
    let clip_list_length = filler_list.len();

    if clip_list_length > 0 {
        while target_duration < total_length {
            if index == clip_list_length {
                index = 0;
            }

            let selected_clip = filler_list[index].clone();

            target_duration += selected_clip.duration;
            filler_clip_list.push(selected_clip);
            index += 1;
        }

        let over_length = target_duration - total_length;
        let last_index = filler_clip_list.len() - 1;

        filler_clip_list[last_index].out = filler_clip_list[last_index].duration - over_length;
    }

    filler_clip_list
}

/// A clip found for a day, with what it takes to order it.
struct Found {
    media: Media,
    /// The index of the path it was found under.
    from: usize,
    /// When the file was last changed, for [`Order::Newest`].
    modified: SystemTime,
    /// Its length is known: probed, or read from its program file.
    ready: bool,
}

/// Reads `found`'s length and its trim, once.
async fn get_ready(found: &mut Found) {
    if !found.ready {
        if let Err(error) = found.media.add_probe(false).await {
            error!("{error:?}");
        }
        found.media.apply_saved_trim().await;
        found.ready = true;
    }
}

/// The programme each programme clip belongs to, by its source: the folder
/// with its programme sheet, as the guide finds it, or else its own folder.
type Shows = HashMap<String, PathBuf>;

async fn shows_of<'a>(storage: &Path, clips: impl Iterator<Item = &'a Media>) -> Shows {
    let mut folders: HashMap<PathBuf, PathBuf> = HashMap::new();
    let mut shows = Shows::new();

    for clip in clips.filter(|clip| is_programme(clip)) {
        let Some(dir) = Path::new(&clip.source).parent() else {
            continue;
        };

        if !folders.contains_key(dir) {
            let show = nearest_program(storage, dir)
                .await
                .unwrap_or_else(|| dir.to_path_buf());
            folders.insert(dir.to_path_buf(), show);
        }

        shows.insert(clip.source.clone(), folders[dir].clone());
    }

    shows
}

/// `items`, shuffled, in an order where two programmes of the same show do
/// not follow each other, as far as the shows allow; `last` is the show of
/// the programme before them. A show with more than half of the programmes
/// left goes first whenever it can, so it still fits apart.
fn apart<T>(
    items: Vec<T>,
    show: impl Fn(&T) -> Option<PathBuf>,
    mut last: Option<PathBuf>,
) -> Vec<T> {
    let mut left: Vec<(Option<PathBuf>, T)> =
        items.into_iter().map(|item| (show(&item), item)).collect();
    let mut counts: HashMap<PathBuf, usize> = HashMap::new();

    for key in left.iter().filter_map(|(key, _)| key.as_ref()) {
        *counts.entry(key.clone()).or_default() += 1;
    }

    let mut ordered = Vec::with_capacity(left.len());

    while !left.is_empty() {
        let programmes: usize = counts.values().sum();
        let urgent = counts
            .iter()
            .find(|(key, count)| Some(*key) != last.as_ref() && **count * 2 > programmes)
            .map(|(key, _)| key.clone());
        let place = match &urgent {
            Some(key) => left.iter().position(|(show, _)| show.as_ref() == Some(key)),
            None => left
                .iter()
                .position(|(show, _)| show.is_none() || *show != last),
        }
        .unwrap_or(0);
        let (key, item) = left.remove(place);

        if let Some(key) = key {
            if let Some(count) = counts.get_mut(&key) {
                *count -= 1;

                if *count == 0 {
                    counts.remove(&key);
                }
            }

            last = Some(key);
        }

        ordered.push(item);
    }

    ordered
}

/// A video or an assembled program.
fn is_clip(config: &PlayoutConfig, path: &Path) -> bool {
    is_program(&path.to_string_lossy()) || include_file_extension(config, path)
}

/// A file under a picked path.
struct FileUnder {
    file: String,
    /// Found in a folder, and not picked by itself.
    in_folder: bool,
    /// The index of the picked path.
    from: usize,
}

/// The files under `paths`, each folder's by name.
async fn files_under(config: &PlayoutConfig, paths: &[PathBuf]) -> Vec<FileUnder> {
    let mut found = vec![];

    for (from, path) in paths.iter().enumerate() {
        debug!("Search files in <span class=\"log-addr\">{path:?}</span>");

        if path.is_dir() {
            let mut files = vec![];
            let mut entries = WalkDir::new(path);

            while let Some(Ok(entry)) = entries.next().await {
                if entry.path().is_file() && is_clip(config, &entry.path()) {
                    files.push(entry.path().to_string_lossy().to_string());
                }
            }

            files.string_sort_unstable(natural_lexical_cmp);
            found.extend(files.into_iter().map(|file| FileUnder {
                file,
                in_folder: true,
                from,
            }));
        } else if path.is_file() && is_clip(config, path) {
            found.push(FileUnder {
                file: path.to_string_lossy().to_string(),
                in_folder: false,
                from,
            });
        } else {
            warn!(
                target: Target::All.as_str(), channel = config.general.channel_id;
                "Not a folder, video or program: <span class=\"log-addr\">{path:?}</span>"
            );
        }
    }

    found
}

/// The block files of the programs among `files`: in a folder, a programme
/// airs through its program, with its breaks, and not block by block.
async fn program_blocks(storage: &Path, files: &[FileUnder]) -> HashSet<PathBuf> {
    let mut blocks = HashSet::new();

    for file in files
        .iter()
        .map(|found| &found.file)
        .filter(|file| is_program(file))
    {
        match read_program(Path::new(file)).await {
            Ok(program) => blocks.extend(program.block_files(storage)),
            Err(error) => warn!("Program <span class=\"log-addr\">{file}</span>: {error}"),
        }
    }

    blocks
}

/// Whether `a` is newer than `b`: a programme before a commercial or an
/// ident, then the one changed last, then the last by name.
fn newer(a: &Found, b: &Found) -> bool {
    let rank = |found: &Found| (is_programme(&found.media), found.modified);

    match rank(a).cmp(&rank(b)) {
        Ordering::Equal => {
            natural_lexical_cmp(&a.media.source, &b.media.source) == Ordering::Greater
        }
        other => other == Ordering::Greater,
    }
}

/// `found`, with only the newest clip of each path whose index `only_newest`
/// marks. The clips stay in their paths' order.
fn newest_of(found: Vec<Found>, only_newest: &[bool]) -> Vec<Found> {
    let mut kept: Vec<Found> = vec![];
    // The place in `kept` of each marked path's newest clip.
    let mut newest: BTreeMap<usize, usize> = BTreeMap::new();

    for item in found {
        if !only_newest.get(item.from).copied().unwrap_or(false) {
            kept.push(item);
            continue;
        }

        match newest.get(&item.from) {
            Some(&place) if newer(&item, &kept[place]) => kept[place] = item,
            Some(_) => {}
            None => {
                newest.insert(item.from, kept.len());
                kept.push(item);
            }
        }
    }

    kept
}

/// The clips under `paths`, in `order`: each folder's videos and programs, a
/// video file itself, or an assembled program. A video a program of the same
/// folders airs as a block stays out, unless it was picked by itself. The
/// `latest` paths, among `paths` or after them, give only their newest
/// programme. Commercials and idents are marked, as the playout marks them.
/// With `probe`, each video's length is read now.
async fn collect(
    config: &PlayoutConfig,
    paths: &[PathBuf],
    order: Order,
    latest: &[PathBuf],
    probe: bool,
) -> Vec<Found> {
    let storage = &config.channel.storage;
    let mut commercials = CommercialFolders::new(&config.storage.path);
    let mut idents = IdentFolders::new(&config.storage.path);
    let mut found = vec![];
    let mut paths = paths.to_vec();
    paths.extend(
        latest
            .iter()
            .filter(|path| !paths.contains(path))
            .cloned()
            .collect::<Vec<_>>(),
    );
    let only_newest: Vec<bool> = paths.iter().map(|path| latest.contains(path)).collect();
    let files = files_under(config, &paths).await;
    let blocks = program_blocks(storage, &files).await;

    for FileUnder {
        file,
        in_folder,
        from,
    } in files
    {
        if in_folder && !is_program(&file) && blocks.contains(Path::new(&file)) {
            continue;
        }

        let modified = fs::metadata(&file)
            .await
            .and_then(|metadata| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let mut item = if is_program(&file) {
            let mut entry = [Media {
                source: file.clone(),
                ..Media::default()
            }];
            refresh_entries(storage, &mut entry);
            let [media] = entry;

            Found {
                media,
                from,
                modified,
                ready: true,
            }
        } else {
            Found {
                media: Media::new(0, &file, false).await,
                from,
                modified,
                ready: false,
            }
        };

        item.media.ad = commercials.contains(&item.media.source);
        item.media.mark_ident(&mut idents);
        found.push(item);
    }

    if only_newest.contains(&true) {
        found = newest_of(found, &only_newest);
    }

    if probe {
        for item in &mut found {
            get_ready(item).await;
        }
    }

    match order {
        Order::ByName => {}
        Order::Shuffled => found.shuffle(&mut rng()),
        Order::Newest => found.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| natural_lexical_cmp(&a.media.source, &b.media.source))
        }),
    }

    found
}

/// The clips of a block, ready, in `order`.
async fn block_clips(
    config: &PlayoutConfig,
    paths: &[PathBuf],
    order: Order,
    latest: &[PathBuf],
) -> Vec<Media> {
    collect(config, paths, order, latest, true)
        .await
        .into_iter()
        .map(|found| found.media)
        .collect()
}

/// A block of a template: its length, its clips and the idents between them.
struct Block {
    duration: f64,
    order: Order,
    clips: Vec<Media>,
    idents: Vec<Media>,
    /// Shuffled with episodes apart: the show of each clip.
    shows: Option<Shows>,
}

/// The blocks of `template`, with their clips read once for every day.
async fn template_blocks(config: &PlayoutConfig, template: &Template) -> Vec<Block> {
    let mut blocks = vec![];

    for source in &template.sources {
        let duration = (source.duration.hour() as f64 * 3600.0)
            + (source.duration.minute() as f64 * 60.0)
            + source.duration.second() as f64;
        let order = Order::of(source.shuffle, source.newest);

        debug!(target: Target::All.as_str(), channel = config.general.channel_id; "Generating playlist block with <span class=\"log-number\">{duration:.2}</span> seconds length");

        let clips = block_clips(config, &source.paths, order, &source.latest).await;
        let shows = if source.apart && order == Order::Shuffled {
            Some(shows_of(&config.channel.storage, clips.iter()).await)
        } else {
            None
        };

        blocks.push(Block {
            duration,
            order,
            clips,
            idents: block_clips(config, &source.idents, Order::ByName, &[]).await,
            shows,
        });
    }

    blocks
}

/// One day of `blocks`, each filled up to its length and the rest with the
/// filler.
async fn day_from_blocks(
    config: &PlayoutConfig,
    manager: &ChannelManager,
    blocks: &[Block],
) -> Vec<Media> {
    let mut media_list = vec![];
    // The show the last block ended with, for the next to start apart.
    let mut last_show: Option<PathBuf> = None;

    for block in blocks {
        let mut idents = Idents::new(block.idents.clone());
        let mut timed_list = if block.order == Order::Shuffled {
            let mut clips = block.clips.clone();
            clips.shuffle(&mut rng());
            idents.list.shuffle(&mut rng());

            random_with_idents(
                clips,
                &mut idents,
                block.duration,
                block.shows.as_ref(),
                last_show.as_ref(),
            )
        } else {
            ordered_with_idents(block.clips.clone(), &mut idents, block.duration)
        };

        last_show = block.shows.as_ref().and_then(|shows| {
            timed_list
                .iter()
                .rev()
                .find(|clip| is_programme(clip))
                .and_then(|clip| shows.get(&clip.source))
                .cloned()
        });

        let total_length = sum_durations(&timed_list);

        if block.duration > total_length {
            let mut filler = filler_list(config, manager, block.duration - total_length).await;

            timed_list.append(&mut filler);
        }

        media_list.append(&mut timed_list);
    }

    for (index, item) in media_list.iter_mut().enumerate() {
        item.index = Some(index);
    }

    media_list
}

/// The clips of a day filled from folders, taken round after round as a
/// folder source plays them: shuffled again every round, or in the same
/// order. A shuffled round never starts with the clip that ended the one
/// before; with `shows`, two episodes of the same programme do not follow
/// each other while the programmes allow it. Each clip is read when first
/// taken.
struct Rounds {
    clips: Vec<Found>,
    index: usize,
    shuffle: bool,
    shows: Option<Shows>,
}

impl Rounds {
    fn new(clips: Vec<Found>, shuffle: bool, shows: Option<Shows>) -> Self {
        let mut rounds = Self {
            clips,
            index: 0,
            shuffle,
            shows,
        };
        rounds.keep_apart(None);

        rounds
    }

    fn len(&self) -> usize {
        self.clips.len()
    }

    fn show(&self, found: &Found) -> Option<PathBuf> {
        self.shows
            .as_ref()
            .and_then(|shows| shows.get(&found.media.source).cloned())
    }

    /// Puts the programmes of the same show apart, after `last`.
    fn keep_apart(&mut self, last: Option<PathBuf>) {
        if let Some(shows) = &self.shows {
            let clips = std::mem::take(&mut self.clips);
            self.clips = apart(clips, |found| shows.get(&found.media.source).cloned(), last);
        }
    }

    async fn next(&mut self) -> Option<Media> {
        if self.clips.is_empty() {
            return None;
        }

        if self.index == self.clips.len() {
            if self.shuffle {
                let last = self.clips.last().map(|found| found.media.source.clone());
                let last_show = self.clips.iter().rev().find_map(|found| self.show(found));
                self.clips.shuffle(&mut rng());

                self.keep_apart(last_show);

                if self.clips.len() > 1
                    && self.clips.first().map(|found| &found.media.source) == last.as_ref()
                {
                    let end = self.clips.len() - 1;
                    self.clips.swap(0, end);
                }
            }

            self.index = 0;
        }

        let found = &mut self.clips[self.index];
        get_ready(found).await;
        self.index += 1;

        Some(found.media.clone())
    }

    /// Whether `item` repeats `last`: the same clip, or with `shows` the same
    /// programme.
    fn repeats(&self, last: Option<&str>, item: &Media) -> bool {
        let Some(last) = last else {
            return false;
        };

        match self
            .shows
            .as_ref()
            .map(|shows| (shows.get(last), shows.get(&item.source)))
        {
            Some((Some(last_show), Some(show))) => last_show == show,
            _ => last == item.source,
        }
    }

    /// The next clip that plays and does not repeat `last`, when another one
    /// plays.
    async fn next_unlike(&mut self, last: Option<&str>) -> Option<Media> {
        let mut found = None;

        for _ in 0..=self.len() {
            let Some(item) = self.next().await else {
                break;
            };

            if !plays(&item) {
                continue;
            }

            let repeats = self.repeats(last, &item);

            if found.is_none() || !repeats {
                found = Some(item);
            }

            if !repeats {
                break;
            }
        }

        found
    }
}

/// Ends `program` exactly at `total_length` seconds with `next`, cut short,
/// when it ends earlier by more than a second.
fn close_the_day(program: &mut Vec<Media>, mut next: Media, total_length: f64) {
    let left = total_length - sum_durations(program);

    if left >= 1.0 {
        next.out = (next.seek + left).min(next.out);
        program.push(next);
    }
}

/// [`close_the_day`], with `next`'s ident before it when the ident and at
/// least a second of `next` still fit.
fn close_the_day_after_ident(
    program: &mut Vec<Media>,
    idents: &mut Idents,
    next: Media,
    total_length: f64,
) {
    let left = total_length - sum_durations(program);

    if let Some(ident) = idents.before(&next)
        && left - ident.length() >= 1.0
    {
        idents.lead(program, ident);
    }

    close_the_day(program, next, total_length);
}

/// Generate playlists. With `write`, each one is saved unless the day already
/// has a playlist; without, they are only returned (a draft to review).
pub async fn playlist_generator(
    manager: &ChannelManager,
    request: GenerateRequest,
    write: bool,
) -> Result<Vec<JsonPlaylist>, Error> {
    let config = manager.config.read().await.clone();
    let id = config.general.channel_id;
    let channel_name = manager.channel.lock().await.name.clone();

    let total_length = match config.playlist.length_sec {
        Some(length) => length,
        None => {
            if config.playlist.length.contains(':') {
                time_to_sec(&config.playlist.length, &config.channel.timezone)
            } else {
                86400.0
            }
        }
    };
    let playlist_root = &config.channel.playlists;
    let mut playlists = vec![];
    let mut date_range = request.dates.clone();

    if !playlist_root.is_dir() {
        error!(
            target: Target::All.as_str(), channel = id;
            "Playlist folder <span class=\"log-addr\">{:?}</span> not exists!",
            config.channel.playlists
        );
    }

    if date_range.contains(&"-".to_string()) && date_range.len() == 3 {
        date_range = get_date_range(id, &date_range);
    }

    // The template's clips, or the folders' clips with the idents between
    // the programmes; read once for all the days.
    let blocks = match &request.template {
        Some(template) => Some(template_blocks(&config, template).await),
        None => None,
    };
    let mut rounds = None;
    let mut idents = Idents::default();

    if blocks.is_none() {
        let paths = if request.paths.is_empty() {
            vec![config.channel.storage.clone()]
        } else {
            request.paths.clone()
        };
        debug!(channel = id; "generate: {date_range:?}, paths: {paths:?}");
        let order = Order::of(request.shuffle, request.newest);
        let clips = collect(&config, &paths, order, &request.latest, false).await;

        if clips.is_empty() {
            error!(channel = id;
                "no playable files found under: <span class=\"log-addr\">{paths:?}</span>"
            );
        }

        let shows = if request.apart && order == Order::Shuffled {
            Some(
                shows_of(
                    &config.channel.storage,
                    clips.iter().map(|found| &found.media),
                )
                .await,
            )
        } else {
            None
        };
        rounds = Some(Rounds::new(clips, order == Order::Shuffled, shows));
        idents = Idents::new(block_clips(&config, &request.idents, Order::ByName, &[]).await);

        if request.shuffle && !request.newest {
            idents.list.shuffle(&mut rng());
        }
    }

    for date in date_range {
        let playlist_file = &playlist_file_path(playlist_root, &date).ok_or_else(|| {
            Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Invalid playlist date: {date}"),
            )
        })?;

        if write && let Some(playlist_path) = playlist_file.parent() {
            fs::create_dir_all(playlist_path).await?;
        }

        if write && playlist_file.is_file() {
            warn!(
                target: Target::All.as_str(), channel = id;
                "Playlist exists, skip: <span class=\"log-addr\">{}</span>",
                playlist_file.display()
            );

            continue;
        }

        info!(
            target: Target::All.as_str(), channel = id;
            "Generate playlist: <span class=\"log-addr\">{}</span>",
            playlist_file.display()
        );

        let mut playlist = JsonPlaylist {
            channel: channel_name.clone(),
            date,
            path: None,
            start_sec: None,
            length: None,
            modified: None,
            program: vec![],
        };

        if let Some(blocks) = &blocks {
            playlist.program = day_from_blocks(&config, manager, blocks).await;
        } else if let Some(rounds) = rounds.as_mut() {
            playlist.program =
                day_from_folders(&config, manager, rounds, &mut idents, total_length).await;
        }

        if write {
            let json: String = serde_json::to_string_pretty(&playlist)?;
            fs::write(playlist_file, json).await?;
        }

        playlists.push(playlist);
    }

    Ok(playlists)
}

/// One day filled from folders: their clips in turn, the next ident before
/// each programme, then the filler; without filler, the next clip closes the
/// day, cut at its end.
async fn day_from_folders(
    config: &PlayoutConfig,
    manager: &ChannelManager,
    rounds: &mut Rounds,
    idents: &mut Idents,
    total_length: f64,
) -> Vec<Media> {
    let list_length = rounds.len();
    let mut program = vec![];
    let mut length = 0.0;
    let mut round = 0;

    while let Some(item) = rounds.next().await {
        // A file without a length (unreadable) is left out; it counts as a
        // miss, so a folder of such files still ends the day.
        if !plays(&item) {
            if list_length == 0 || round >= list_length.saturating_sub(1) {
                break;
            }
            round += 1;
            continue;
        }

        let ident = idents.before(&item);
        let duration = Idents::with_ident(&ident, &item);
        // Once clips that do not fit are passed over, the next one can be
        // the clip that just aired.
        let repeats = list_length > 1
            && program
                .last()
                .is_some_and(|last: &Media| last.source == item.source);

        if !repeats && total_length >= length + duration {
            idents.push(&mut program, ident, item);
            length += duration;
            // Only a whole round of misses in a row ends the day.
            round = 0;
        } else if round >= list_length.saturating_sub(1) {
            break;
        } else {
            round += 1;
        }
    }

    let list_duration = sum_durations(&program);

    if total_length > list_duration {
        let mut fillers = filler_list(config, manager, total_length - list_duration).await;

        program.append(&mut fillers);
    }

    // Still short (no filler, and the next clip is longer than what is
    // left): the next clip closes the day, cut at its end, so the day is
    // full and the playout does not start the next one early. It is not the
    // clip that just aired, when another one plays.
    if !program.is_empty() {
        let last = program.last().map(|clip| clip.source.clone());

        if let Some(item) = rounds.next_unlike(last.as_deref()).await {
            close_the_day_after_ident(&mut program, idents, item, total_length);
        }
    }

    program
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn clips() -> Vec<Media> {
        [
            ("first", 30.0),
            ("second", 30.0),
            ("third", 30.0),
            ("advertisement", 25.0),
        ]
        .into_iter()
        .map(|(source, duration)| Media {
            source: source.to_string(),
            duration,
            out: duration,
            ..Media::default()
        })
        .collect()
    }

    #[test]
    fn a_day_shorter_than_its_length_ends_with_a_cut_clip() {
        let mut program = clips();
        let total = sum_durations(&program);
        let next = clips().remove(0);

        close_the_day(&mut program, next, total + 18.0);

        let last = program.last().unwrap();
        assert_eq!(last.source, "first");
        assert_eq!(last.out, 18.0);
        assert_eq!(sum_durations(&program), total + 18.0);

        // A day already full, or short by less than a second, stays as it is.
        let mut full = clips();
        close_the_day(&mut full, clips().remove(0), total + 0.5);
        assert_eq!(full.len(), clips().len());
    }

    #[test]
    fn empty_or_lengthless_sources_give_an_empty_list() {
        let lengthless: Vec<Media> = ["broken-a", "broken-b"]
            .into_iter()
            .map(|source| Media {
                source: source.to_string(),
                ..Media::default()
            })
            .collect();

        // These used to panic (empty range) or never return.
        assert!(random_list(vec![], 600.0).is_empty());
        assert!(ordered_list(vec![], 600.0).is_empty());
        assert!(random_list(lengthless.clone(), 600.0).is_empty());
        assert!(ordered_list(lengthless.clone(), 600.0).is_empty());

        // Mixed with playable clips, only those are used.
        let mut mixed = lengthless;
        mixed.extend(clips());
        let list = ordered_list(mixed, 200.0);
        assert!(!list.is_empty());
        assert!(list.iter().all(|clip| clip.length() > 0.0));
    }

    #[test]
    fn random_list_stays_within_the_requested_duration() {
        let list = random_list(clips(), 200.0);
        let duration = sum_durations(&list);

        assert!(
            (170.0..=200.0).contains(&duration),
            "duration is {duration}"
        );
        assert!(list.windows(2).all(|pair| pair[0] != pair[1]));
    }

    fn ident(source: &str, duration: f64) -> Media {
        Media {
            source: source.to_string(),
            duration,
            out: duration,
            ident: true,
            ..Media::default()
        }
    }

    /// Each programme with the ident before it, as `(ident, programme)`;
    /// a clip without one has `None`.
    fn pairs(list: &[Media]) -> Vec<(Option<String>, String)> {
        let mut pairs = vec![];
        let mut ident = None;

        for clip in list {
            if clip.ident {
                ident = Some(clip.source.clone());
            } else {
                pairs.push((ident.take(), clip.source.clone()));
            }
        }

        pairs
    }

    #[test]
    fn an_ident_goes_before_each_programme_in_turn() {
        let mut programmes = clips();
        programmes[3].ad = true;
        let mut idents = Idents::new(vec![ident("open", 5.0), ident("promo", 10.0)]);
        let list = ordered_with_idents(programmes, &mut idents, 175.0);

        assert_eq!(
            pairs(&list),
            [
                (Some("open".to_string()), "first".to_string()),
                (Some("promo".to_string()), "second".to_string()),
                (Some("open".to_string()), "third".to_string()),
                // A commercial is not a programme: no ident before it.
                (None, "advertisement".to_string()),
                (Some("promo".to_string()), "first".to_string()),
            ]
        );
        // The idents count toward the block's length.
        assert_eq!(
            sum_durations(&list),
            5.0 + 30.0 + 10.0 + 30.0 + 5.0 + 30.0 + 25.0 + 10.0 + 30.0
        );

        // Shuffled, every programme still has its ident.
        let mut idents = Idents::new(vec![ident("open", 5.0)]);
        let list = random_with_idents(clips(), &mut idents, 400.0, None, None);
        assert!(!list.is_empty());
        assert!(
            pairs(&list)
                .iter()
                .all(|(ident, _)| ident.as_deref() == Some("open"))
        );
        assert!(sum_durations(&list) <= 400.0);

        // An ident never goes before another ident, nor counts as a programme.
        let mut idents = Idents::new(vec![ident("open", 5.0)]);
        let list = ordered_with_idents(vec![ident("promo", 10.0)], &mut idents, 30.0);
        assert!(list.iter().all(|clip| clip.source == "promo"));
    }

    #[test]
    fn the_day_closes_with_the_ident_and_the_cut_programme() {
        let next = clips().remove(0);

        // The ident fits: it goes first, the programme is cut after it.
        let mut program = clips();
        let total = sum_durations(&program) + 20.0;
        let mut idents = Idents::new(vec![ident("open", 5.0)]);
        close_the_day_after_ident(&mut program, &mut idents, next.clone(), total);
        let end: Vec<(&str, f64)> = program[program.len() - 2..]
            .iter()
            .map(|clip| (clip.source.as_str(), clip.length()))
            .collect();
        assert_eq!(end, [("open", 5.0), ("first", 15.0)]);
        assert_eq!(sum_durations(&program), total);

        // Too little left for the ident and a second of the programme.
        let mut program = clips();
        let total = sum_durations(&program) + 5.5;
        let mut idents = Idents::new(vec![ident("open", 5.0)]);
        close_the_day_after_ident(&mut program, &mut idents, next, total);
        assert_eq!(program.last().unwrap().source, "first");
        assert_eq!(program.last().unwrap().length(), 5.5);
        assert_eq!(sum_durations(&program), total);
    }

    /// A storage with two videos and a program, in a scratch folder.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("noar-generator-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(root.join("Shows")).unwrap();
            let day = std::time::Duration::from_secs(86400);
            for (name, age) in [
                ("Episode 2.mp4", 3),
                ("Episode 10.mp4", 2),
                ("Episode 1.mp4", 1),
            ] {
                let file = std::fs::File::create(root.join("Shows").join(name)).unwrap();
                file.set_modified(SystemTime::now() - day * age).unwrap();
            }
            std::fs::write(
                root.join("News.program"),
                r#"{"title": "News", "segments": [
                    {"kind": "block", "source": "Shows/Episode 1.mp4", "in": 0.0, "out": 600.0}
                ]}"#,
            )
            .unwrap();

            Self(root)
        }

        fn config(&self) -> PlayoutConfig {
            let mut config = PlayoutConfig::default();
            config.channel.storage = self.0.clone();
            config.storage.path = self.0.clone();
            config.storage.extensions = vec!["mp4".to_string()];
            config
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(found: &[Found]) -> Vec<String> {
        found
            .iter()
            .map(|found| {
                Path::new(&found.media.source)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            })
            .collect()
    }

    #[tokio::test]
    async fn folders_files_and_programs_in_name_or_newest_order() {
        let scratch = Scratch::new();
        let config = scratch.config();
        let shows = scratch.0.join("Shows");

        // By name, with the numbers in order.
        let found = collect(
            &config,
            std::slice::from_ref(&shows),
            Order::ByName,
            &[],
            false,
        )
        .await;
        assert_eq!(
            names(&found),
            ["Episode 1.mp4", "Episode 2.mp4", "Episode 10.mp4"]
        );

        // The newest first.
        let found = collect(
            &config,
            std::slice::from_ref(&shows),
            Order::Newest,
            &[],
            false,
        )
        .await;
        assert_eq!(
            names(&found),
            ["Episode 1.mp4", "Episode 10.mp4", "Episode 2.mp4"]
        );

        // A file and a program instead of a folder, in the order picked; the
        // program comes with its length and title. Anything else is left out.
        let found = collect(
            &config,
            &[
                shows.join("Episode 10.mp4"),
                scratch.0.join("News.program"),
                scratch.0.join("missing.mp4"),
            ],
            Order::ByName,
            &[],
            false,
        )
        .await;
        assert_eq!(names(&found), ["Episode 10.mp4", "News.program"]);
        assert!(found[1].ready);
        assert_eq!(found[1].media.length(), 600.0);
        assert_eq!(found[1].media.title.as_deref(), Some("News"));
    }

    #[tokio::test]
    async fn a_shuffled_round_does_not_repeat_the_last_clip() {
        let mut rounds = Rounds {
            clips: clips()
                .into_iter()
                .take(2)
                .map(|media| Found {
                    media,
                    from: 0,
                    modified: SystemTime::UNIX_EPOCH,
                    ready: true,
                })
                .collect(),
            index: 0,
            shuffle: true,
            shows: None,
        };
        let mut aired = vec![];

        for _ in 0..200 {
            aired.push(rounds.next().await.unwrap().source);
        }

        assert!(aired.windows(2).all(|pair| pair[0] != pair[1]), "{aired:?}");
    }

    #[tokio::test]
    async fn the_clip_that_closes_the_day_is_not_the_one_that_just_aired() {
        let rounds = |sources: &[(&str, f64)]| Rounds {
            clips: sources
                .iter()
                .map(|(source, duration)| Found {
                    media: Media {
                        source: source.to_string(),
                        duration: *duration,
                        out: *duration,
                        ..Media::default()
                    },
                    from: 0,
                    modified: SystemTime::UNIX_EPOCH,
                    ready: true,
                })
                .collect(),
            index: 0,
            shuffle: false,
            shows: None,
        };

        // The next one would repeat: the one after it closes the day.
        let mut two = rounds(&[("first", 30.0), ("second", 30.0)]);
        let item = two.next_unlike(Some("first")).await.unwrap();
        assert_eq!(item.source, "second");

        // A clip that does not play is passed over.
        let mut broken = rounds(&[("first", 30.0), ("unreadable", 0.0), ("third", 30.0)]);
        let item = broken.next_unlike(Some("first")).await.unwrap();
        assert_eq!(item.source, "third");

        // With nothing else, the same clip closes it.
        let mut one = rounds(&[("first", 30.0)]);
        let item = one.next_unlike(Some("first")).await.unwrap();
        assert_eq!(item.source, "first");
    }

    /// Programmes named `<show>/<episode>`, 30 s each.
    fn episodes(names: &[&str]) -> (Vec<Media>, Shows) {
        let clips: Vec<Media> = names
            .iter()
            .map(|name| Media {
                source: name.to_string(),
                duration: 30.0,
                out: 30.0,
                ..Media::default()
            })
            .collect();
        let shows = clips
            .iter()
            .map(|clip| {
                let show = clip.source.split('/').next().unwrap();
                (clip.source.clone(), PathBuf::from(show))
            })
            .collect();

        (clips, shows)
    }

    /// How many times a programme follows one of the same show.
    fn in_a_row(list: &[Media], shows: &Shows) -> usize {
        let programmes: Vec<&PathBuf> = list
            .iter()
            .filter_map(|clip| shows.get(&clip.source))
            .collect();

        programmes
            .windows(2)
            .filter(|pair| pair[0] == pair[1])
            .count()
    }

    #[test]
    fn apart_spreads_the_shows_as_far_as_they_allow() {
        let (clips, shows) =
            episodes(&["Basf/1", "Basf/2", "Basf/3", "Kids/1", "Kids/2", "News/1"]);
        let show = |clip: &Media| shows.get(&clip.source).cloned();

        for _ in 0..200 {
            let mut shuffled = clips.clone();
            shuffled.shuffle(&mut rng());
            let ordered = apart(shuffled, show, Some(PathBuf::from("Basf")));

            assert_eq!(ordered.len(), 6);
            assert_eq!(in_a_row(&ordered, &shows), 0, "{ordered:?}");
            assert_ne!(show(&ordered[0]), Some(PathBuf::from("Basf")));
        }

        // A single show still airs whole.
        let (clips, shows) = episodes(&["Basf/1", "Basf/2", "Basf/3"]);
        let ordered = apart(clips, |clip| shows.get(&clip.source).cloned(), None);
        assert_eq!(ordered.len(), 3);
    }

    #[test]
    fn a_shuffled_block_keeps_episodes_of_a_show_apart() {
        let (clips, shows) = episodes(&["Basf/1", "Basf/2", "Kids/1"]);
        let ident = Media {
            source: "Idents/open.mp4".to_string(),
            duration: 5.0,
            out: 5.0,
            ident: true,
            ..Media::default()
        };

        for _ in 0..100 {
            let mut idents = Idents::new(vec![ident.clone()]);
            let list = random_with_idents(clips.clone(), &mut idents, 210.0, Some(&shows), None);

            // Basf 1, ident, Basf 2 does not happen while Kids can air.
            assert_eq!(in_a_row(&list, &shows), 0, "{list:?}");
            assert!(list.iter().any(|clip| clip.ident));
        }

        // At the end, a programme past its share airs before a second
        // episode in a row: B K B K B K B K, Kids once more than its share.
        for _ in 0..100 {
            let (clips, shows) = episodes(&["Basf/1", "Basf/2", "Kids/1"]);
            let list = random_with_idents(clips, &mut Idents::default(), 240.0, Some(&shows), None);

            assert_eq!(sum_durations(&list), 240.0, "{list:?}");
            assert_eq!(in_a_row(&list, &shows), 0, "{list:?}");
        }

        // A single show fills the block all the same.
        let (clips, shows) = episodes(&["Basf/1", "Basf/2"]);
        let list = random_with_idents(clips, &mut Idents::default(), 120.0, Some(&shows), None);
        assert_eq!(sum_durations(&list), 120.0);
    }

    #[tokio::test]
    async fn shuffled_rounds_keep_episodes_of_a_show_apart() {
        let (clips, shows) = episodes(&["Basf/1", "Basf/2", "Kids/1", "News/1"]);
        let found = clips
            .into_iter()
            .map(|media| Found {
                media,
                from: 0,
                modified: SystemTime::UNIX_EPOCH,
                ready: true,
            })
            .collect();
        let mut rounds = Rounds::new(found, true, Some(shows.clone()));
        let mut aired = vec![];

        for _ in 0..400 {
            aired.push(rounds.next().await.unwrap());
        }

        assert_eq!(in_a_row(&aired, &shows), 0);
    }

    #[tokio::test]
    async fn a_single_show_in_rounds_still_changes_clip_every_time() {
        let (clips, shows) = episodes(&["Basf/1", "Basf/2", "Basf/3"]);
        let found = clips
            .into_iter()
            .map(|media| Found {
                media,
                from: 0,
                modified: SystemTime::UNIX_EPOCH,
                ready: true,
            })
            .collect();
        let mut rounds = Rounds::new(found, true, Some(shows));
        let mut aired = vec![];

        for _ in 0..300 {
            aired.push(rounds.next().await.unwrap().source);
        }

        assert!(aired.windows(2).all(|pair| pair[0] != pair[1]), "{aired:?}");
    }

    #[test]
    fn a_shuffled_block_starts_apart_from_the_block_before() {
        let (clips, shows) = episodes(&["Basf/1", "Kids/1"]);
        let basf = PathBuf::from("Basf");

        for _ in 0..100 {
            let list = random_with_idents(
                clips.clone(),
                &mut Idents::default(),
                60.0,
                Some(&shows),
                Some(&basf),
            );

            assert_eq!(list[0].source, "Kids/1", "{list:?}");
        }
    }

    #[tokio::test]
    async fn a_programme_is_the_folder_with_its_sheet() {
        let storage = std::env::temp_dir().join(format!("noar-shows-{}", uuid::Uuid::new_v4()));
        for dir in ["Conexao/2612", "Conexao/1912", "Kids"] {
            std::fs::create_dir_all(storage.join(dir)).unwrap();
        }
        std::fs::write(
            storage.join("Conexao/tvshow.nfo"),
            "<tvshow><title>Conexao</title></tvshow>",
        )
        .unwrap();
        let clip = |path: &str| Media {
            source: storage.join(path).to_string_lossy().to_string(),
            ..Media::default()
        };
        let clips = [
            clip("Conexao/2612/Conexao 2612.program"),
            clip("Conexao/1912/Conexao 1912.program"),
            clip("Kids/Planet.mp4"),
        ];

        let shows = shows_of(&storage, clips.iter()).await;

        assert_eq!(shows[&clips[0].source], storage.join("Conexao"));
        assert_eq!(shows[&clips[1].source], storage.join("Conexao"));
        assert_eq!(shows[&clips[2].source], storage.join("Kids"));

        std::fs::remove_dir_all(storage).ok();
    }

    #[tokio::test]
    async fn only_the_newest_of_the_paths_marked() {
        let scratch = Scratch::new();
        let config = scratch.config();
        let shows = scratch.0.join("Shows");
        let program = scratch.0.join("News.program");

        // A marked folder gives the file changed last.
        let found = collect(
            &config,
            std::slice::from_ref(&shows),
            Order::ByName,
            std::slice::from_ref(&shows),
            false,
        )
        .await;
        assert_eq!(names(&found), ["Episode 1.mp4"]);

        // The others give all their clips, in the paths' order. The marked
        // folder gives its program, saved last.
        let found = collect(
            &config,
            &[scratch.0.clone(), shows.join("Episode 2.mp4")],
            Order::ByName,
            std::slice::from_ref(&scratch.0),
            false,
        )
        .await;
        assert_eq!(names(&found), ["News.program", "Episode 2.mp4"]);

        // A program's block is not a folder's newest file, and a marked
        // path that is not among the others comes after them.
        let found = collect(
            &config,
            std::slice::from_ref(&program),
            Order::ByName,
            std::slice::from_ref(&shows),
            false,
        )
        .await;
        assert_eq!(names(&found), ["News.program", "Episode 10.mp4"]);

        // Unmarked, the same folder gives every clip but the program's block.
        let found = collect(
            &config,
            &[shows.clone(), scratch.0.clone()],
            Order::ByName,
            std::slice::from_ref(&scratch.0),
            false,
        )
        .await;
        assert_eq!(
            names(&found),
            ["Episode 2.mp4", "Episode 10.mp4", "News.program"]
        );
    }

    #[tokio::test]
    async fn a_folder_airs_its_programs_and_not_their_blocks() {
        let scratch = Scratch::new();
        let config = scratch.config();
        let shows = scratch.0.join("Shows");

        // The program's folder: the program, and the videos it does not use.
        let found = collect(
            &config,
            std::slice::from_ref(&scratch.0),
            Order::ByName,
            &[],
            false,
        )
        .await;
        assert_eq!(
            names(&found),
            ["News.program", "Episode 2.mp4", "Episode 10.mp4"]
        );

        // The same with the program and the blocks' folder picked apart.
        let found = collect(
            &config,
            &[scratch.0.join("News.program"), shows.clone()],
            Order::ByName,
            &[],
            false,
        )
        .await;
        assert_eq!(
            names(&found),
            ["News.program", "Episode 2.mp4", "Episode 10.mp4"]
        );

        // A block picked by itself stays.
        let found = collect(
            &config,
            &[scratch.0.clone(), shows.join("Episode 1.mp4")],
            Order::ByName,
            &[],
            false,
        )
        .await;
        assert_eq!(
            names(&found),
            [
                "News.program",
                "Episode 2.mp4",
                "Episode 10.mp4",
                "Episode 1.mp4"
            ]
        );
    }

    #[test]
    fn ordered_list_fills_the_duration_in_source_order() {
        let list = ordered_list(clips(), 85.0);

        assert_eq!(list.len(), 3);
        assert_eq!(list[2].duration, 25.0);
        assert_eq!(sum_durations(&list), 85.0);
        let list = ordered_list(clips(), 120.0);

        assert_eq!(list.len(), 4);
        assert_eq!(list[2].duration, 30.0);
        assert_eq!(sum_durations(&list), 115.0);
    }
}
