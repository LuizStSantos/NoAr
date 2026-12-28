use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, post, put},
};

use crate::{
    api::{access, activity, auth, routes::*, state::AppState},
    file::MAX_UPLOAD_REQUEST_SIZE,
    sse,
    utils::xmltv::sheet::MAX_ARTWORK_BYTES,
};

fn auth_routes() -> Router<AppState> {
    Router::new()
        .route("/login", post(auth::login))
        .route("/logout", post(auth::logout))
        .route("/refresh", post(auth::refresh))
        .route("/verify", post(auth::verify))
}

/// Every route of the server. `state` serves the guard that checks each
/// token against its saved user and refuses an operator the areas they were
/// not given (`api::access`), and the history of what users did
/// (`api::activity`).
pub fn routes(state: &AppState) -> Router<AppState> {
    Router::new()
        .nest("/auth", auth_routes())
        .nest(
            "/api",
            Router::new()
                .merge(sse::routes::api_routes())
                .route("/activity", get(get_activity))
                .route("/channel/{id}", get(get_channel).patch(patch_channel))
                .route("/channel", post(add_channel))
                .route("/channel/{id}", delete(remove_channel))
                .route("/channels", get(get_all_channels))
                .route("/global", get(get_global).put(update_global))
                .route("/global/test-mail", post(send_global_test_mail))
                .route("/graphics/{id}/channel", get(get_channel_graphics))
                .route(
                    "/graphics/{id}/channel/{template_id}",
                    post(control_channel_graphics),
                )
                .route(
                    "/graphics/{id}/templates/{template_id}/usage",
                    get(graphics_template_usage),
                )
                .route("/graphics/{id}/take", post(take_graphic))
                .route("/graphics/{id}/out", post(take_graphic_out))
                .route("/graphics/{id}/on-air", get(get_graphics_on_air))
                .route("/graphics/{id}/fonts", get(get_graphics_fonts))
                .route(
                    "/graphics/{id}/font-assets",
                    get(get_graphics_font_assets)
                        .post(upload_graphics_font)
                        .layer(DefaultBodyLimit::max(
                            crate::graphics::fonts::MAX_FONT_BYTES,
                        )),
                )
                .route(
                    "/graphics/{id}/font-assets/{font_id}",
                    get(download_graphics_font),
                )
                .route("/graphics/{id}/clock", get(graphics_clock))
                .route(
                    "/graphics/{id}/sources",
                    get(get_graphics_sources).post(add_graphics_source),
                )
                .route(
                    "/graphics/{id}/sources/{source_id}",
                    put(update_graphics_source).delete(delete_graphics_source),
                )
                .route(
                    "/graphics/{id}/sources/{source_id}/refresh",
                    post(refresh_graphics_source),
                )
                .route(
                    "/graphics/{id}/templates/{template_id}/assignment",
                    put(assign_graphics_template),
                )
                .route(
                    "/graphics/{id}/templates",
                    get(get_graphics_templates).post(add_graphics_template),
                )
                .route(
                    "/graphics/{id}/templates/{template_id}",
                    get(get_graphics_template)
                        .put(update_graphics_template)
                        .delete(delete_graphics_template),
                )
                .route("/control/{id}/playout", post(control_playout))
                .route("/control/{id}/audio", put(update_audio_effects))
                .route("/control/{id}/media/current", get(media_current))
                .route("/control/{id}/process", post(process_control))
                .route("/control/{id}/scte35", get(get_scte35_state))
                .route("/control/{id}/scte35/break", post(insert_scte35_break))
                .route(
                    "/control/{id}/scte35/break/{event_id}",
                    delete(cancel_scte35_break),
                )
                .route("/preview/{id}", get(get_preview))
                .route("/file/{id}/browse", post(file_browser))
                .route("/file/{id}/create-folder", post(add_dir))
                .route("/file/{id}/rename", post(move_rename))
                .route("/file/{id}/remove", post(remove))
                .route(
                    "/file/{id}/upload",
                    get(upload_status)
                        .put(upload_file)
                        .layer(DefaultBodyLimit::max(MAX_UPLOAD_REQUEST_SIZE)),
                )
                .route("/file/{id}/sheet", post(get_sheet).put(update_sheet))
                .route("/file/{id}/commercial", put(mark_commercial))
                .route("/file/{id}/ident", put(mark_ident_folder))
                .route("/file/{id}/conversions", get(get_conversions))
                .route(
                    "/file/{id}/logo-marks",
                    post(get_logo_marks).put(update_logo_marks),
                )
                .route(
                    "/file/{id}/artwork",
                    put(upload_artwork).layer(DefaultBodyLimit::max(MAX_ARTWORK_BYTES + 64 * 1024)),
                )
                .route("/file/{id}/artwork/remove", post(delete_artwork))
                .route(
                    "/file/{id}/photo",
                    put(upload_photo).layer(DefaultBodyLimit::max(MAX_ARTWORK_BYTES + 64 * 1024)),
                )
                .route("/file/{id}/import", put(import_playlist))
                .route("/file/{id}/access-token", post(create_file_access_token))
                .route(
                    "/storage/s3/{id}",
                    get(get_storage_s3).put(update_storage_s3),
                )
                .route("/storage/s3/{id}/test", post(test_storage_s3))
                .route("/storage/s3/{id}/run", post(run_storage_s3))
                .route("/log/{id}", get(get_log))
                .route("/playlist/{id}", get(get_playlist))
                .route("/playlist/{id}", post(save_playlist))
                .route("/playlist/{id}/generate/{date}", post(gen_playlist))
                .route("/playlist/{id}/programs", post(playlist_programs))
                .route("/playlist/{id}/episodes", post(get_program_episodes))
                .route("/playlist/{id}/{date}", delete(del_playlist))
                .route(
                    "/playout/config/{id}",
                    get(get_playout_config).put(update_playout_config),
                )
                .route("/playout/config/{id}/test-alert", post(send_test_alert))
                .route("/playout/config/{id}/keys/{kind}", post(update_remote_key))
                .route("/playout/outputs/{id}", get(get_playout_outputs))
                .route("/playout/codecs/{id}", get(get_playout_codecs))
                .route("/playout/devices/{id}", get(get_video_devices))
                .route("/program/{id}", get(get_program))
                .route("/report/{id}", get(get_report))
                .route(
                    "/schedule/{id}",
                    get(get_schedule_day).post(add_schedule_event),
                )
                .route("/schedule/{id}/events", get(get_schedule_events))
                .route(
                    "/schedule/{id}/graphics",
                    get(get_graphics_events).post(add_graphics_event),
                )
                .route(
                    "/schedule/{id}/graphics/{event_id}",
                    put(update_graphics_event).delete(delete_graphics_event),
                )
                .route("/schedule/{id}/grade", get(get_schedule_grade))
                .route("/schedule/{id}/status", get(get_schedule_status))
                .route("/schedule/{id}/stop", post(stop_schedule_event))
                .route("/schedule/{id}/extend", post(extend_live))
                .route(
                    "/schedule/{id}/lives",
                    get(get_lives).post(add_live).put(update_live),
                )
                .route("/schedule/{id}/lives/test", post(test_live_signal))
                .route("/schedule/{id}/lives/preview", get(get_live_preview))
                .route("/schedule/{id}/lives/ndi", get(get_ndi_sources))
                .route(
                    "/schedule/{id}/programs",
                    get(get_assembled_program).put(save_assembled_program),
                )
                .route(
                    "/schedule/{id}/{event_id}",
                    put(update_schedule_event).delete(delete_schedule_event),
                )
                .route(
                    "/schedule/{id}/{event_id}/trigger",
                    post(trigger_schedule_event),
                )
                .route("/setup", get(get_setup_status).post(complete_setup))
                .route("/system/server", get(get_server_info))
                .route("/system/restart", post(restart_server))
                .route("/system/update", get(get_update_status))
                .route("/system/update/check", post(check_for_update))
                .route("/system/update/settings", put(save_update_settings))
                .route("/system/update/install", post(install_update))
                .route(
                    "/system/update/schedule",
                    post(schedule_update).delete(cancel_scheduled_update),
                )
                .route("/system/{id}", get(get_system_stat))
                .route("/user", get(get_user))
                .route(
                    "/user/{id}",
                    get(get_by_name).put(update_user).delete(remove_user),
                )
                .route("/user", post(add_user))
                .route("/users", get(get_users))
                .route_layer(middleware::from_fn_with_state(
                    state.clone(),
                    access::account_guard,
                )),
        )
        .nest("/data", sse::routes::data_routes())
        .route("/file/{id}/{*filename}", get(get_file))
        .route("/health", get(get_health))
        .route("/public/{id}/{public}/{*file_stem}", get(get_public))
        .route("/xmltv/{id}/guide.xml", get(get_xmltv))
        .route(
            "/graphics/{id}/take/{template}",
            get(take_graphic_with_key).post(take_graphic_with_key),
        )
        .route(
            "/graphics/{id}/on-air",
            get(graphics_on_air_with_key).post(graphics_on_air_with_key),
        )
        .route(
            "/graphics/{id}/out",
            get(all_graphics_out_with_key).post(all_graphics_out_with_key),
        )
        .route(
            "/graphics/{id}/out/{template}",
            get(take_graphic_out_with_key).post(take_graphic_out_with_key),
        )
        .route(
            "/scte35/{id}/{action}",
            get(control_scte35_with_key).post(control_scte35_with_key),
        )
        .route(
            "/live/{id}/{action}",
            get(control_live_with_key).post(control_live_with_key),
        )
        .route("/xmltv/{id}/images/{*image}", get(get_xmltv_image))
        // Every route is known here, nested ones included: the history
        // records what was done and how it was answered.
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            activity::activity_layer,
        ))
}
