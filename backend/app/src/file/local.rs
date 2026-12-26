use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    time::UNIX_EPOCH,
};

#[cfg(target_family = "unix")]
use std::os::unix::fs::MetadataExt;

use async_walkdir::WalkDir;
use axum::extract::Multipart;
use lexical_sort::{PathSort, natural_lexical_cmp};
use log::*;
use rand::seq::SliceRandom;
use tokio::{
    fs,
    sync::{Mutex, RwLock},
    task::JoinHandle,
};
use tokio_stream::StreamExt;

use crate::file::{
    MoveObject, PathObject, VideoFile, default_asset_path, norm_abs_path,
    upload::{
        UploadStatus, UploadStatusQuery, finalize_upload, get_or_create_upload, received_ranges,
        sanitize_upload_filename, validate_chunk, validate_upload_metadata, write_upload_chunk,
    },
    watcher::watch,
};
use crate::player::utils::{Media, file_extension, include_file_extension, probe_media};
use crate::utils::{
    commercial::{COMMERCIAL_MARKER, CommercialFolders, IDENT_MARKER, IdentFolders},
    config::PlayoutConfig,
    errors::ServiceError,
    logo_marks::{self, read_marks},
    schedule::live::LIVE_EXTENSION,
    xmltv::sheet::{SheetKind, program_sheet_kind},
};

#[derive(Clone, Debug)]
pub struct LocalStorage {
    pub root: Arc<RwLock<PathBuf>>,
    pub extensions: Arc<RwLock<Vec<String>>>,
    pub watch_handler: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl LocalStorage {
    pub async fn new(root: PathBuf, extensions: Vec<String>) -> Result<Self, ServiceError> {
        if !root.is_dir() {
            fs::create_dir_all(&root).await.map_err(|error| {
                ServiceError::Conflict(format!(
                    "Cannot create storage folder {}: {error}",
                    root.display()
                ))
            })?;
        }

        Ok(Self {
            root: Arc::new(RwLock::new(root)),
            extensions: Arc::new(RwLock::new(extensions)),
            watch_handler: Arc::new(Mutex::new(None)),
        })
    }
}

impl LocalStorage {
    pub async fn browser(&self, path_obj: &PathObject) -> Result<PathObject, ServiceError> {
        let (path, parent, path_component) =
            norm_abs_path(&self.root.read().await, &path_obj.source)?;
        let mut parent_folders = vec![];

        let parent_path = if path_component.is_empty() {
            self.root.read().await.clone()
        } else {
            path.parent().unwrap().to_path_buf()
        };

        let mut obj = PathObject::new(path_component, Some(parent));
        obj.folders_only = path_obj.folders_only;

        if path != parent_path && !path_obj.folders_only {
            let mut parents = fs::read_dir(&parent_path).await?;

            while let Some(child) = parents.next_entry().await? {
                if child.metadata().await?.is_dir() {
                    parent_folders.push(
                        child
                            .path()
                            .file_name()
                            .unwrap()
                            .to_string_lossy()
                            .to_string(),
                    );
                }
            }

            parent_folders.path_sort(natural_lexical_cmp);

            obj.parent_folders = Some(parent_folders);
        }

        let mut paths_obj = fs::read_dir(&path).await?;

        let mut files = vec![];
        let mut folders = vec![];
        let mut sheet_stems = HashSet::new();
        // Videos with stretches that keep the logo off (`<name>.logo.json`).
        let mut logo_stems = HashSet::new();
        let extensions = self.extensions.read().await.clone();

        while let Some(child) = paths_obj.next_entry().await? {
            let f_meta = child.metadata().await?;
            let name = child.file_name().to_string_lossy().to_string();

            // ignore hidden files/folders on unix
            if name.starts_with('.') {
                continue;
            }

            if f_meta.is_dir() {
                folders.push(name);
                continue;
            }

            if !f_meta.is_file() || path_obj.folders_only {
                continue;
            }

            let extension = file_extension(&child.path())
                .map(str::to_lowercase)
                .unwrap_or_default();

            if extension == "nfo" {
                sheet_stems.insert(name[..name.len() - 4].to_lowercase());
            }

            let lower = name.to_lowercase();
            if let Some(stem) = lower
                .strip_suffix(crate::utils::logo_marks::MARKS_SUFFIX)
                .or_else(|| lower.strip_suffix(crate::utils::logo_marks::LEGACY_MARKS_SUFFIX))
            {
                logo_stems.insert(stem.to_string());
            }

            // Assembled programs and lives go into playlists like a clip.
            let media = extensions.contains(&extension)
                || extension == crate::utils::assembled::PROGRAM_EXTENSION
                || extension == LIVE_EXTENSION;

            if media || path_obj.all_files {
                files.push((child.path(), f_meta, media));
            }
        }

        folders.path_sort(natural_lexical_cmp);
        files.sort_by(|(a, ..), (b, ..)| {
            natural_lexical_cmp(&a.to_string_lossy(), &b.to_string_lossy())
        });
        let mut media_files = vec![];

        for (file, metadata, media) in files {
            let name = file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let stem = file
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let program = crate::utils::assembled::is_program(&name);
            let live = crate::utils::schedule::live::is_live_file(&name);
            // A file that cannot be read is still there: with all files it is
            // listed, so it can be seen, renamed or deleted, but not played.
            let mut unreadable = false;
            let duration = if live {
                // Its usual length, or an hour: the slot a playlist gives it.
                crate::utils::schedule::live::live_guide_sync(&file)
                    .1
                    .unwrap_or(3600.0)
            } else if program {
                let storage = self.root.read().await.clone();
                match crate::utils::assembled::read_current_program(&storage, &file).await {
                    Ok(program) => program.duration(),
                    Err(e) => {
                        error!("{e:?}");
                        unreadable = true;
                        0.0
                    }
                }
            } else if media {
                match probe_media(file.to_string_lossy().as_ref()).await {
                    Ok(probe) => probe.format.duration.unwrap_or_default(),
                    Err(e) => {
                        error!("{e:?}");
                        unreadable = true;
                        0.0
                    }
                }
            } else {
                0.0
            };

            if unreadable && !path_obj.all_files {
                continue;
            }
            let media = media && !unreadable;

            // Read the marks file only when there is one: whether it keeps the
            // has graphics cues or marks breaks, and its trim, are told apart.
            let (logo_marks, trim) = if media && logo_stems.contains(&stem) {
                let marks = read_marks(&file).await;

                (
                    !marks.graphics.is_empty() || !marks.breaks.is_empty(),
                    marks.trim,
                )
            } else {
                (false, None)
            };

            media_files.push(VideoFile {
                program: program && !unreadable,
                live,
                unreadable,
                not_accepted: !media && !unreadable && is_other_media_type(&name),
                sheet: media && sheet_stems.contains(&stem),
                logo_marks,
                trim,
                name,
                duration,
                size: metadata.len(),
                modified: metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .and_then(|age| i64::try_from(age.as_secs()).ok()),
                media,
            });
        }

        let mut sheet_folders = vec![];
        let mut movie_folders = vec![];
        let mut live_folders = vec![];
        let mut commercial_folders = vec![];
        let mut ident_folders = vec![];

        for folder in &folders {
            match program_sheet_kind(&path.join(folder)).await {
                Some(SheetKind::Movie) => {
                    sheet_folders.push(folder.clone());
                    movie_folders.push(folder.clone());
                }
                Some(_) => sheet_folders.push(folder.clone()),
                None => {}
            }

            if holds_live(&path.join(folder)).await {
                live_folders.push(folder.clone());
            }

            if fs::try_exists(path.join(folder).join(COMMERCIAL_MARKER))
                .await
                .unwrap_or(false)
            {
                commercial_folders.push(folder.clone());
            }

            if fs::try_exists(path.join(folder).join(IDENT_MARKER))
                .await
                .unwrap_or(false)
            {
                ident_folders.push(folder.clone());
            }
        }

        let root = self.root.read().await.clone();
        let commercial = CommercialFolders::new(&root)
            .folder_of(&path.join(COMMERCIAL_MARKER).to_string_lossy())
            .and_then(|folder| {
                folder
                    .strip_prefix(&root)
                    .ok()
                    .map(|relative| relative.to_string_lossy().to_string())
            });

        let ident = IdentFolders::new(&root)
            .folder_of(&path.join(IDENT_MARKER).to_string_lossy())
            .and_then(|folder| {
                folder
                    .strip_prefix(&root)
                    .ok()
                    .map(|relative| relative.to_string_lossy().to_string())
            });

        obj.folders = Some(folders);
        obj.sheet_folders = Some(sheet_folders);
        obj.movie_folders = Some(movie_folders);
        obj.live_folders = Some(live_folders);
        obj.commercial_folders = Some(commercial_folders);
        obj.commercial = commercial;
        obj.ident_folders = Some(ident_folders);
        obj.ident = ident;
        obj.files = Some(media_files);

        Ok(obj)
    }

    pub async fn mkdir(&self, path_obj: &PathObject) -> Result<(), ServiceError> {
        let (path, _, _) = norm_abs_path(&self.root.read().await, &path_obj.source)?;

        if let Err(e) = fs::create_dir_all(&path).await {
            return Err(ServiceError::BadRequest(e.to_string()));
        }

        info!(
            "create folder: <span class=\"log-addr\">{}</span>",
            path.to_string_lossy()
        );

        Ok(())
    }

    pub async fn rename(&self, move_object: &MoveObject) -> Result<MoveObject, ServiceError> {
        let root = self.root.read().await.clone();
        let (source_path, _, _) = norm_abs_path(&root, &move_object.source)?;
        let (mut target_path, _, _) = norm_abs_path(&root, &move_object.target)?;

        if !source_path.exists() {
            return Err(ServiceError::BadRequest("Source does not exist!".into()));
        }

        if source_path == target_path {
            return Ok(MoveObject {
                source: move_object.source.clone(),
                target: move_object.target.clone(),
            });
        }

        if target_path.is_dir() {
            target_path = target_path.join(source_path.file_name().unwrap());
        }

        if target_path.exists() {
            return Err(ServiceError::BadRequest("Target already exists!".into()));
        }

        if source_path.is_dir() && target_path.starts_with(&source_path) {
            return Err(ServiceError::BadRequest(
                "A folder cannot be moved into itself!".into(),
            ));
        }

        if !target_path.parent().is_some_and(Path::is_dir) {
            return Err(ServiceError::BadRequest(
                "Target folder does not exist!".into(),
            ));
        }

        let is_file = source_path.is_file();
        let moved = rename_only(&source_path, &target_path).await?;

        if is_file {
            logo_marks::follow_move(&source_path, &target_path).await;
        }

        Ok(moved)
    }

    pub async fn remove(&self, source_path: &str, recursive: bool) -> Result<(), ServiceError> {
        let (source, _, _) = norm_abs_path(&self.root.read().await, source_path)?;

        if !source.exists() {
            return Err(ServiceError::BadRequest("Source does not exists!".into()));
        }

        if source.is_dir() {
            let res = if recursive {
                fs::remove_dir_all(source).await
            } else {
                fs::remove_dir(source).await
            };

            match res {
                Ok(..) => return Ok(()),
                Err(e) => {
                    error!("{e}");
                    return Err(ServiceError::BadRequest(
                        "Delete folder failed! (Folder must be empty)".into(),
                    ));
                }
            }
        }

        if source.is_file() {
            match fs::remove_file(&source).await {
                Ok(_) => {
                    logo_marks::follow_remove(&source).await;
                    return Ok(());
                }
                Err(e) => {
                    error!("{e}");
                    return Err(ServiceError::BadRequest("Delete file failed!".into()));
                }
            };
        }

        Err(ServiceError::InternalServerError)
    }

    async fn upload_output_file(
        &self,
        path: &Path,
        file_name: &str,
    ) -> Result<PathBuf, ServiceError> {
        let (target_path, _, _) = norm_abs_path(&self.root.read().await, &path.to_string_lossy())?;
        let metadata = fs::metadata(&target_path).await.map_err(|error| {
            ServiceError::BadRequest(format!("Invalid upload directory: {error}"))
        })?;
        if !metadata.is_dir() {
            return Err(ServiceError::BadRequest(
                "Upload target is not a directory".to_string(),
            ));
        }

        Ok(target_path.join(file_name))
    }

    pub async fn upload_status(
        &self,
        query: &UploadStatusQuery,
        user_id: i32,
    ) -> Result<UploadStatus, ServiceError> {
        let file_name = sanitize_upload_filename(&query.file_name)?;
        validate_upload_metadata(query.size, &query.batch_id)?;
        let output_file = self.upload_output_file(&query.path, &file_name).await?;
        let upload =
            get_or_create_upload(query.size, &output_file, &query.batch_id, user_id).await?;

        Ok(UploadStatus {
            received_ranges: received_ranges(&upload).await,
        })
    }

    pub async fn upload(
        &self,
        mut data: Multipart,
        path: &Path,
        user_id: i32,
    ) -> Result<Option<PathBuf>, ServiceError> {
        let mut file_name: Option<String> = None;
        let mut start: Option<u64> = None;
        let mut end: Option<u64> = None;
        let mut size: Option<u64> = None;
        let mut chunk_data: Option<Vec<u8>> = None;
        let mut batch_id: Option<String> = None;

        while let Some(field) = data.next_field().await? {
            match field.name().unwrap_or_default() {
                "fileName" => file_name = Some(field.text().await?),
                "start" => start = Some(field.text().await?.parse::<u64>()?),
                "end" => end = Some(field.text().await?.parse::<u64>()?),
                "size" => size = Some(field.text().await?.parse::<u64>()?),
                "chunk" => chunk_data = Some(field.bytes().await?.to_vec()),
                "batch_id" => batch_id = Some(field.text().await?),
                _ => {}
            }
        }

        let file_name = sanitize_upload_filename(
            &file_name.ok_or_else(|| ServiceError::BadRequest("Missing filename".into()))?,
        )?;
        let start = start.ok_or_else(|| ServiceError::BadRequest("Missing start offset".into()))?;
        let end = end.ok_or_else(|| ServiceError::BadRequest("Missing end offset".into()))?;
        let size = size.ok_or_else(|| ServiceError::BadRequest("Missing file size".into()))?;
        let chunk_data =
            chunk_data.ok_or_else(|| ServiceError::BadRequest("Missing chunk".into()))?;
        let batch_id =
            batch_id.ok_or_else(|| ServiceError::BadRequest("Missing batch id".into()))?;

        validate_upload_metadata(size, &batch_id)?;
        validate_chunk(start, end, size, chunk_data.len())?;

        let output_file = self.upload_output_file(path, &file_name).await?;
        let upload = get_or_create_upload(size, &output_file, &batch_id, user_id).await?;
        if write_upload_chunk(&upload, start, end, &chunk_data).await? {
            finalize_upload(&output_file, &upload).await?;
            info!("Upload complete: {file_name}");

            return Ok(Some(output_file));
        }

        Ok(None)
    }

    pub async fn watchman(
        &self,
        config: PlayoutConfig,
        is_alive: Arc<AtomicBool>,
        sources: Arc<Mutex<Vec<Media>>>,
    ) {
        if let Some(old_handle) = self.watch_handler.lock().await.take() {
            old_handle.abort();
        }

        let channel_id = config.general.channel_id;
        let handle = tokio::spawn(async move {
            if let Err(error) = watch(config, is_alive, sources).await {
                error!(channel = channel_id; "File watcher stopped: {error}");
            }
        });

        *self.watch_handler.lock().await = Some(handle);
    }

    pub async fn stop_watch(&self) {
        if let Some(handle) = self.watch_handler.lock().await.take() {
            handle.abort();
        }
    }

    pub async fn fill_filler_list(
        &self,
        config: &PlayoutConfig,
        fillers: Option<Arc<Mutex<Vec<Media>>>>,
    ) -> Vec<Media> {
        let id = config.general.channel_id;
        let mut filler_list = vec![];
        let filler_path = &config.storage.filler_path;

        if filler_path.is_dir() {
            let config_clone = config.clone();
            let mut index = 0;
            let mut entries = WalkDir::new(&config_clone.storage.filler_path);

            while let Some(Ok(entry)) = entries.next().await {
                if entry.path().is_file() && include_file_extension(config, &entry.path()) {
                    let mut media = Media::new(index, &entry.path().to_string_lossy(), false).await;

                    if fillers.is_none()
                        && let Err(e) = media.add_probe(false).await
                    {
                        error!(channel = id; "{e:?}");
                    };

                    filler_list.push(media);
                    index += 1;
                }
            }

            if config.storage.shuffle {
                let mut rng = rand::rng();

                filler_list.shuffle(&mut rng);
            } else {
                filler_list.sort_by(|d1, d2| natural_lexical_cmp(&d1.source, &d2.source));
            }

            for (index, item) in filler_list.iter_mut().enumerate() {
                item.index = Some(index);
            }

            if let Some(f) = fillers.as_ref() {
                f.lock().await.clone_from(&filler_list);
            }
        } else if filler_path.is_file() {
            let mut media =
                Media::new(0, &config.storage.filler_path.to_string_lossy(), false).await;

            if fillers.is_none()
                && let Err(e) = media.add_probe(false).await
            {
                error!(channel = id; "{e:?}");
            };

            filler_list.push(media);

            if let Some(f) = fillers.as_ref() {
                f.lock().await.clone_from(&filler_list);
            }
        }

        filler_list
    }

    /// Put the default logo and empty subtitle file in the storage, in
    /// `Graphics`. A storage set up by an earlier version keeps its
    /// `00-assets` folder, which its settings point to. Answers the folder
    /// the defaults live in.
    pub async fn copy_assets(&self) -> Result<&'static str, std::io::Error> {
        let root = self.root.read().await.clone();

        if root.join(crate::file::LEGACY_ASSETS_FOLDER).is_dir() {
            return Ok(crate::file::LEGACY_ASSETS_FOLDER);
        }

        if root.is_dir() {
            let target = root.join(crate::file::ASSETS_FOLDER);
            let dummy_source = default_asset_path("dummy.vtt");
            let logo_source = default_asset_path("logo.png");

            let dummy_target = target.join("dummy.vtt");
            let logo_target = target.join("logo.png");

            // The folder may already hold Composer uploads: add only what is missing.
            if !dummy_target.is_file() || !logo_target.is_file() {
                fs::create_dir_all(&target).await?;

                if !dummy_target.is_file() {
                    fs::copy(&dummy_source, &dummy_target).await?;
                }

                if !logo_target.is_file() {
                    fs::copy(&logo_source, &logo_target).await?;
                }

                #[cfg(target_family = "unix")]
                {
                    let uid = nix::unistd::Uid::current();
                    let parent_owner = root.metadata()?.uid();

                    if uid.is_root() && uid.to_string() != parent_owner.to_string() {
                        // Gracefully skip ownership fixup if the parent UID has
                        // no matching passwd entry instead of panicking.
                        match nix::unistd::User::from_uid(parent_owner.into()) {
                            Ok(Some(user)) => {
                                nix::unistd::chown(&target, Some(user.uid), Some(user.gid))?;

                                if dummy_target.is_file() {
                                    nix::unistd::chown(
                                        &dummy_target,
                                        Some(user.uid),
                                        Some(user.gid),
                                    )?;
                                }
                                if logo_target.is_file() {
                                    nix::unistd::chown(
                                        &logo_target,
                                        Some(user.uid),
                                        Some(user.gid),
                                    )?;
                                }
                            }
                            Ok(None) => {
                                error!(
                                    "No passwd entry for uid {parent_owner}; skipping asset ownership fixup"
                                );
                            }
                            Err(e) => {
                                error!("Failed to look up uid {parent_owner}: {e}");
                            }
                        }
                    }
                }
            }
        } else {
            error!("Storage path {:?} not exists!", self.root);
        }

        Ok(crate::file::ASSETS_FOLDER)
    }
}

/// Whether a folder holds a live's address file (`.live`) directly.
async fn holds_live(dir: &Path) -> bool {
    let Ok(mut entries) = fs::read_dir(dir).await else {
        return false;
    };

    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();

        if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(LIVE_EXTENSION))
            && path.is_file()
        {
            return true;
        }
    }

    false
}

/// A video or audio file by its type: one the channel would play once its
/// type is among the accepted ones (Settings › Media), unlike sheets,
/// pictures, subtitles or playlists.
fn is_other_media_type(name: &str) -> bool {
    let extension = Path::new(name)
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    match extension.as_str() {
        // Broadcast containers that are not known as video by their type.
        "ts" | "m2ts" | "mts" | "mxf" => true,
        // Stream playlists have an audio type but hold no media.
        "m3u" | "m3u8" | "pls" => false,
        _ => mime_guess::from_path(name).iter().any(|mime| {
            matches!(
                mime.type_(),
                mime_guess::mime::VIDEO | mime_guess::mime::AUDIO
            )
        }),
    }
}

async fn rename_only(source: &PathBuf, target: &PathBuf) -> Result<MoveObject, ServiceError> {
    match fs::rename(source, target).await {
        Ok(_) => Ok(MoveObject {
            source: source
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            target: target
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        }),
        Err(e) => {
            error!("{e}");
            if source.is_file() {
                copy_and_delete(source, target).await
            } else {
                Err(ServiceError::BadRequest("Renaming folder failed!".into()))
            }
        }
    }
}

async fn copy_and_delete(source: &PathBuf, target: &PathBuf) -> Result<MoveObject, ServiceError> {
    match fs::copy(&source, &target).await {
        Ok(_) => {
            if let Err(e) = fs::remove_file(source).await {
                error!("{e}");
                return Err(ServiceError::BadRequest(
                    "Removing File not possible!".into(),
                ));
            };

            Ok(MoveObject {
                source: source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                target: target
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
            })
        }
        Err(e) => {
            error!("{e}");
            Err(ServiceError::BadRequest("Error in file copy!".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renames_directory_within_storage() {
        let base = std::env::temp_dir().join(format!(
            "noar-storage-rename-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let storage = LocalStorage::new(base.clone(), Vec::new()).await.unwrap();
        fs::create_dir(base.join("old-name")).await.unwrap();

        storage
            .rename(&MoveObject {
                source: "old-name".to_string(),
                target: "new-name".to_string(),
            })
            .await
            .unwrap();

        assert!(!base.join("old-name").exists());
        assert!(base.join("new-name").is_dir());
        fs::remove_dir_all(base).await.unwrap();
    }

    #[tokio::test]
    async fn browse_marks_the_folders_of_lives() {
        let base = std::env::temp_dir().join(format!(
            "noar-storage-lives-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let storage = LocalStorage::new(base.clone(), Vec::new()).await.unwrap();
        fs::create_dir_all(base.join("Lives/Big Match"))
            .await
            .unwrap();
        fs::create_dir_all(base.join("Lives/Empty")).await.unwrap();
        fs::write(
            base.join("Lives/Big Match/signal.live"),
            "srt://203.0.113.10:9000\n",
        )
        .await
        .unwrap();

        let listing = storage
            .browser(&PathObject {
                source: "Lives".to_string(),
                folders_only: true,
                ..PathObject::default()
            })
            .await
            .unwrap();

        assert_eq!(listing.live_folders, Some(vec!["Big Match".to_string()]));
        fs::remove_dir_all(base).await.unwrap();
    }

    #[test]
    fn video_and_audio_types_are_told_from_other_files() {
        for name in [
            "camera.mov",
            "CAMERA.MOV",
            "show.avi",
            "feed.ts",
            "master.mxf",
            "clip.m4v",
            "song.mp3",
        ] {
            assert!(is_other_media_type(name), "{name}");
        }
        for name in [
            "clip.nfo",
            "poster.jpg",
            "clip.vtt",
            "stream.m3u8",
            "list.m3u",
            "clip.marks.json",
            "notes.txt",
            "no-extension",
        ] {
            assert!(!is_other_media_type(name), "{name}");
        }
    }

    #[tokio::test]
    async fn files_put_straight_into_the_folder_are_never_silently_left_out() {
        let base = std::env::temp_dir().join(format!(
            "noar-storage-direct-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let storage = LocalStorage::new(base.clone(), vec!["mp4".to_string()])
            .await
            .unwrap();
        // An accepted type that cannot be read, an empty one, a video of a
        // type the channel does not take, and a file that is neither.
        fs::write(base.join("broken.mp4"), "not a video")
            .await
            .unwrap();
        fs::write(base.join("empty.mp4"), "").await.unwrap();
        fs::write(base.join("camera.MOV"), "from a camera")
            .await
            .unwrap();
        fs::write(base.join("notes.txt"), "notes").await.unwrap();

        async fn listing(storage: &LocalStorage, all_files: bool) -> Vec<VideoFile> {
            let path = PathObject {
                source: "/".to_string(),
                all_files,
                ..PathObject::default()
            };

            storage.browser(&path).await.unwrap().files.unwrap()
        }
        let all = listing(&storage, true).await;
        let file = |name: &str| {
            all.iter()
                .find(|file| file.name == name)
                .unwrap_or_else(|| panic!("{name} is not listed"))
        };

        for name in ["broken.mp4", "empty.mp4"] {
            assert!(file(name).unreadable, "{name}");
            assert!(!file(name).media && !file(name).not_accepted, "{name}");
        }
        assert!(file("camera.MOV").not_accepted);
        assert!(!file("camera.MOV").unreadable && !file("camera.MOV").media);
        assert!(!file("notes.txt").not_accepted && !file("notes.txt").unreadable);

        // The playable list, for playlists and pickers, still leaves them out.
        assert!(listing(&storage, false).await.is_empty());
        fs::remove_dir_all(base).await.unwrap();
    }

    #[tokio::test]
    async fn storage_creation_returns_error_instead_of_panicking() {
        let base = std::env::temp_dir().join(format!(
            "noar-storage-error-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        fs::write(&base, b"not a directory").await.unwrap();

        let result = LocalStorage::new(base.join("child"), Vec::new()).await;

        assert!(matches!(result, Err(ServiceError::Conflict(_))));
        fs::remove_file(base).await.unwrap();
    }
}
