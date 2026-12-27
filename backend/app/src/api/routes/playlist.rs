use std::path::PathBuf;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::NaiveDate;
use protect_axum::authorities::AuthDetails;
use serde::Deserialize;

use crate::{
    api::{
        routes::{AuthUser, DateObj, PathsObj, ensure_any_authority},
        state::AppState,
    },
    db::models::Role,
    player::utils::JsonPlaylist,
    utils::{
        episodes::{ProgramEpisodes, program_episodes},
        errors::ServiceError,
        generator::GenerateRequest,
        playlist::{
            delete_playlist, generate_playlist, inside_storage, read_playlist, write_playlist,
        },
        xmltv::{ClipProgramme, ClipQuery, clip_programmes},
    },
};

/// #### NoAr Playlist Operations
///
/// **Get playlist**
///
/// ```BASH
/// curl -X GET http://127.0.0.1:8787/api/playlist/1?date=2022-06-20
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn get_playlist(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Query(obj): Query<DateObj>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<JsonPlaylist>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    let config = manager.config.read().await.clone();

    match read_playlist(&config, obj.date).await {
        Ok(playlist) => Ok(Json(playlist)),
        Err(e) => Err(e),
    }
}

/// **Program names of playlist clips**
///
/// Tells which guide programme each clip belongs to, so the player can group
/// a playlist the way the XMLTV guide shows it, unsaved changes included.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1/programs -H 'Content-Type: application/json'
/// -d '[{"source": "/data/media/1/Show/ep1.mp4", "ad": false}]' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn playlist_programs(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(clips): Json<Vec<ClipQuery>>,
) -> Result<Json<Vec<ClipProgramme>>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    let config = manager.config.read().await.clone();

    Ok(Json(clip_programmes(&config, clips).await))
}

/// **Save playlist**
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// --data "{<JSON playlist data>}"
/// ```
pub async fn save_playlist(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(data): Json<JsonPlaylist>,
) -> Result<Json<String>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    let config = manager.config.read().await.clone();
    let mut data = data;

    // Marks of single entries are checked like the video's own.
    for item in &mut data.program {
        if let Some(marks) = item.marks.take() {
            let marks = marks.validated()?;

            item.marks = (!marks.is_empty()).then_some(marks);
        }
    }

    match write_playlist(&config, data).await {
        Ok(res) => Ok(Json(res)),
        Err(e) => Err(e),
    }
}

/// **Generate Playlist**
///
/// A new playlist will be generated and response.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1/generate/2022-06-20
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// --data '{ "paths": [<list of paths>], "shuffle": true }' # <- data is optional
/// ```
///
/// With `"draft": true` the playlist is only returned, not saved, so it can
/// be reviewed (and saved like any edit) even when the day has a playlist.
///
/// Or with template:
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1/generate/2023-00-05
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// --data '{"template": {"sources": [\
///            {"start": "00:00:00", "duration": "10:00:00", "shuffle": true, "paths": ["path/1", "path/2"]}, \
///            {"start": "10:00:00", "duration": "14:00:00", "shuffle": false, "paths": ["path/3", "path/4"]}]}}'
/// ```
pub async fn gen_playlist(
    State(state): State<AppState>,
    Path((id, date)): Path<(i32, String)>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(obj): Json<PathsObj>,
) -> Result<Json<JsonPlaylist>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    // The request is the generator's own: the channel on air keeps its
    // configuration, its list and its place in it.
    let storage_root = manager.config.read().await.channel.storage.clone();
    let as_paths = |paths: &[String]| -> Vec<PathBuf> { paths.iter().map(PathBuf::from).collect() };
    let request = GenerateRequest {
        dates: vec![date],
        template: obj.template,
        paths: inside_storage(
            &storage_root,
            &as_paths(obj.paths.as_deref().unwrap_or_default()),
        )?,
        idents: inside_storage(&storage_root, &as_paths(&obj.idents))?,
        shuffle: obj.shuffle,
        newest: obj.newest,
        latest: inside_storage(&storage_root, &as_paths(&obj.latest))?,
        apart: obj.apart,
    };

    match generate_playlist(manager, request, !obj.draft).await {
        Ok(playlist) => Ok(Json(playlist)),
        Err(e) => Err(e),
    }
}

/// **Delete Playlist**
///
/// ```BASH
/// curl -X DELETE http://127.0.0.1:8787/api/playlist/1/2022-06-20
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
/// ```
pub async fn del_playlist(
    State(state): State<AppState>,
    Path((id, date)): Path<(i32, String)>,
    user: AuthUser,
    details: AuthDetails<Role>,
) -> Result<Json<String>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;

    let config = manager.config.read().await.clone();

    match delete_playlist(&config, &date).await {
        Ok(m) => Ok(Json(m)),
        Err(e) => Err(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct EpisodesQuery {
    /// Program folder, relative to the storage.
    folder: String,
    /// Day being edited, `YYYY-MM-DD`.
    date: String,
    /// The folder's last clip in that day, when it already has one.
    after: Option<String>,
}

/// **Program episodes**
///
/// The videos of a program folder in episode order, the last one that aired
/// and the index of the next one, to add a program to a playlist.
///
/// ```BASH
/// curl -X POST http://127.0.0.1:8787/api/playlist/1/episodes \
/// -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>' \
/// --data '{ "folder": "Sucesso no Campo", "date": "2026-10-19" }'
/// ```
pub async fn get_program_episodes(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    user: AuthUser,
    details: AuthDetails<Role>,
    Json(query): Json<EpisodesQuery>,
) -> Result<Json<ProgramEpisodes>, ServiceError> {
    ensure_any_authority(
        &details,
        &[&Role::GlobalAdmin, &Role::ChannelAdmin, &Role::User],
    )?;
    user.ensure_channel_or_admin(id)?;

    let date = NaiveDate::parse_from_str(&query.date, "%Y-%m-%d")
        .map_err(|_| ServiceError::BadRequest(format!("Invalid date: {}", query.date)))?;
    let manager = {
        let guard = state.controller.read().await;
        guard.get(id)
    }
    .ok_or_else(|| ServiceError::BadRequest(format!("Channel {id} not found!")))?;
    let config = manager.config.read().await.clone();

    Ok(Json(
        program_episodes(&config, &query.folder, date, query.after.as_deref()).await?,
    ))
}
