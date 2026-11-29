//! A channel's S3 storage settings (`storage_s3`) and what its sync last
//! saw of each file (`storage_s3_state`).

use sqlx::sqlite::SqlitePool;

use crate::{
    db::models::StorageS3,
    file::s3::{SyncState, Synced},
    utils::errors::ProcessError,
};

/// The channel's S3 settings, if any were saved.
pub async fn select_storage_s3(
    pool: &SqlitePool,
    channel: i32,
) -> Result<Option<StorageS3>, ProcessError> {
    const QUERY: &str = "SELECT enabled, endpoint, region, bucket, prefix, access_key_id,
        secret_access_key, path_style, interval_minutes FROM storage_s3 WHERE channel_id = $1";

    Ok(sqlx::query_as(QUERY)
        .bind(channel)
        .fetch_optional(pool)
        .await?)
}

/// The channels with S3 settings switched on.
pub async fn select_storage_s3_channels(pool: &SqlitePool) -> Result<Vec<i32>, ProcessError> {
    Ok(sqlx::query_scalar(
        "SELECT channel_id FROM storage_s3 WHERE enabled = 1 ORDER BY channel_id",
    )
    .fetch_all(pool)
    .await?)
}

/// Saves the channel's S3 settings.
pub async fn update_storage_s3(
    pool: &SqlitePool,
    channel: i32,
    settings: &StorageS3,
) -> Result<(), ProcessError> {
    const QUERY: &str = "INSERT INTO storage_s3 (channel_id, enabled, endpoint, region, bucket,
            prefix, access_key_id, secret_access_key, path_style, interval_minutes)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        ON CONFLICT (channel_id) DO UPDATE SET enabled = excluded.enabled,
            endpoint = excluded.endpoint, region = excluded.region, bucket = excluded.bucket,
            prefix = excluded.prefix, access_key_id = excluded.access_key_id,
            secret_access_key = excluded.secret_access_key, path_style = excluded.path_style,
            interval_minutes = excluded.interval_minutes";

    sqlx::query(QUERY)
        .bind(channel)
        .bind(settings.enabled)
        .bind(&settings.endpoint)
        .bind(&settings.region)
        .bind(&settings.bucket)
        .bind(&settings.prefix)
        .bind(&settings.access_key_id)
        .bind(&settings.secret_access_key)
        .bind(settings.path_style)
        .bind(settings.interval_minutes)
        .execute(pool)
        .await?;

    Ok(())
}

/// What the sync last saw of each file of `target`, the bucket folder the
/// channel syncs with.
pub async fn select_storage_s3_state(
    pool: &SqlitePool,
    channel: i32,
    target: &str,
) -> Result<SyncState, ProcessError> {
    let rows: Vec<(String, i64, i64, String)> = sqlx::query_as(
        "SELECT path, size, modified, e_tag FROM storage_s3_state
            WHERE channel_id = $1 AND target = $2",
    )
    .bind(channel)
    .bind(target)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(path, size, modified, e_tag)| {
            (
                path,
                Synced {
                    size: size.max(0) as u64,
                    modified,
                    e_tag,
                },
            )
        })
        .collect())
}

/// Saves `after` as what the sync saw of `target`, writing only what
/// changed since `before`. Rows of another bucket folder go.
pub async fn update_storage_s3_state(
    pool: &SqlitePool,
    channel: i32,
    target: &str,
    before: &SyncState,
    after: &SyncState,
) -> Result<(), ProcessError> {
    let mut transaction = pool.begin().await?;

    sqlx::query("DELETE FROM storage_s3_state WHERE channel_id = $1 AND target <> $2")
        .bind(channel)
        .bind(target)
        .execute(&mut *transaction)
        .await?;
    for path in before.keys().filter(|path| !after.contains_key(*path)) {
        sqlx::query("DELETE FROM storage_s3_state WHERE channel_id = $1 AND path = $2")
            .bind(channel)
            .bind(path)
            .execute(&mut *transaction)
            .await?;
    }
    for (path, synced) in after
        .iter()
        .filter(|(path, synced)| before.get(*path) != Some(synced))
    {
        sqlx::query(
            "INSERT INTO storage_s3_state (channel_id, target, path, size, modified, e_tag)
                VALUES ($1, $2, $3, $4, $5, $6)
                ON CONFLICT (channel_id, path) DO UPDATE SET target = excluded.target,
                    size = excluded.size, modified = excluded.modified, e_tag = excluded.e_tag",
        )
        .bind(channel)
        .bind(target)
        .bind(path)
        .bind(synced.size as i64)
        .bind(synced.modified)
        .bind(&synced.e_tag)
        .execute(&mut *transaction)
        .await?;
    }

    transaction.commit().await?;

    Ok(())
}
