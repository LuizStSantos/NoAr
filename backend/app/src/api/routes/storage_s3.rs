//! A channel's S3 storage: the bucket folder its storage is kept the same
//! as, a test of those settings, a run on demand and how the sync is doing.
//! The secret key is written only: it never comes back.

use std::{path::Path as FsPath, time::Duration};

use axum::{
    Json,
    extract::{Path, State},
};
use protect_axum::authorities::AuthDetails;
use serde::{Deserialize, Serialize};
use tokio_stream::StreamExt;

use crate::{
    api::{
        routes::{AuthUser, ensure_any_authority},
        state::AppState,
    },
    db::{handles, models::Role},
    file::s3::{S3Settings, service::SyncStatus},
    player::controller::ChannelManager,
    utils::errors::ServiceError,
};

/// The most objects a test lists.
const TEST_LISTING: usize = 1000;
/// How long a test may take.
const TEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Serialize)]
pub struct S3Storage {
    settings: S3Settings,
    status: SyncStatus,
}

#[derive(Debug, Default, Deserialize)]
pub struct RunRequest {
    /// Carry out the deletions the last run held back.
    #[serde(default)]
    allow_deletions: bool,
}

#[derive(Debug, Serialize)]
pub struct TestResult {
    /// Objects found in the bucket folder, up to 1000.
    objects: usize,
    /// There are more than that.
    more: bool,
}

async fn channel_manager(
    state: &AppState,
    id: i32,
    user: &AuthUser,
    details: &AuthDetails<Role>,
) -> Result<ChannelManager, ServiceError> {
    ensure_any_authority(details, &[&Role::GlobalAdmin, &Role::ChannelAdmin])?;
    user.ensure_channel_or_admin(id)?;

    let guard = state.controller.read().await;
    guard
        .get(id)
        .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))
}

/// `settings` with the saved secret key when none was typed.
async fn with_saved_secret(
    state: &AppState,
    id: i32,
    settings: S3Settings,
) -> Result<S3Settings, ServiceError> {
    let mut settings = settings.normalized();
    if settings.secret_access_key.is_empty() {
        settings.secret_access_key = handles::select_storage_s3(&state.pool, id)
            .await?
            .map(|row| row.secret_access_key)
            .unwrap_or_default();
    }

    Ok(settings)
}

async fn current(state: &AppState, id: i32) -> Result<S3Storage, ServiceError> {
    let settings = handles::select_storage_s3(&state.pool, id)
        .await?
        .map(S3Settings::from_row)
        .unwrap_or_default();

    Ok(S3Storage {
        settings,
        status: state.storage_sync.status(id),
    })
}

/// Two channels whose storage folders hold one another would each take the
/// other's changes for their own.
async fn ensure_own_folder(state: &AppState, manager: &ChannelManager) -> Result<(), ServiceError> {
    let storage = manager.channel.lock().await.storage.clone();
    let others = state.controller.read().await.managers.clone();
    let synced = handles::select_storage_s3_channels(&state.pool).await?;

    for other in others
        .iter()
        .filter(|other| other.id != manager.id && synced.contains(&other.id))
    {
        let theirs = other.channel.lock().await.storage.clone();
        let (mine, theirs) = (FsPath::new(&storage), FsPath::new(&theirs));
        if mine.starts_with(theirs) || theirs.starts_with(mine) {
            return Err(ServiceError::BadRequest(format!(
                "Channel {} already keeps this storage folder in S3",
                other.id
            )));
        }
    }

    Ok(())
}

/// **The channel's S3 storage settings and sync**
///
/// ```BASH
/// curl http://127.0.0.1:8787/api/storage/s3/1 -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_storage_s3(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<S3Storage>, ServiceError> {
    channel_manager(&state, id, &user, &details).await?;

    Ok(Json(current(&state, id).await?))
}

/// **Save the channel's S3 storage settings**
///
/// An empty `secret_access_key` keeps the saved one. The sync starts again
/// with the new settings.
///
/// ```BASH
/// curl -X PUT http://127.0.0.1:8787/api/storage/s3/1 -H 'Content-Type: application/json' \
/// -d '{"enabled": true, "endpoint": "https://s3.example.com", "region": "us-east-1",
///     "bucket": "media", "prefix": "channel-1", "access_key_id": "<KEY>",
///     "secret_access_key": "<SECRET>", "path_style": true, "interval_minutes": 5}' \
/// -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn update_storage_s3(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<S3Settings>,
) -> Result<Json<S3Storage>, ServiceError> {
    let manager = channel_manager(&state, id, &user, &details).await?;
    let settings = with_saved_secret(&state, id, data).await?;
    settings.validate().map_err(ServiceError::BadRequest)?;
    if settings.enabled {
        ensure_own_folder(&state, &manager).await?;
    }

    let secret = settings.secret_access_key.clone();
    handles::update_storage_s3(&state.pool, id, &settings.to_row(secret)).await?;
    state.storage_sync.restart(&manager).await;

    Ok(Json(current(&state, id).await?))
}

/// **Test S3 storage settings before saving them**
///
/// Lists the bucket folder. An empty `secret_access_key` uses the saved one.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/storage/s3/1/test -H 'Content-Type: application/json' \
/// -d '{"enabled": true, "bucket": "media", ...}' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn test_storage_s3(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<S3Settings>,
) -> Result<Json<TestResult>, ServiceError> {
    channel_manager(&state, id, &user, &details).await?;
    let settings = S3Settings {
        enabled: true,
        ..with_saved_secret(&state, id, data).await?
    };
    settings.validate().map_err(ServiceError::BadRequest)?;
    let store = settings.store().map_err(ServiceError::BadRequest)?;
    let prefix = settings.prefix_key().map_err(ServiceError::BadRequest)?;

    let listing = async {
        let mut objects = store.list((!prefix.as_ref().is_empty()).then_some(&prefix));
        let mut count = 0;
        while let Some(object) = objects.next().await {
            object?;
            count += 1;
            if count > TEST_LISTING {
                break;
            }
        }
        Ok::<_, object_store::Error>(count)
    };
    let count = tokio::time::timeout(TEST_TIMEOUT, listing)
        .await
        .map_err(|_| {
            ServiceError::BadRequest(format!(
                "The bucket did not answer within {} s",
                TEST_TIMEOUT.as_secs()
            ))
        })?
        .map_err(|error| {
            ServiceError::BadRequest(format!("The bucket cannot be listed: {error}"))
        })?;

    Ok(Json(TestResult {
        objects: count.min(TEST_LISTING),
        more: count > TEST_LISTING,
    }))
}

/// **Run the channel's S3 sync now**
///
/// `allow_deletions` carries out the deletions the last run held back
/// because they would remove most files.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/storage/s3/1/run -H 'Content-Type: application/json' \
/// -d '{"allow_deletions": false}' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn run_storage_s3(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<RunRequest>,
) -> Result<Json<SyncStatus>, ServiceError> {
    channel_manager(&state, id, &user, &details).await?;
    if !state.storage_sync.run_now(id, data.allow_deletions) {
        return Err(ServiceError::Conflict(
            "The S3 storage sync is off for this channel".to_string(),
        ));
    }

    Ok(Json(state.storage_sync.status(id)))
}
