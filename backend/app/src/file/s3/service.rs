//! Runs the S3 sync of each channel in the background, one run at a time
//! per channel, every few minutes and when asked.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex as StdMutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use log::*;
use serde::Serialize;
use sqlx::sqlite::SqlitePool;
use tokio::{sync::Notify, task::JoinHandle};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::{S3Settings, SyncOptions, SyncReport, sync_once};
use crate::{db::handles, player::controller::ChannelManager, utils::errors::ProcessError};

/// After a change in the Storage page, the next run waits this long: the
/// sync leaves files alone for a while after they change.
const AFTER_CHANGE: Duration = Duration::from_secs(20);
/// The clips that the sync never deletes here: the one on air and these
/// many after it.
const CLIPS_KEPT_AHEAD: usize = 2;
/// How long a stopped run may take to put its last copy away and remember
/// what it did.
const STOP_GRACE: Duration = Duration::from_secs(10);

/// How a channel's sync is doing.
#[derive(Clone, Debug, Default, Serialize, TS)]
#[ts(export, export_to = "storage_sync.d.ts")]
pub struct SyncStatus {
    pub enabled: bool,
    pub running: bool,
    /// The file being copied, below the storage folder.
    pub current: Option<String>,
    /// Unix milliseconds.
    #[ts(type = "number | null")]
    pub last_started: Option<i64>,
    #[ts(type = "number | null")]
    pub last_finished: Option<i64>,
    #[ts(type = "number | null")]
    pub next_run: Option<i64>,
    /// What the last finished run did.
    pub report: Option<SyncReport>,
    /// Why the last run could not be done.
    pub error: Option<String>,
}

struct ChannelSync {
    status: Arc<StdMutex<SyncStatus>>,
    wake: Arc<Notify>,
    next_run: Arc<StdMutex<Instant>>,
    allow_mass_deletion: Arc<AtomicBool>,
    cancel: CancellationToken,
    task: JoinHandle<()>,
}

/// The background syncs of all channels.
pub struct StorageSync {
    pool: SqlitePool,
    shutdown: CancellationToken,
    channels: StdMutex<HashMap<i32, ChannelSync>>,
}

fn unix_millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

fn lock<T>(mutex: &StdMutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The settings of `channel` with their secret key, as the sync uses them.
pub async fn saved_settings(
    pool: &SqlitePool,
    channel: i32,
) -> Result<Option<S3Settings>, ProcessError> {
    Ok(handles::select_storage_s3(pool, channel).await?.map(|row| {
        let secret = row.secret_access_key.clone();
        S3Settings {
            secret_access_key: secret,
            ..S3Settings::from_row(row)
        }
    }))
}

impl StorageSync {
    pub fn new(pool: SqlitePool, shutdown: CancellationToken) -> Arc<Self> {
        Arc::new(Self {
            pool,
            shutdown,
            channels: StdMutex::new(HashMap::new()),
        })
    }

    /// Starts the sync of every channel that has it on.
    pub async fn start_all(&self, managers: &[ChannelManager]) {
        let enabled = match handles::select_storage_s3_channels(&self.pool).await {
            Ok(enabled) => enabled,
            Err(error) => {
                error!("S3 storage sync cannot start: {error}");
                return;
            }
        };
        for manager in managers
            .iter()
            .filter(|manager| enabled.contains(&manager.id))
        {
            self.restart(manager).await;
        }
    }

    /// Starts the channel's sync again with its saved settings, or stops it
    /// when they are off.
    pub async fn restart(&self, manager: &ChannelManager) {
        self.stop(manager.id).await;
        let settings = match saved_settings(&self.pool, manager.id).await {
            Ok(Some(settings)) if settings.enabled => settings,
            Ok(_) => return,
            Err(error) => {
                error!(channel = manager.id; "S3 storage sync cannot start: {error}");
                return;
            }
        };

        let status = Arc::new(StdMutex::new(SyncStatus {
            enabled: true,
            ..SyncStatus::default()
        }));
        let wake = Arc::new(Notify::new());
        let next_run = Arc::new(StdMutex::new(Instant::now()));
        let allow_mass_deletion = Arc::new(AtomicBool::new(false));
        let cancel = self.shutdown.child_token();
        let worker = Worker {
            pool: self.pool.clone(),
            manager: manager.clone(),
            settings,
            status: status.clone(),
            wake: wake.clone(),
            next_run: next_run.clone(),
            allow_mass_deletion: allow_mass_deletion.clone(),
            cancel: cancel.clone(),
        };
        let task = tokio::spawn(worker.run());

        lock(&self.channels).insert(
            manager.id,
            ChannelSync {
                status,
                wake,
                next_run,
                allow_mass_deletion,
                cancel,
                task,
            },
        );
    }

    /// Stops the channel's sync, in the middle of a copy if need be: the
    /// copy is thrown away and made again next time. A run stopping saves
    /// what it did first; one that takes too long is ended.
    pub async fn stop(&self, channel: i32) {
        let Some(sync) = lock(&self.channels).remove(&channel) else {
            return;
        };
        sync.cancel.cancel();
        let mut task = sync.task;
        if tokio::time::timeout(STOP_GRACE, &mut task).await.is_err() {
            task.abort();
        }
    }

    /// Runs the channel's sync now. `allow_mass_deletion` carries out the
    /// deletions the last run held back.
    pub fn run_now(&self, channel: i32, allow_mass_deletion: bool) -> bool {
        let channels = lock(&self.channels);
        let Some(sync) = channels.get(&channel) else {
            return false;
        };
        if allow_mass_deletion {
            sync.allow_mass_deletion.store(true, Ordering::Release);
        }
        *lock(&sync.next_run) = Instant::now();
        sync.wake.notify_one();

        true
    }

    /// The storage changed: the sync runs soon, once the files settled.
    pub fn changed(&self, channel: i32) {
        if let Some(sync) = lock(&self.channels).get(&channel) {
            let soon = Instant::now() + AFTER_CHANGE;
            let mut next_run = lock(&sync.next_run);
            if soon < *next_run {
                *next_run = soon;
                sync.wake.notify_one();
            }
        }
    }

    pub fn status(&self, channel: i32) -> SyncStatus {
        lock(&self.channels)
            .get(&channel)
            .map(|sync| lock(&sync.status).clone())
            .unwrap_or_default()
    }
}

struct Worker {
    pool: SqlitePool,
    manager: ChannelManager,
    settings: S3Settings,
    status: Arc<StdMutex<SyncStatus>>,
    wake: Arc<Notify>,
    next_run: Arc<StdMutex<Instant>>,
    allow_mass_deletion: Arc<AtomicBool>,
    cancel: CancellationToken,
}

impl Worker {
    async fn run(self) {
        let interval = Duration::from_secs(u64::from(self.settings.interval_minutes) * 60);

        loop {
            let at = *lock(&self.next_run);
            lock(&self.status).next_run = Some(unix_millis(
                SystemTime::now() + at.saturating_duration_since(Instant::now()),
            ));
            tokio::select! {
                () = self.cancel.cancelled() => return,
                () = self.wake.notified() => continue,
                () = tokio::time::sleep_until(at.into()) => {}
            }

            self.run_once().await;
            if self.cancel.is_cancelled() {
                return;
            }
            // Asked again during the run: that time stays.
            let mut next_run = lock(&self.next_run);
            if *next_run <= at {
                *next_run = Instant::now() + interval;
            }
        }
    }

    async fn run_once(&self) {
        let channel = self.manager.id;
        {
            let mut status = lock(&self.status);
            status.running = true;
            status.last_started = Some(unix_millis(SystemTime::now()));
            status.next_run = None;
        }

        let result = self.sync().await;
        let mut status = lock(&self.status);
        status.running = false;
        status.current = None;
        status.last_finished = Some(unix_millis(SystemTime::now()));
        match result {
            Ok(report) => {
                let changed = report.uploaded
                    + report.downloaded
                    + report.deleted_local
                    + report.deleted_remote;
                if changed > 0 {
                    info!(channel = channel;
                        "S3 storage sync: {} up, {} down, {} deleted here, {} deleted in the bucket",
                        report.uploaded, report.downloaded, report.deleted_local, report.deleted_remote
                    );
                }
                if report.held_local + report.held_remote > 0 {
                    warn!(channel = channel;
                        "S3 storage sync held back {} deletions here and {} in the bucket: they would remove most files. Settings › S3 storage applies them",
                        report.held_local, report.held_remote
                    );
                }
                if report.failures > 0 {
                    warn!(channel = channel;
                        "S3 storage sync: {} files could not be copied or deleted, such as {}",
                        report.failures,
                        report.failed.first().map_or("", String::as_str)
                    );
                }
                status.report = Some(report);
                status.error = None;
            }
            // Stopped for new settings or a deleted channel: nothing failed.
            Err(_) if self.cancel.is_cancelled() => {}
            Err(error) => {
                error!(channel = channel; "S3 storage sync: {error}");
                status.error = Some(error);
            }
        }
    }

    async fn sync(&self) -> Result<SyncReport, String> {
        let channel = self.manager.id;
        let root = PathBuf::from(self.manager.channel.lock().await.storage.clone());
        // An unmounted storage would look as if every file had been deleted.
        if !root.is_dir() {
            return Err(format!("the storage folder {} is missing", root.display()));
        }
        let store = self.settings.store()?;
        let prefix = self.settings.prefix_key()?;
        // The state describes this bucket folder and this storage folder:
        // either one changed, the sync starts over instead of taking the
        // files of the other one for deleted.
        let target = format!("{}|{}", self.settings.target(), root.display());
        let before = handles::select_storage_s3_state(&self.pool, channel, &target)
            .await
            .map_err(|error| error.to_string())?;
        let mut state = before.clone();
        let options = SyncOptions {
            allow_mass_deletion: self.allow_mass_deletion.swap(false, Ordering::AcqRel),
            keep_local: self.on_air(&root).await,
            ..SyncOptions::default()
        };
        let status = self.status.clone();
        let on_file = move |file: Option<&str>| lock(&status).current = file.map(str::to_string);

        let result = sync_once(
            store.as_ref(),
            &prefix,
            &root,
            &mut state,
            &options,
            &self.cancel,
            &on_file,
        )
        .await;
        // What was copied before a stop is remembered too.
        handles::update_storage_s3_state(&self.pool, channel, &target, &before, &state)
            .await
            .map_err(|error| error.to_string())?;

        result.map_err(|error| error.to_string())
    }

    /// The clip on air and the next ones, below the storage folder.
    async fn on_air(&self, root: &Path) -> BTreeSet<String> {
        let mut sources = Vec::new();
        if let Some(media) = self.manager.current_media.lock().await.as_ref() {
            sources.push(media.source.clone());
        }
        let index = self.manager.current_index.load(Ordering::Acquire);
        sources.extend(
            self.manager
                .current_list
                .lock()
                .await
                .iter()
                .skip(index)
                .take(CLIPS_KEPT_AHEAD + 1)
                .map(|media| media.source.clone()),
        );

        sources
            .iter()
            .filter_map(|source| {
                Path::new(source)
                    .strip_prefix(root)
                    .ok()?
                    .to_str()
                    .map(|relative| relative.replace(std::path::MAIN_SEPARATOR, "/"))
            })
            .collect()
    }
}
