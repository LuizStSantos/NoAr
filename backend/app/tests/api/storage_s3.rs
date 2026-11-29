use super::*;

async fn send(
    fixture: &SecurityFixture,
    method: &str,
    uri: &str,
    token: &str,
    data: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let response = fixture
        .app
        .clone()
        .oneshot(json_request(method, uri, Some(token), data))
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    let body = serde_json::from_slice(&body)
        .unwrap_or_else(|_| json!(String::from_utf8_lossy(&body).into_owned()));

    (status, body)
}

fn settings(enabled: bool) -> serde_json::Value {
    json!({
        "enabled": enabled,
        // Nothing listens there: the sync fails, the channel goes on.
        "endpoint": "http://127.0.0.1:9",
        "region": "us-east-1",
        "bucket": "noar-media",
        "prefix": "/channel-1/",
        "access_key_id": "key",
        "secret_access_key": "top-secret",
        "path_style": true,
        "interval_minutes": 5
    })
}

async fn saved_secret(fixture: &SecurityFixture, channel: i32) -> String {
    sqlx::query_scalar("SELECT secret_access_key FROM storage_s3 WHERE channel_id = $1")
        .bind(channel)
        .fetch_one(&fixture.state.pool)
        .await
        .unwrap()
}

#[tokio::test]
#[serial]
async fn s3_settings_are_saved_without_ever_showing_the_secret() {
    let fixture = security_fixture().await;
    let admin = access_token(&fixture.state, 2).await;

    let (status, body) = send(&fixture, "GET", "/api/storage/s3/1", &admin, json!(null)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settings"]["enabled"], false);
    assert_eq!(body["settings"]["has_secret"], false);
    assert_eq!(body["status"]["enabled"], false);

    let (status, body) = send(
        &fixture,
        "PUT",
        "/api/storage/s3/1",
        &admin,
        settings(false),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settings"]["prefix"], "channel-1", "trimmed");
    assert_eq!(body["settings"]["secret_access_key"], "");
    assert_eq!(body["settings"]["has_secret"], true);
    assert!(!body.to_string().contains("top-secret"));
    assert_eq!(saved_secret(&fixture, 1).await, "top-secret");

    // Sent empty, the saved secret stays.
    let mut renamed = settings(false);
    renamed["bucket"] = json!("other-bucket");
    renamed["secret_access_key"] = json!("");
    let (status, body) = send(&fixture, "PUT", "/api/storage/s3/1", &admin, renamed).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settings"]["bucket"], "other-bucket");
    assert_eq!(saved_secret(&fixture, 1).await, "top-secret");
    let (_, body) = send(&fixture, "GET", "/api/storage/s3/1", &admin, json!(null)).await;
    assert!(!body.to_string().contains("top-secret"));
}

#[tokio::test]
#[serial]
async fn s3_settings_that_cannot_work_are_refused() {
    let fixture = security_fixture().await;
    let admin = access_token(&fixture.state, 2).await;

    for (field, value, message) in [
        ("bucket", json!(""), "bucket"),
        ("endpoint", json!("minio:9000"), "http"),
        ("prefix", json!("a/../b"), "folder"),
        ("access_key_id", json!(""), "access key"),
        ("interval_minutes", json!(0), "minutes"),
    ] {
        let mut wrong = settings(true);
        wrong[field] = value;
        let (status, body) = send(&fixture, "PUT", "/api/storage/s3/1", &admin, wrong).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}: {body}");
        assert!(body.to_string().contains(message), "{field}: {body}");
    }
    let (_, body) = send(&fixture, "GET", "/api/storage/s3/1", &admin, json!(null)).await;
    assert_eq!(body["settings"]["bucket"], "", "nothing was saved");

    // Without a saved secret, one must be typed.
    let mut no_secret = settings(true);
    no_secret["secret_access_key"] = json!("");
    let (status, body) = send(&fixture, "PUT", "/api/storage/s3/1", &admin, no_secret).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("secret"), "{body}");
}

#[tokio::test]
#[serial]
async fn only_admins_reach_the_s3_settings() {
    let fixture = security_fixture().await;
    let user = access_token(&fixture.state, 1).await;

    for (method, uri) in [
        ("GET", "/api/storage/s3/1"),
        ("PUT", "/api/storage/s3/1"),
        ("POST", "/api/storage/s3/1/test"),
        ("POST", "/api/storage/s3/1/run"),
    ] {
        let (status, body) = send(&fixture, method, uri, &user, settings(true)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}: {body}");
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM storage_s3")
        .fetch_one(&fixture.state.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
#[serial]
async fn an_s3_sync_runs_on_demand_and_reports_why_it_failed() {
    let fixture = security_fixture().await;
    let admin = access_token(&fixture.state, 2).await;

    let (status, body) = send(&fixture, "POST", "/api/storage/s3/1/run", &admin, json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "off: {body}");

    let (status, body) = send(&fixture, "PUT", "/api/storage/s3/1", &admin, settings(true)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"]["enabled"], true);
    let (status, body) = send(&fixture, "POST", "/api/storage/s3/1/run", &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Nothing answers at the address: the run fails and says so.
    let mut error = serde_json::Value::Null;
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let (_, body) = send(&fixture, "GET", "/api/storage/s3/1", &admin, json!(null)).await;
        if body["status"]["last_finished"].is_number() {
            error = body["status"]["error"].clone();
            break;
        }
    }
    assert!(
        error.as_str().is_some_and(|error| error.contains("listed")),
        "{error}"
    );

    // Another channel cannot keep the same storage folder in S3 too.
    let (status, body) = send(&fixture, "PUT", "/api/storage/s3/2", &admin, settings(true)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("Channel 1"), "{body}");

    // Switched off, it stops.
    let (status, body) = send(
        &fixture,
        "PUT",
        "/api/storage/s3/1",
        &admin,
        settings(false),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"]["enabled"], false);
}

#[tokio::test]
#[serial]
async fn an_s3_test_says_when_the_bucket_cannot_be_reached() {
    let fixture = security_fixture().await;
    let admin = access_token(&fixture.state, 2).await;

    let (status, body) = send(
        &fixture,
        "POST",
        "/api/storage/s3/1/test",
        &admin,
        settings(false),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.to_string().contains("cannot be listed"), "{body}");
}
