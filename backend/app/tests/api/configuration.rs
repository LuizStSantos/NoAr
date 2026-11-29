use super::*;

#[tokio::test]
#[serial]
async fn configuration_and_output_routes_cover_crud_and_permissions() {
    let (_, manager, pool) = prepare_config().await;
    let controller = Arc::new(RwLock::new(ChannelController::new()));
    controller.write().await.add(manager.clone());
    let app_state = AppState {
        auth_state: Arc::new(SseAuthState::default()),
        broadcaster: Broadcaster::create(manager.system.clone()),
        controller,
        file_access: Arc::new(FileAccessState::default()),
        mail_queues: Arc::new(Mutex::new(vec![])),
        pool: pool.clone(),
        shutdown: CancellationToken::new(),
        storage_sync: noar::file::s3::service::StorageSync::new(
            pool.clone(),
            CancellationToken::new(),
        ),
        system: manager.system.clone(),
    };
    let _ = init_globales(&pool).await;
    let login_app = Router::new()
        .route("/auth/login", post(login))
        .with_state(app_state.clone());
    let login_response = login_app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"username": "admin", "password": "admin"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_response.status(), StatusCode::OK);
    let login_body = to_bytes(login_response.into_body(), usize::MAX)
        .await
        .unwrap();
    let login_json: serde_json::Value = serde_json::from_slice(&login_body).unwrap();
    let admin_token = login_json["access"].as_str().unwrap().to_string();
    let app = path::routes(&app_state)
        .with_state(app_state.clone())
        .layer(GrantsLayer::with_extractor(extract));

    let unauthorized = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/playout/config/1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

    let config_response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/playout/config/1")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(config_response.status(), StatusCode::OK);
    let config_body = to_bytes(config_response.into_body(), usize::MAX)
        .await
        .unwrap();
    let mut config: PlayoutConfig = serde_json::from_slice(&config_body).unwrap();

    let outputs_response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/playout/outputs/1")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(outputs_response.status(), StatusCode::OK);
    let outputs_body = to_bytes(outputs_response.into_body(), usize::MAX)
        .await
        .unwrap();
    let outputs: Vec<noar::db::models::Output> = serde_json::from_slice(&outputs_body).unwrap();
    // HLS, stream, desktop, NDI and SDI.
    assert_eq!(outputs.len(), 5);
    assert!(outputs.iter().any(|output| output.name == "ndi"));
    assert!(outputs.iter().any(|output| output.name == "sdi"));
    assert!(outputs.iter().all(|output| output.channel_id == 1));

    let global_response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/global")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(global_response.status(), StatusCode::OK);
    let global_body = to_bytes(global_response.into_body(), usize::MAX)
        .await
        .unwrap();
    let global_json: serde_json::Value = serde_json::from_slice(&global_body).unwrap();
    assert!(global_json.get("secret").is_none());
    assert!(global_json.get("smtp_password").is_none());
    assert!(global_json.get("notification_token").is_none());

    let update_global_response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/global")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "smtp_server": "smtp.example.org",
                        "smtp_user": "alerts@example.org",
                        "smtp_password": "secret",
                        "smtp_starttls": true,
                        "smtp_port": 587,
                        "notification_server": "https://push.example.org/",
                        "notification_token": "push-secret"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update_global_response.status(), StatusCode::OK);
    let global = handles::select_global(&pool).await.unwrap();
    assert_eq!(global.smtp_server, "smtp.example.org");
    assert_eq!(global.smtp_user, "alerts@example.org");
    assert_eq!(global.smtp_password, "secret");
    assert!(global.smtp_starttls);
    assert_eq!(global.smtp_port, 587);
    assert_eq!(global.notification_server, "https://push.example.org");
    assert_eq!(global.notification_token, "push-secret");

    let refreshed_config_response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/playout/config/1")
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(refreshed_config_response.status(), StatusCode::OK);
    let refreshed_config_body = to_bytes(refreshed_config_response.into_body(), usize::MAX)
        .await
        .unwrap();
    let refreshed_config: serde_json::Value =
        serde_json::from_slice(&refreshed_config_body).unwrap();
    assert_eq!(refreshed_config["notification"]["show"], true);

    let runtime_config = manager.config.read().await;
    assert_eq!(
        runtime_config.notification.server,
        "https://push.example.org"
    );
    assert_eq!(runtime_config.notification.token, "push-secret");
    drop(runtime_config);

    config.audio.loudness_scope = "all".to_string();
    config.audio.compressor_ratio = 4.0;
    config.audio.compressor_attack_ms = 10.0;
    config.audio.compressor_hold_ms = 200.0;
    config.audio.compressor_release_ms = 2400.0;
    config.audio.compressor_strong_release_ms = 1000.0;
    config.audio.compressor_knee_db = 12.0;
    config.audio.pause_hold_ms = 600.0;
    config.audio.pause_return_delay_ms = 4000.0;
    config.audio.loudness_output_max_correction_db = 6.0;
    config.audio.loudness_output_gain_up_db_per_second = 0.2;
    config.audio.loudness_output_gain_down_db_per_second = 0.5;

    config.audio.compressor_threshold_dbfs = -30.0;
    config.audio.pause_threshold_dbfs = -65.0;
    config.mail.subject = "Updated through API".to_string();
    config.notification.topic = "noar-alerts".to_string();
    config.notification.tags = "warning,broadcast".to_string();
    let update_config_response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/playout/config/1")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&config).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    if update_config_response.status() != StatusCode::OK {
        let status = update_config_response.status();
        let body = to_bytes(update_config_response.into_body(), usize::MAX)
            .await
            .unwrap();
        panic!(
            "configuration save returned {status}: {}",
            String::from_utf8_lossy(&body)
        );
    }
    let stored = handles::select_configuration(&pool, 1).await.unwrap();
    assert_eq!(stored.processing_loudness_scope, "all");
    assert_eq!(stored.processing_compressor_ratio, 4.0);
    assert_eq!(stored.processing_compressor_attack_ms, 10.0);
    assert_eq!(stored.processing_compressor_hold_ms, 200.0);
    assert_eq!(stored.processing_compressor_release_ms, 2400.0);
    assert_eq!(stored.processing_compressor_strong_release_ms, 1000.0);
    assert_eq!(stored.processing_compressor_knee_db, 12.0);
    assert_eq!(stored.processing_pause_hold_ms, 600.0);
    assert_eq!(stored.processing_pause_return_delay_ms, 4000.0);
    assert_eq!(stored.processing_loudness_output_max_correction_db, 6.0);
    assert_eq!(stored.processing_loudness_output_gain_up_db_per_second, 0.2);
    assert_eq!(
        stored.processing_loudness_output_gain_down_db_per_second,
        0.5
    );

    assert_eq!(stored.processing_compressor_threshold_dbfs, -30.0);
    assert_eq!(stored.processing_pause_threshold_dbfs, -65.0);
    assert_eq!(stored.mail_subject, "Updated through API");
    assert_eq!(stored.notification_topic, "noar-alerts");
    assert_eq!(stored.notification_tags, "warning,broadcast");

    let mut invalid = config.clone();
    invalid.mail.subject = "Must roll back".to_string();
    invalid.output.id = i32::MAX;
    let invalid_output_response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/playout/config/1")
                .header("authorization", format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&invalid).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid_output_response.status(), StatusCode::BAD_REQUEST);

    // Invalid transport options must fail before any topic is persisted.
    for (key, value) in [
        ("rtmp_app", "abc\0def"),
        ("tcp_nodelay", "true"),
        ("rtmp_buffer ", "3000"),
    ] {
        let mut invalid = config.clone();
        invalid.mail.subject = "Must not be saved".to_string();
        invalid.output.mode = noar::utils::config::OutputMode::Stream;
        invalid.output.stream_type = noar::utils::config::StreamType::Rtmp;
        invalid.output.stream_url = "rtmp://127.0.0.1/live/test".to_string();
        invalid.output.protocol_options =
            [(key.to_string(), value.to_string())].into_iter().collect();
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/playout/config/1")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_vec(&invalid).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = String::from_utf8_lossy(&body);
        assert!(body.contains("option"), "{body}");
    }
    assert_eq!(
        handles::select_configuration(&pool, 1)
            .await
            .unwrap()
            .mail_subject,
        "Updated through API"
    );

    sqlx::query("UPDATE auth_user SET role_id = 3 WHERE username = 'admin'")
        .execute(&pool)
        .await
        .unwrap();
    let user_login_response = Router::new()
        .route("/auth/login", post(login))
        .with_state(app_state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"username": "admin", "password": "admin"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let user_login_body = to_bytes(user_login_response.into_body(), usize::MAX)
        .await
        .unwrap();
    let user_login_json: serde_json::Value = serde_json::from_slice(&user_login_body).unwrap();
    let user_token = user_login_json["access"].as_str().unwrap();
    let forbidden_response = app
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/playout/config/1")
                .header("authorization", format!("Bearer {user_token}"))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&config).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(forbidden_response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
#[serial]
async fn extra_outputs_are_saved_in_order_keep_their_ids_and_are_checked() {
    let (_, manager, pool) = prepare_config().await;
    let controller = Arc::new(RwLock::new(ChannelController::new()));
    controller.write().await.add(manager.clone());
    let app_state = AppState {
        auth_state: Arc::new(SseAuthState::default()),
        broadcaster: Broadcaster::create(manager.system.clone()),
        controller,
        file_access: Arc::new(FileAccessState::default()),
        mail_queues: Arc::new(Mutex::new(vec![])),
        pool: pool.clone(),
        shutdown: CancellationToken::new(),
        storage_sync: noar::file::s3::service::StorageSync::new(
            pool.clone(),
            CancellationToken::new(),
        ),
        system: manager.system.clone(),
    };
    let _ = init_globales(&pool).await;
    let app = path::routes(&app_state)
        .with_state(app_state.clone())
        .layer(GrantsLayer::with_extractor(extract));
    let token = access_token(&app_state, 1).await;
    let get = || {
        let app = app.clone();
        let token = token.clone();
        async move {
            let response = app
                .oneshot(json_request(
                    "GET",
                    "/api/playout/config/1",
                    Some(&token),
                    json!({}),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()
        }
    };
    let put = |config: serde_json::Value| {
        let app = app.clone();
        let token = token.clone();
        async move {
            let response = app
                .oneshot(json_request(
                    "PUT",
                    "/api/playout/config/1",
                    Some(&token),
                    config,
                ))
                .await
                .unwrap();
            let status = response.status();
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, String::from_utf8_lossy(&body).into_owned())
        }
    };

    let mut config = get().await;
    assert_eq!(config["extra_outputs"], json!([]));
    config["extra_outputs"] = json!([
        { "label": "Web", "mode": "hls", "hls_folder": "web", "scte35": true },
        {
            "label": "Backup", "mode": "stream", "stream_type": "srt",
            "stream_url": "srt://192.0.2.10:9000", "scte35": true
        }
    ]);
    let (status, body) = put(config).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let mut config = get().await;
    let saved = config["extra_outputs"].as_array().unwrap().clone();
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0]["label"], "Web");
    assert_eq!(saved[0]["hls_folder"], "web");
    assert_eq!(saved[1]["label"], "Backup");
    assert_eq!(saved[1]["stream_type"], "srt");
    assert_eq!(saved[1]["own_encoding"], false);
    let backup_id = saved[1]["id"].as_i64().unwrap();
    assert!(backup_id > 0);

    // RTMP carries no SCTE-35: refused, nothing saved.
    let mut refused = config.clone();
    refused["extra_outputs"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "label": "YouTube", "mode": "stream", "stream_type": "rtmp",
            "stream_url": "rtmp://a.rtmp.youtube.com/live2/key", "scte35": true
        }));
    let (status, body) = put(refused).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("SCTE-35"), "{body}");
    assert_eq!(get().await["extra_outputs"].as_array().unwrap().len(), 2);

    // The first goes, the second is renamed and keeps its id, a new one
    // comes first.
    let mut backup = saved[1].clone();
    backup["label"] = json!("Backup SRT");
    config["extra_outputs"] = json!([
        {
            "label": "YouTube", "mode": "stream", "stream_type": "rtmp",
            "stream_url": "rtmp://a.rtmp.youtube.com/live2/key"
        },
        backup
    ]);
    let (status, body) = put(config).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let outputs = get().await["extra_outputs"].as_array().unwrap().clone();
    assert_eq!(
        outputs
            .iter()
            .map(|output| output["label"].clone())
            .collect::<Vec<_>>(),
        [json!("YouTube"), json!("Backup SRT")]
    );
    assert_eq!(outputs[1]["id"].as_i64(), Some(backup_id));
    assert_eq!(
        manager
            .config
            .read()
            .await
            .extra_outputs
            .as_ref()
            .map(Vec::len),
        Some(2),
        "the channel runs with what was saved"
    );

    // A client that does not know them leaves them as they are.
    let mut config = get().await;
    config.as_object_mut().unwrap().remove("extra_outputs");
    let (status, body) = put(config).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(get().await["extra_outputs"], json!(outputs));
}

#[tokio::test]
#[serial]
async fn test_alerts_need_a_server_and_an_admin() {
    let fixture = security_fixture().await;
    let admin = access_token(&fixture.state, 2).await;
    let operator = access_token(&fixture.state, 1).await;

    for body in [
        json!({"kind": "mail", "recipient": "ops@example.org", "subject": "NoAr"}),
        json!({"kind": "push", "topic": "noar", "tags": ""}),
    ] {
        let response = fixture
            .app
            .clone()
            .oneshot(json_request(
                "POST",
                "/api/playout/config/1/test-alert",
                Some(&admin),
                body.clone(),
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CONFLICT);
        let response = fixture
            .app
            .clone()
            .oneshot(json_request(
                "POST",
                "/api/playout/config/1/test-alert",
                Some(&operator),
                body,
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    let response = fixture
        .app
        .clone()
        .oneshot(json_request(
            "POST",
            "/api/global/test-mail",
            Some(&admin),
            json!({"recipient": "ops@example.org"}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
}
