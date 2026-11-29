//! One run of the two-way sync between a storage folder and a bucket.
//!
//! A run lists both sides and compares each file with what the last run saw
//! of it ([`SyncState`]): the side that changed it since wins. A file new on
//! one side is copied to the other; one deleted on a side is deleted on the
//! other, unless it was changed there meanwhile. Both changed: the newer one
//! wins. Files met for the first time on both sides with the same size count
//! as the same file, so connecting a folder and a bucket that already hold the
//! library copies nothing.
//!
//! Every copy lands under a hidden name and then takes its place, so the
//! playout, the Storage page and the folder watcher never see half a file.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use object_store::{
    GetOptions, ObjectStore, ObjectStoreExt, PutPayload, WriteMultipart, path::Path as Key,
};
use serde::Serialize;
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
};
use tokio_stream::StreamExt;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

/// What the last run saw of a file on both sides, once they were the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Synced {
    /// Size of the local copy, in bytes.
    pub size: u64,
    /// Last change of the local copy, Unix milliseconds.
    pub modified: i64,
    /// The bucket's tag for its copy.
    pub e_tag: String,
}

/// What the last run saw, by path below the storage folder (`/` separated).
pub type SyncState = BTreeMap<String, Synced>;

/// What a run did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "storage_sync.d.ts")]
pub struct SyncReport {
    pub uploaded: u32,
    pub downloaded: u32,
    /// Deleted here because they were deleted in the bucket.
    pub deleted_local: u32,
    /// Deleted in the bucket because they were deleted here.
    pub deleted_remote: u32,
    /// Changed on both sides: the newer copy won.
    pub conflicts: u32,
    #[ts(type = "number")]
    pub bytes_up: u64,
    #[ts(type = "number")]
    pub bytes_down: u64,
    /// Files kept the same on both sides.
    pub files: u32,
    /// Deletions held back here, because they would remove most of the
    /// files: the bucket may have been emptied or replaced by mistake.
    pub held_local: u32,
    /// Deletions held back in the bucket, for the same reason.
    pub held_remote: u32,
    /// Files that could not be copied or deleted this run, with why (the
    /// first few); the next run tries them again.
    pub failed: Vec<String>,
    /// How many files failed in all.
    pub failures: u32,
}

/// How a run behaves.
#[derive(Clone, Debug)]
pub struct SyncOptions {
    /// Carry out deletions that would remove most of the files.
    pub allow_mass_deletion: bool,
    /// Files changed more recently than this are left for the next run:
    /// they may still be being written.
    pub settle: Duration,
    /// Files larger than this go up in parts of this size.
    pub part_size: usize,
    /// Files that must stay here this run, such as the clip on air.
    pub keep_local: BTreeSet<String>,
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            allow_mass_deletion: false,
            settle: Duration::from_secs(15),
            part_size: 16 * 1024 * 1024,
            keep_local: BTreeSet::new(),
        }
    }
}

/// Up to this many failures are listed by name.
const LISTED_FAILURES: usize = 20;
/// More deletions than this, and more than half of the known files, are
/// held back unless allowed.
const MASS_DELETION_FLOOR: usize = 2;
/// Parts uploaded at the same time.
const UPLOAD_CONCURRENCY: usize = 4;
/// Read size when copying a file up.
const READ_CHUNK: usize = 1024 * 1024;

/// Why a run stopped before its end.
#[derive(Debug)]
pub enum SyncError {
    Cancelled,
    Local(io::Error),
    Remote(object_store::Error),
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "the run was stopped"),
            Self::Local(error) => write!(f, "the storage folder cannot be read: {error}"),
            Self::Remote(error) => write!(f, "the bucket cannot be listed: {error}"),
        }
    }
}

impl std::error::Error for SyncError {}

impl From<io::Error> for SyncError {
    fn from(error: io::Error) -> Self {
        Self::Local(error)
    }
}

impl From<object_store::Error> for SyncError {
    fn from(error: object_store::Error) -> Self {
        Self::Remote(error)
    }
}

#[derive(Clone, Debug)]
struct LocalFile {
    size: u64,
    modified: i64,
    /// Not changed for [`SyncOptions::settle`].
    settled: bool,
}

#[derive(Clone, Debug)]
struct RemoteFile {
    size: u64,
    modified: i64,
    /// As the bucket sends it, for conditional requests.
    raw_e_tag: Option<String>,
    /// Compared with the saved state.
    e_tag: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Upload,
    Download,
    DeleteLocal,
    DeleteRemote,
    /// Both sides hold the same file: only remember it.
    Remember,
    /// Gone on both sides: forget it.
    Forget,
}

/// The object key for `relative` below `prefix`.
pub fn object_key(prefix: &Key, relative: &str) -> Result<Key, object_store::path::Error> {
    if prefix.as_ref().is_empty() {
        Key::parse(relative)
    } else {
        Key::parse(format!("{}/{relative}", prefix.as_ref()))
    }
}

/// Files the storage folder holds only for a while, or never shares: hidden
/// ones (conversions in progress, copies coming down) and uploads that have
/// not finished.
fn is_transient(relative: &str) -> bool {
    relative.split('/').any(|part| part.starts_with('.'))
        || [".uploading", ".uploading.json", ".uploading.json.tmp"]
            .iter()
            .any(|suffix| relative.ends_with(suffix))
}

/// An empty object whose name has no extension, such as `folder/` made by
/// an S3 console: a folder, not a file.
fn is_folder_marker(relative: &str, size: u64) -> bool {
    size == 0
        && !relative
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains('.'))
}

fn unix_millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

/// The tag without quotes or weak marker, as services differ there.
fn normalize_e_tag(e_tag: &str) -> String {
    e_tag
        .trim()
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_string()
}

/// Every file of the storage folder, by relative path. Symbolic links are
/// left out: they could point outside the folder.
async fn scan_local(
    root: &Path,
    settle: Duration,
    skipped: &mut Vec<String>,
) -> io::Result<BTreeMap<String, LocalFile>> {
    let root = root.to_path_buf();
    let (files, unusable) = tokio::task::spawn_blocking(move || {
        let now = SystemTime::now();
        let mut files = BTreeMap::new();
        let mut unusable = Vec::new();
        let mut folders = vec![root.clone()];

        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                let path = entry.path();
                let Some(relative) = path
                    .strip_prefix(&root)
                    .ok()
                    .and_then(Path::to_str)
                    .map(|relative| relative.replace(std::path::MAIN_SEPARATOR, "/"))
                else {
                    unusable.push(format!("{}: the name is not UTF-8", path.display()));
                    continue;
                };
                if is_transient(&relative) || kind.is_symlink() {
                    continue;
                }
                if kind.is_dir() {
                    folders.push(path);
                } else if kind.is_file() {
                    if Key::parse(&relative).is_err() {
                        unusable.push(format!("{relative}: the name cannot be an object key"));
                        continue;
                    }
                    let metadata = entry.metadata()?;
                    let modified = metadata.modified()?;
                    files.insert(
                        relative,
                        LocalFile {
                            size: metadata.len(),
                            modified: unix_millis(modified),
                            settled: now.duration_since(modified).is_ok_and(|age| age >= settle),
                        },
                    );
                }
            }
        }

        Ok::<_, io::Error>((files, unusable))
    })
    .await
    .map_err(io::Error::other)??;
    skipped.extend(unusable);

    Ok(files)
}

/// Every object below `prefix`, by path relative to it, and the folders
/// that empty objects mark.
async fn scan_remote(
    store: &dyn ObjectStore,
    prefix: &Key,
) -> Result<(BTreeMap<String, RemoteFile>, BTreeSet<String>), object_store::Error> {
    let mut files = BTreeMap::new();
    let mut folders = BTreeSet::new();
    let mut listing = store.list((!prefix.as_ref().is_empty()).then_some(prefix));

    while let Some(object) = listing.next().await {
        let object = object?;
        let Some(parts) = object.location.prefix_match(prefix) else {
            continue;
        };
        let relative = parts
            .map(|part| part.as_ref().to_string())
            .collect::<Vec<_>>()
            .join("/");
        if relative.is_empty() || is_transient(&relative) {
            continue;
        }
        if is_folder_marker(&relative, object.size) {
            folders.insert(relative);
            continue;
        }
        let e_tag = object.e_tag.as_deref().map_or_else(
            || {
                format!(
                    "{}-{}",
                    object.size,
                    object.last_modified.timestamp_millis()
                )
            },
            normalize_e_tag,
        );
        files.insert(
            relative,
            RemoteFile {
                size: object.size,
                modified: object.last_modified.timestamp_millis(),
                raw_e_tag: object.e_tag,
                e_tag,
            },
        );
    }

    Ok((files, folders))
}

/// What to do with one path.
fn decide(
    local: Option<&LocalFile>,
    remote: Option<&RemoteFile>,
    synced: Option<&Synced>,
) -> Option<(Action, bool)> {
    let newer_wins = |local: &LocalFile, remote: &RemoteFile| {
        if local.modified >= remote.modified {
            Action::Upload
        } else {
            Action::Download
        }
    };

    let unchanged = |local: &LocalFile, synced: &Synced| {
        local.size == synced.size && local.modified == synced.modified
    };

    let action = match (local, remote, synced) {
        // Changed a moment ago: it may still be being written. A file just
        // as the last run left it is not, even if that run made it.
        (Some(local), _, synced)
            if !local.settled && !synced.is_some_and(|synced| unchanged(local, synced)) =>
        {
            return None;
        }
        (Some(local), Some(remote), Some(synced)) => {
            let local_changed = !unchanged(local, synced);
            let remote_changed = remote.e_tag != synced.e_tag;
            match (local_changed, remote_changed) {
                (false, false) => return None,
                (true, false) => Action::Upload,
                (false, true) => Action::Download,
                (true, true) if local.size == remote.size => Action::Remember,
                (true, true) => return Some((newer_wins(local, remote), true)),
            }
        }
        (Some(local), Some(remote), None) if local.size == remote.size => Action::Remember,
        (Some(local), Some(remote), None) => return Some((newer_wins(local, remote), true)),
        // Changed here after the bucket lost it: the change wins.
        (Some(local), None, Some(synced)) if !unchanged(local, synced) => Action::Upload,
        (Some(_), None, Some(_)) => Action::DeleteLocal,
        (Some(_), None, None) => Action::Upload,
        (None, Some(remote), Some(synced)) if remote.e_tag != synced.e_tag => Action::Download,
        (None, Some(_), Some(_)) => Action::DeleteRemote,
        (None, Some(_), None) => Action::Download,
        (None, None, Some(_)) => Action::Forget,
        (None, None, None) => return None,
    };

    Some((action, false))
}

/// Runs the sync once between `root` and the objects below `prefix`, and
/// brings `state` up to date. `on_file` hears of each file as it is copied.
pub async fn sync_once(
    store: &dyn ObjectStore,
    prefix: &Key,
    root: &Path,
    state: &mut SyncState,
    options: &SyncOptions,
    cancel: &CancellationToken,
    on_file: &(dyn Fn(Option<&str>) + Send + Sync),
) -> Result<SyncReport, SyncError> {
    let mut report = SyncReport::default();
    let mut skipped = Vec::new();
    let local = scan_local(root, options.settle, &mut skipped).await?;
    let (remote, folders) = scan_remote(store, prefix).await?;
    for reason in skipped {
        report.fail(reason);
    }

    let paths: BTreeSet<&String> = local
        .keys()
        .chain(remote.keys())
        .chain(state.keys())
        .collect();
    let mut plan = Vec::new();
    for path in paths {
        if let Some((action, conflict)) = decide(local.get(path), remote.get(path), state.get(path))
        {
            report.conflicts += u32::from(conflict);
            plan.push((path.clone(), action));
        }
    }

    // A side that lost most of its files at once was more likely emptied or
    // swapped by mistake than cleared on purpose.
    let known = state.len();
    let count = |wanted: Action| plan.iter().filter(|(_, action)| *action == wanted).count();
    let mass = |deletions: usize| deletions > MASS_DELETION_FLOOR && deletions * 2 > known;
    let hold_local = !options.allow_mass_deletion && mass(count(Action::DeleteLocal));
    let hold_remote = !options.allow_mass_deletion && mass(count(Action::DeleteRemote));
    if hold_local {
        report.held_local = count(Action::DeleteLocal) as u32;
    }
    if hold_remote {
        report.held_remote = count(Action::DeleteRemote) as u32;
    }

    for folder in &folders {
        let path = local_path(root, folder);
        if !path.exists()
            && let Err(error) = fs::create_dir_all(&path).await
        {
            report.fail(format!("{folder}: {error}"));
        }
    }

    for (path, action) in plan {
        if cancel.is_cancelled() {
            return Err(SyncError::Cancelled);
        }
        let result = match action {
            Action::Remember => {
                let (local, remote) = (&local[&path], &remote[&path]);
                state.insert(path.clone(), synced(local, remote));
                Ok(())
            }
            Action::Forget => {
                state.remove(&path);
                Ok(())
            }
            Action::DeleteLocal if hold_local || options.keep_local.contains(&path) => Ok(()),
            Action::DeleteRemote if hold_remote => Ok(()),
            Action::DeleteLocal => delete_local(root, &path).await.map(|()| {
                state.remove(&path);
                report.deleted_local += 1;
            }),
            Action::DeleteRemote => delete_remote(store, prefix, &path).await.map(|()| {
                state.remove(&path);
                report.deleted_remote += 1;
            }),
            Action::Upload => {
                on_file(Some(&path));
                let expected = &local[&path];
                let result = upload(store, prefix, root, &path, expected, options, cancel).await;
                result.map(|e_tag| {
                    state.insert(
                        path.clone(),
                        Synced {
                            size: expected.size,
                            modified: expected.modified,
                            e_tag,
                        },
                    );
                    report.uploaded += 1;
                    report.bytes_up += expected.size;
                })
            }
            Action::Download => {
                on_file(Some(&path));
                let wanted = &remote[&path];
                let result = download(store, prefix, root, &path, wanted, cancel).await;
                result.map(|copy| {
                    state.insert(path.clone(), synced(&copy, wanted));
                    report.downloaded += 1;
                    report.bytes_down += wanted.size;
                })
            }
        };
        on_file(None);
        match result {
            Ok(()) => {}
            Err(TransferError::Cancelled) => return Err(SyncError::Cancelled),
            Err(TransferError::Failed(reason)) => report.fail(format!("{path}: {reason}")),
        }
    }
    report.files = state.len() as u32;

    Ok(report)
}

impl SyncReport {
    fn fail(&mut self, reason: String) {
        self.failures += 1;
        if self.failed.len() < LISTED_FAILURES {
            self.failed.push(reason);
        }
    }
}

fn synced(local: &LocalFile, remote: &RemoteFile) -> Synced {
    Synced {
        size: local.size,
        modified: local.modified,
        e_tag: remote.e_tag.clone(),
    }
}

/// Where `relative`, made of checked object key parts, lies in `root`.
fn local_path(root: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

enum TransferError {
    Cancelled,
    Failed(String),
}

impl<E: std::fmt::Display> From<E> for TransferError {
    fn from(error: E) -> Self {
        Self::Failed(error.to_string())
    }
}

async fn delete_local(root: &Path, relative: &str) -> Result<(), TransferError> {
    match fs::remove_file(local_path(root, relative)).await {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

async fn delete_remote(
    store: &dyn ObjectStore,
    prefix: &Key,
    relative: &str,
) -> Result<(), TransferError> {
    match store.delete(&object_key(prefix, relative)?).await {
        Err(object_store::Error::NotFound { .. }) | Ok(()) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Copies the file up and returns the bucket's tag for it. Fails when the
/// file changed meanwhile: the next run copies it again.
async fn upload(
    store: &dyn ObjectStore,
    prefix: &Key,
    root: &Path,
    relative: &str,
    expected: &LocalFile,
    options: &SyncOptions,
    cancel: &CancellationToken,
) -> Result<String, TransferError> {
    let key = object_key(prefix, relative)?;
    let path = local_path(root, relative);
    let mut file = fs::File::open(&path).await?;

    let e_tag = if expected.size <= options.part_size as u64 {
        let mut content = Vec::with_capacity(expected.size as usize);
        file.read_to_end(&mut content).await?;
        store.put(&key, PutPayload::from(content)).await?.e_tag
    } else {
        let mut writer = WriteMultipart::new_with_chunk_size(
            store.put_multipart(&key).await?,
            options.part_size,
        );
        let mut buffer = vec![0; READ_CHUNK];
        loop {
            if cancel.is_cancelled() {
                let _ = writer.abort().await;
                return Err(TransferError::Cancelled);
            }
            let read = match file.read(&mut buffer).await {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) => {
                    let _ = writer.abort().await;
                    return Err(error.into());
                }
            };
            if let Err(error) = writer.wait_for_capacity(UPLOAD_CONCURRENCY).await {
                let _ = writer.abort().await;
                return Err(error.into());
            }
            writer.write(&buffer[..read]);
        }
        writer.finish().await?.e_tag
    };

    let metadata = fs::metadata(&path).await?;
    let modified = metadata.modified().map(unix_millis)?;
    if metadata.len() != expected.size || modified != expected.modified {
        return Err(TransferError::Failed(
            "it changed while it was copied; it is copied again next time".into(),
        ));
    }

    match e_tag {
        Some(e_tag) => Ok(normalize_e_tag(&e_tag)),
        None => {
            let object = store.head(&key).await?;
            Ok(object.e_tag.as_deref().map_or_else(
                || {
                    format!(
                        "{}-{}",
                        object.size,
                        object.last_modified.timestamp_millis()
                    )
                },
                normalize_e_tag,
            ))
        }
    }
}

/// Copies the object down under a hidden name, then puts it in place.
async fn download(
    store: &dyn ObjectStore,
    prefix: &Key,
    root: &Path,
    relative: &str,
    wanted: &RemoteFile,
    cancel: &CancellationToken,
) -> Result<LocalFile, TransferError> {
    let key = object_key(prefix, relative)?;
    let path = local_path(root, relative);
    if !path.starts_with(root) {
        return Err(TransferError::Failed(
            "it lies outside the storage folder".into(),
        ));
    }
    let parent = path.parent().unwrap_or(root);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    fs::create_dir_all(parent).await?;
    let partial = parent.join(format!(".{name}.s3-download"));

    let result = async {
        let options = GetOptions {
            if_match: wanted.raw_e_tag.clone(),
            ..GetOptions::default()
        };
        let mut stream = store.get_opts(&key, options).await?.into_stream();
        let mut file = fs::File::create(&partial).await?;
        let mut written = 0_u64;
        while let Some(chunk) = stream.next().await {
            if cancel.is_cancelled() {
                return Err(TransferError::Cancelled);
            }
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            written += chunk.len() as u64;
        }
        file.flush().await?;
        file.sync_all().await?;
        if written != wanted.size {
            return Err(TransferError::Failed(format!(
                "{written} of {} bytes came down",
                wanted.size
            )));
        }
        fs::rename(&partial, &path).await?;
        let metadata = fs::metadata(&path).await?;

        Ok(LocalFile {
            size: metadata.len(),
            modified: metadata.modified().map(unix_millis)?,
            settled: true,
        })
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_file(&partial).await;
    }

    result
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use object_store::memory::InMemory;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("noar-s3-sync-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, relative: &str, content: &[u8]) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, content).unwrap();
            // Old enough to be settled.
            let past = SystemTime::now() - Duration::from_secs(120);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(past)
                .unwrap();
        }

        fn read(&self, relative: &str) -> Option<Vec<u8>> {
            std::fs::read(self.0.join(relative)).ok()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Bucket {
        store: Arc<InMemory>,
        prefix: Key,
    }

    impl Bucket {
        fn new(prefix: &str) -> Self {
            Self {
                store: Arc::new(InMemory::new()),
                prefix: Key::parse(prefix).unwrap(),
            }
        }

        async fn put(&self, key: &str, content: &[u8]) {
            self.store
                .put(
                    &Key::parse(key).unwrap(),
                    PutPayload::from(content.to_vec()),
                )
                .await
                .unwrap();
        }

        async fn read(&self, key: &str) -> Option<Vec<u8>> {
            let object = self.store.get(&Key::parse(key).unwrap()).await.ok()?;
            Some(object.bytes().await.unwrap().to_vec())
        }

        async fn keys(&self) -> Vec<String> {
            let mut keys: Vec<String> = self
                .store
                .list(None)
                .map(|object| object.unwrap().location.to_string())
                .collect()
                .await;
            keys.sort();
            keys
        }
    }

    async fn run(
        bucket: &Bucket,
        folder: &Folder,
        state: &mut SyncState,
        options: &SyncOptions,
    ) -> SyncReport {
        sync_once(
            bucket.store.as_ref(),
            &bucket.prefix,
            &folder.0,
            state,
            options,
            &CancellationToken::new(),
            &|_| {},
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn the_first_run_brings_both_sides_together_and_the_next_copies_nothing() {
        let (bucket, folder) = (Bucket::new("channel-1"), Folder::new());
        folder.write("news/a.mp4", b"local a");
        folder.write("same.mp4", b"same");
        bucket.put("channel-1/shows/b.mp4", b"remote b").await;
        bucket.put("channel-1/same.mp4", b"SAME").await;
        // Outside the prefix: none of the channel's business.
        bucket.put("channel-2/c.mp4", b"other").await;
        let mut state = SyncState::new();

        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!((report.uploaded, report.downloaded), (1, 1), "{report:?}");
        assert_eq!(report.conflicts, 0);
        assert_eq!(report.files, 3);
        assert_eq!(
            bucket.read("channel-1/news/a.mp4").await.unwrap(),
            b"local a"
        );
        assert_eq!(folder.read("shows/b.mp4").unwrap(), b"remote b");
        assert!(folder.read("c.mp4").is_none());
        // Same name and size on both sides: taken as the same file.
        assert_eq!(folder.read("same.mp4").unwrap(), b"same");

        let again = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;
        assert_eq!(
            again,
            SyncReport {
                files: 3,
                ..SyncReport::default()
            }
        );
    }

    #[tokio::test]
    async fn the_side_that_changed_a_file_wins() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        folder.write("edited-here.mp4", b"v1");
        folder.write("edited-there.mp4", b"v1");
        let mut state = SyncState::new();
        run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        folder.write("edited-here.mp4", b"version 2");
        bucket.put("edited-there.mp4", b"version 2").await;
        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!((report.uploaded, report.downloaded), (1, 1), "{report:?}");
        assert_eq!(bucket.read("edited-here.mp4").await.unwrap(), b"version 2");
        assert_eq!(folder.read("edited-there.mp4").unwrap(), b"version 2");
    }

    #[tokio::test]
    async fn a_deletion_on_one_side_reaches_the_other() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        for name in ["a.mp4", "b.mp4", "c.mp4", "d.mp4"] {
            folder.write(name, name.as_bytes());
        }
        let mut state = SyncState::new();
        run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        std::fs::remove_file(folder.0.join("a.mp4")).unwrap();
        bucket
            .store
            .delete(&Key::parse("b.mp4").unwrap())
            .await
            .unwrap();
        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!(
            (report.deleted_remote, report.deleted_local),
            (1, 1),
            "{report:?}"
        );
        assert_eq!(bucket.keys().await, ["c.mp4", "d.mp4"]);
        assert!(folder.read("b.mp4").is_none());
        assert_eq!(state.len(), 2);
    }

    #[tokio::test]
    async fn a_change_beats_a_deletion_on_the_other_side() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        folder.write("kept.mp4", b"v1");
        let mut state = SyncState::new();
        run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        bucket
            .store
            .delete(&Key::parse("kept.mp4").unwrap())
            .await
            .unwrap();
        folder.write("kept.mp4", b"version 2");
        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!(report.uploaded, 1, "{report:?}");
        assert_eq!(bucket.read("kept.mp4").await.unwrap(), b"version 2");
    }

    #[tokio::test]
    async fn changed_on_both_sides_the_newer_copy_wins() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        folder.write("clip.mp4", b"v1");
        let mut state = SyncState::new();
        run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        // Here two minutes ago, in the bucket now.
        folder.write("clip.mp4", b"local v2");
        bucket.put("clip.mp4", b"remote version 2").await;
        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!((report.conflicts, report.downloaded), (1, 1), "{report:?}");
        assert_eq!(folder.read("clip.mp4").unwrap(), b"remote version 2");
    }

    #[tokio::test]
    async fn an_emptied_bucket_does_not_empty_the_storage_unless_allowed() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        for name in ["a.mp4", "b.mp4", "c.mp4", "d.mp4"] {
            folder.write(name, name.as_bytes());
        }
        let mut state = SyncState::new();
        run(&bucket, &folder, &mut state, &SyncOptions::default()).await;
        for key in bucket.keys().await {
            bucket
                .store
                .delete(&Key::parse(key).unwrap())
                .await
                .unwrap();
        }

        let held = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;
        assert_eq!((held.held_local, held.deleted_local), (4, 0), "{held:?}");
        assert!(folder.read("a.mp4").is_some());
        assert_eq!(state.len(), 4, "they are still known, to delete later");

        let allowed = SyncOptions {
            allow_mass_deletion: true,
            ..SyncOptions::default()
        };
        let report = run(&bucket, &folder, &mut state, &allowed).await;
        assert_eq!(report.deleted_local, 4, "{report:?}");
        assert!(folder.read("a.mp4").is_none());
    }

    #[tokio::test]
    async fn the_clip_on_air_is_not_deleted() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        folder.write("on-air.mp4", b"x");
        folder.write("other.mp4", b"y");
        let mut state = SyncState::new();
        run(&bucket, &folder, &mut state, &SyncOptions::default()).await;
        bucket
            .store
            .delete(&Key::parse("on-air.mp4").unwrap())
            .await
            .unwrap();

        let options = SyncOptions {
            keep_local: BTreeSet::from(["on-air.mp4".to_string()]),
            ..SyncOptions::default()
        };
        let report = run(&bucket, &folder, &mut state, &options).await;
        assert_eq!(report.deleted_local, 0, "{report:?}");
        assert!(folder.read("on-air.mp4").is_some());

        let later = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;
        assert_eq!(later.deleted_local, 1, "{later:?}");
    }

    #[tokio::test]
    async fn hidden_unfinished_and_fresh_files_stay_out() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        folder.write(".converting/a.mp4", b"x");
        folder.write(".b.converting.mp4", b"x");
        folder.write("c.mp4.uploading", b"x");
        folder.write("c.mp4.uploading.json", b"{}");
        // Still being written.
        std::fs::write(folder.0.join("fresh.mp4"), b"x").unwrap();
        bucket.put(".secret/key.txt", b"x").await;
        let mut state = SyncState::new();

        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!(report, SyncReport::default());
        assert_eq!(bucket.keys().await, [".secret/key.txt"]);
        assert!(folder.read(".secret/key.txt").is_none());
    }

    #[tokio::test]
    async fn a_file_just_copied_down_goes_when_the_bucket_deletes_it() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        bucket.put("promo.mp4", b"x").await;
        let mut state = SyncState::new();
        let first = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;
        assert_eq!(first.downloaded, 1, "{first:?}");

        // Seconds later, before the copy is old enough to count as settled.
        bucket
            .store
            .delete(&Key::parse("promo.mp4").unwrap())
            .await
            .unwrap();
        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!(report.deleted_local, 1, "{report:?}");
        assert!(folder.read("promo.mp4").is_none());
    }

    #[tokio::test]
    async fn an_empty_folder_object_becomes_a_folder() {
        let (bucket, folder) = (Bucket::new(""), Folder::new());
        // What an S3 console makes for "Create folder".
        bucket.put("Promos/", b"").await;
        let mut state = SyncState::new();

        let report = run(&bucket, &folder, &mut state, &SyncOptions::default()).await;

        assert_eq!(report.downloaded, 0, "{report:?}");
        assert!(folder.0.join("Promos").is_dir());
        assert!(state.is_empty());
    }

    #[tokio::test]
    async fn large_files_go_up_in_parts() {
        let (bucket, folder) = (Bucket::new("library"), Folder::new());
        let content: Vec<u8> = (0..10_000).map(|index| (index % 251) as u8).collect();
        folder.write("film.mkv", &content);
        let options = SyncOptions {
            part_size: 1024,
            ..SyncOptions::default()
        };
        let mut state = SyncState::new();

        let report = run(&bucket, &folder, &mut state, &options).await;

        assert_eq!(report.uploaded, 1, "{report:?}");
        assert_eq!(report.bytes_up, 10_000);
        assert_eq!(bucket.read("library/film.mkv").await.unwrap(), content);
        let again = run(&bucket, &folder, &mut state, &options).await;
        assert_eq!(again.uploaded, 0, "{again:?}");
    }

    #[test]
    fn keys_stay_inside_the_prefix() {
        let prefix = Key::parse("tv/channel-1").unwrap();

        assert_eq!(
            object_key(&prefix, "news/a.mp4").unwrap().as_ref(),
            "tv/channel-1/news/a.mp4"
        );
        assert_eq!(
            object_key(&Key::default(), "a b%#.mp4").unwrap().as_ref(),
            "a b%#.mp4"
        );
        for unsafe_path in [
            "../a.mp4",
            "news/../../a.mp4",
            "./a.mp4",
            "a//b.mp4",
            "a\nb.mp4",
        ] {
            assert!(object_key(&prefix, unsafe_path).is_err(), "{unsafe_path}");
        }
    }
}
