//! A channel's storage folder kept the same as a folder of an S3 bucket,
//! both ways, with any service that speaks the S3 API (AWS S3, MinIO,
//! Cloudflare R2, Wasabi, Backblaze B2...).
//!
//! The playout never reads the bucket: it plays the local copy, so a slow or
//! unreachable bucket cannot take the channel off air. What reaches the
//! bucket appears in the storage after the next run, and what changes in the
//! storage reaches the bucket after it.

pub mod service;
mod sync;

use std::{sync::Arc, time::Duration};

use object_store::{
    ClientOptions, ObjectStore, RetryConfig, aws::AmazonS3Builder, path::Path as Key,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::db::models::StorageS3;

pub use sync::{SyncOptions, SyncReport, SyncState, Synced, sync_once};

/// Shortest and longest pause between two runs.
pub const MIN_INTERVAL_MINUTES: u32 = 1;
pub const MAX_INTERVAL_MINUTES: u32 = 1440;

/// Where a channel keeps its storage in S3.
#[derive(Clone, Debug, Deserialize, Serialize, TS, PartialEq, Eq)]
#[ts(export, export_to = "storage_sync.d.ts")]
pub struct S3Settings {
    pub enabled: bool,
    /// The service's address, such as `https://s3.example.com` or
    /// `http://minio:9000`; empty for AWS S3 in `region`.
    #[serde(default)]
    pub endpoint: String,
    #[serde(default = "default_region")]
    pub region: String,
    #[serde(default)]
    pub bucket: String,
    /// A folder of the bucket; empty for the whole bucket.
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub access_key_id: String,
    /// Never sent back. Sent empty, the saved one stays.
    #[serde(default)]
    pub secret_access_key: String,
    /// Read only: whether a secret key is saved.
    #[serde(default)]
    pub has_secret: bool,
    /// Addresses as `https://host/bucket` (MinIO and most services), not
    /// `https://bucket.host`. AWS S3 itself, without `endpoint`, takes the
    /// bucket in the host name either way.
    #[serde(default = "default_true")]
    pub path_style: bool,
    /// Minutes between two runs.
    #[serde(default = "default_interval")]
    pub interval_minutes: u32,
}

/// An error with its causes, which say what went wrong more precisely.
pub fn error_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }

    text
}

fn default_region() -> String {
    "us-east-1".to_string()
}

fn default_true() -> bool {
    true
}

fn default_interval() -> u32 {
    5
}

impl Default for S3Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: String::new(),
            region: default_region(),
            bucket: String::new(),
            prefix: String::new(),
            access_key_id: String::new(),
            secret_access_key: String::new(),
            has_secret: false,
            path_style: true,
            interval_minutes: default_interval(),
        }
    }
}

impl S3Settings {
    /// Trims what was typed, as it is saved.
    pub fn normalized(mut self) -> Self {
        self.endpoint = self.endpoint.trim().trim_end_matches('/').to_string();
        self.region = self.region.trim().to_string();
        self.bucket = self.bucket.trim().to_string();
        self.prefix = self.prefix.trim().trim_matches('/').to_string();
        self.access_key_id = self.access_key_id.trim().to_string();
        self.secret_access_key = self.secret_access_key.trim().to_string();
        self
    }

    /// Checks what can be checked without the service. Settings that are
    /// off are kept as they are.
    pub fn validate(&self) -> Result<(), String> {
        if !(MIN_INTERVAL_MINUTES..=MAX_INTERVAL_MINUTES).contains(&self.interval_minutes) {
            return Err(format!(
                "The pause between two runs must be {MIN_INTERVAL_MINUTES} to {MAX_INTERVAL_MINUTES} minutes"
            ));
        }
        if !self.enabled {
            return Ok(());
        }
        if !self.endpoint.is_empty() {
            self.endpoint_url()?;
        }
        if self.region.is_empty()
            || self.region.len() > 64
            || !self
                .region
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(
                "The region is required: letters, digits and dashes, such as us-east-1 or auto"
                    .into(),
            );
        }
        if !(3..=63).contains(&self.bucket.len())
            || !self
                .bucket
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(
                "The bucket name is 3 to 63 letters, digits, dots, dashes or underscores".into(),
            );
        }
        self.prefix_key()?;
        if self.access_key_id.is_empty() {
            return Err("The access key is required".into());
        }
        if self.secret_access_key.is_empty() {
            return Err("The secret key is required".into());
        }

        Ok(())
    }

    fn endpoint_url(&self) -> Result<reqwest::Url, String> {
        let url = reqwest::Url::parse(&self.endpoint).map_err(|_| {
            "The address must be a full URL, such as https://s3.example.com".to_string()
        })?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none_or(str::is_empty)
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(
                "The address must be http:// or https:// and a host, without user, query or fragment"
                    .into(),
            );
        }

        Ok(url)
    }

    /// The folder of the bucket, as an object key.
    pub fn prefix_key(&self) -> Result<Key, String> {
        let prefix = Key::parse(&self.prefix).map_err(|_| {
            "The folder in the bucket cannot have empty, \".\" or \"..\" parts".to_string()
        })?;
        if prefix.parts().any(|part| part.as_ref().starts_with('.')) {
            return Err("The folder in the bucket cannot be hidden (start with a dot)".into());
        }

        Ok(prefix)
    }

    /// Which bucket folder the sync state describes: when it changes, the
    /// state of the old one no longer applies.
    pub fn target(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.endpoint, self.region, self.bucket, self.prefix, self.path_style
        )
    }

    /// A connection to the bucket. Only the keys given here are used: never
    /// the server's environment or a cloud metadata service.
    pub fn store(&self) -> Result<Arc<dyn ObjectStore>, String> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut builder = AmazonS3Builder::new()
            .with_region(&self.region)
            .with_bucket_name(&self.bucket)
            .with_access_key_id(&self.access_key_id)
            .with_secret_access_key(&self.secret_access_key)
            .with_retry(RetryConfig {
                max_retries: 3,
                retry_timeout: Duration::from_secs(120),
                ..RetryConfig::default()
            })
            // Large files take longer than any total limit: only a stalled
            // connection counts as failed.
            .with_client_options(
                ClientOptions::new()
                    .with_timeout_disabled()
                    .with_connect_timeout(Duration::from_secs(10))
                    .with_read_timeout(Duration::from_secs(60)),
            );

        if self.endpoint.is_empty() {
            // AWS S3 itself: the bucket goes in the host name.
            builder = builder.with_virtual_hosted_style_request(true);
        } else {
            let mut url = self.endpoint_url()?;
            if !self.path_style {
                let host = format!("{}.{}", self.bucket, url.host_str().unwrap_or_default());
                url.set_host(Some(&host)).map_err(|_| {
                    "The address cannot take the bucket in its host name".to_string()
                })?;
            }
            builder = builder
                .with_endpoint(url.as_str().trim_end_matches('/'))
                .with_allow_http(url.scheme() == "http")
                .with_virtual_hosted_style_request(!self.path_style);
        }

        builder
            .build()
            .map(|store| Arc::new(store) as Arc<dyn ObjectStore>)
            .map_err(|error| format!("The bucket cannot be used: {}", error_chain(&error)))
    }
}

impl S3Settings {
    /// The saved settings, without their secret.
    pub fn from_row(row: StorageS3) -> Self {
        Self {
            enabled: row.enabled,
            endpoint: row.endpoint,
            region: row.region,
            bucket: row.bucket,
            prefix: row.prefix,
            access_key_id: row.access_key_id,
            secret_access_key: String::new(),
            has_secret: !row.secret_access_key.is_empty(),
            path_style: row.path_style,
            interval_minutes: row.interval_minutes.clamp(0, i64::from(u32::MAX)) as u32,
        }
    }

    /// The row to save; `secret` is the key to keep.
    pub fn to_row(&self, secret: String) -> StorageS3 {
        StorageS3 {
            enabled: self.enabled,
            endpoint: self.endpoint.clone(),
            region: self.region.clone(),
            bucket: self.bucket.clone(),
            prefix: self.prefix.clone(),
            access_key_id: self.access_key_id.clone(),
            secret_access_key: secret,
            path_style: self.path_style,
            interval_minutes: i64::from(self.interval_minutes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> S3Settings {
        S3Settings {
            enabled: true,
            endpoint: "http://minio:9000".into(),
            bucket: "noar-media".into(),
            prefix: "channel-1".into(),
            access_key_id: "key".into(),
            secret_access_key: "secret".into(),
            ..S3Settings::default()
        }
    }

    #[test]
    fn settings_are_checked_before_they_are_saved() {
        assert_eq!(settings().validate(), Ok(()));
        assert_eq!(
            S3Settings {
                endpoint: String::new(),
                ..settings()
            }
            .validate(),
            Ok(()),
            "AWS S3 itself"
        );

        let refused = |changed: S3Settings| changed.validate().unwrap_err();
        assert!(
            refused(S3Settings {
                endpoint: "minio:9000".into(),
                ..settings()
            })
            .contains("http")
        );
        assert!(
            refused(S3Settings {
                endpoint: "s3 example".into(),
                ..settings()
            })
            .contains("full URL")
        );
        for endpoint in ["ftp://host", "https://user:pass@host", "https://host/?a=b"] {
            assert!(
                S3Settings {
                    endpoint: endpoint.into(),
                    ..settings()
                }
                .validate()
                .is_err(),
                "{endpoint}"
            );
        }
        assert!(
            refused(S3Settings {
                bucket: "a".into(),
                ..settings()
            })
            .contains("bucket")
        );
        assert!(
            refused(S3Settings {
                bucket: "a/b".into(),
                ..settings()
            })
            .contains("bucket")
        );
        for prefix in ["a/../b", "a//b", ".hidden", "tv/.cache"] {
            assert!(
                S3Settings {
                    prefix: prefix.into(),
                    ..settings()
                }
                .validate()
                .is_err(),
                "{prefix}"
            );
        }
        assert!(
            refused(S3Settings {
                secret_access_key: String::new(),
                ..settings()
            })
            .contains("secret")
        );
        assert!(
            refused(S3Settings {
                interval_minutes: 0,
                ..settings()
            })
            .contains("minutes")
        );
        // Off, half-filled settings can be saved.
        assert_eq!(
            S3Settings {
                enabled: false,
                bucket: String::new(),
                ..settings()
            }
            .validate(),
            Ok(())
        );
    }

    #[test]
    fn typed_settings_are_trimmed() {
        let typed = S3Settings {
            endpoint: " https://s3.example.com/ ".into(),
            prefix: "/tv/channel-1/".into(),
            bucket: " media ".into(),
            ..settings()
        }
        .normalized();

        assert_eq!(typed.endpoint, "https://s3.example.com");
        assert_eq!(typed.prefix, "tv/channel-1");
        assert_eq!(typed.bucket, "media");
    }

    #[test]
    fn a_connection_is_made_for_path_and_host_style_addresses() {
        assert!(settings().store().is_ok());
        assert!(
            S3Settings {
                endpoint: "https://s3.example.com".into(),
                path_style: false,
                ..settings()
            }
            .store()
            .is_ok()
        );
        assert!(
            S3Settings {
                endpoint: String::new(),
                region: "eu-west-1".into(),
                ..settings()
            }
            .store()
            .is_ok()
        );
    }
}
