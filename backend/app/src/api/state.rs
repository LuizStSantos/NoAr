use std::sync::Arc;

use sqlx::sqlite::SqlitePool;
use tokio::sync::{Mutex, RwLock};
use tokio_util::sync::CancellationToken;

use crate::{
    api::file_access::FileAccessState,
    file::s3::service::StorageSync,
    player::controller::ChannelController,
    sse::{SseAuthState, broadcast::Broadcaster},
    utils::{mail::MailQueue, system::SystemStat},
};

#[derive(Clone)]
pub struct AppState {
    pub auth_state: Arc<SseAuthState>,
    pub broadcaster: Arc<Broadcaster>,
    pub controller: Arc<RwLock<ChannelController>>,
    pub file_access: Arc<FileAccessState>,
    pub mail_queues: Arc<Mutex<Vec<Arc<Mutex<MailQueue>>>>>,
    pub pool: SqlitePool,
    pub shutdown: CancellationToken,
    /// The channels' S3 storage syncs.
    pub storage_sync: Arc<StorageSync>,
    pub system: SystemStat,
}
