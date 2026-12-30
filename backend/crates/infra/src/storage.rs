//! Private object storage adapters.
//!
//! - `LocalStorage`: a private directory for local development and tests.
//!   It is never exposed by the API or a web server.
//! - `S3Storage`: AWS S3 or any S3-compatible managed provider. The bucket
//!   must block all public access; KeepSafe only talks to it with server-side
//!   credentials and never hands object keys or bucket URLs to browsers.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use async_trait::async_trait;
use aws_sdk_s3::config::{
    BehaviorVersion, Credentials, Region, RequestChecksumCalculation, ResponseChecksumValidation,
};
use aws_sdk_s3::primitives::ByteStream;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use keepsafe_application::ports::{ObjectReader, ObjectStorage, StorageError, StoredObject};
use uuid::Uuid;

use crate::settings::StorageSettings;

// ---------------------------------------------------------------------------
// Local filesystem adapter
// ---------------------------------------------------------------------------

pub struct LocalStorage {
    root: PathBuf,
}

impl LocalStorage {
    pub fn new(root: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&root)
            .map_err(|_| "tidak dapat membuat direktori penyimpanan lokal".to_string())?;
        let root = std::fs::canonicalize(&root)
            .map_err(|_| "direktori penyimpanan lokal tidak dapat diakses".to_string())?;
        for prefix in ["clean", "quarantine", "exports"] {
            std::fs::create_dir_all(root.join(prefix))
                .map_err(|_| "tidak dapat membuat subdirektori penyimpanan lokal".to_string())?;
        }
        Ok(Self { root })
    }

    fn resolve(&self, key: &str) -> Result<PathBuf, StorageError> {
        if key.is_empty()
            || key.len() > 256
            || key.starts_with('/')
            || key.contains('\\')
            || key.contains('\0')
        {
            return Err(StorageError::Backend("invalid object key".to_string()));
        }
        for component in key.split('/') {
            if component.is_empty()
                || component == "."
                || component == ".."
                || !component
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            {
                return Err(StorageError::Backend("invalid object key".to_string()));
            }
        }
        let path = self.root.join(key);
        // Defense in depth: the resolved parent must stay under the root.
        if !path.starts_with(&self.root) {
            return Err(StorageError::Backend("invalid object key".to_string()));
        }
        Ok(path)
    }
}

fn mtime_to_utc(time: SystemTime) -> Option<DateTime<Utc>> {
    Some(DateTime::<Utc>::from(time))
}

fn walk_files(root: &Path, dir: &Path, out: &mut Vec<StoredObject>) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            walk_files(root, &entry.path(), out)?;
        } else if file_type.is_file() {
            let path = entry.path();
            if let Ok(relative) = path.strip_prefix(root) {
                let key = relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                let last_modified = entry
                    .metadata()
                    .ok()
                    .and_then(|meta| meta.modified().ok())
                    .and_then(mtime_to_utc);
                out.push(StoredObject { key, last_modified });
            }
        }
    }
    Ok(())
}

#[async_trait]
impl ObjectStorage for LocalStorage {
    async fn put(&self, key: &str, bytes: Bytes, _content_type: &str) -> Result<(), StorageError> {
        let path = self.resolve(key)?;
        let parent = path
            .parent()
            .ok_or_else(|| StorageError::Backend("invalid object path".to_string()))?
            .to_path_buf();
        tokio::fs::create_dir_all(&parent)
            .await
            .map_err(|_| StorageError::Backend("local storage unavailable".to_string()))?;
        let temp = parent.join(format!(".tmp-{}", Uuid::new_v4()));
        tokio::fs::write(&temp, &bytes)
            .await
            .map_err(|_| StorageError::Backend("local storage write failed".to_string()))?;
        if tokio::fs::rename(&temp, &path).await.is_err() {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(StorageError::Backend(
                "local storage commit failed".to_string(),
            ));
        }
        Ok(())
    }

    async fn put_file(
        &self,
        key: &str,
        file: &Path,
        _content_type: &str,
    ) -> Result<(), StorageError> {
        let path = self.resolve(key)?;
        let failed = |_| StorageError::Backend("local storage write failed".to_string());
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(failed)?;
        }
        let temp = path.with_file_name(format!(".tmp-{}", Uuid::new_v4()));
        let copied = async {
            tokio::fs::copy(file, &temp).await?;
            tokio::fs::rename(&temp, &path).await
        }
        .await;
        if copied.is_err() {
            let _ = tokio::fs::remove_file(&temp).await;
        }
        copied.map_err(failed)
    }

    async fn open(&self, key: &str) -> Result<(ObjectReader, u64), StorageError> {
        let failed = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::NotFound => StorageError::NotFound,
            _ => StorageError::Backend("local storage read failed".to_string()),
        };
        let file = tokio::fs::File::open(self.resolve(key)?)
            .await
            .map_err(failed)?;
        let size = file.metadata().await.map_err(failed)?.len();
        Ok((Box::new(file), size))
    }

    async fn get(&self, key: &str) -> Result<Bytes, StorageError> {
        let path = self.resolve(key)?;
        match tokio::fs::read(&path).await {
            Ok(bytes) => Ok(Bytes::from(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(StorageError::NotFound)
            }
            Err(_) => Err(StorageError::Backend(
                "local storage read failed".to_string(),
            )),
        }
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        let path = self.resolve(key)?;
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(StorageError::Backend(
                "local storage delete failed".to_string(),
            )),
        }
    }

    async fn health_check(&self) -> Result<(), StorageError> {
        // Reads the directory: `metadata` succeeds even when it is inaccessible.
        tokio::fs::read_dir(&self.root)
            .await
            .map(|_| ())
            .map_err(|_| StorageError::Backend("local storage unavailable".to_string()))
    }

    async fn list(&self, prefix: &str) -> Result<Vec<StoredObject>, StorageError> {
        let root = self.root.clone();
        // Prefix is restricted to a single server-controlled directory name.
        let dir_name = prefix.trim_end_matches('/').to_string();
        if dir_name.is_empty()
            || !dir_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(StorageError::Backend("invalid list prefix".to_string()));
        }
        tokio::task::spawn_blocking(move || {
            let dir = root.join(&dir_name);
            let mut out = Vec::new();
            walk_files(&root, &dir, &mut out)
                .map_err(|_| StorageError::Backend("local storage listing failed".to_string()))?;
            Ok(out)
        })
        .await
        .map_err(|_| StorageError::Backend("local storage listing failed".to_string()))?
    }
}

// ---------------------------------------------------------------------------
// S3-compatible adapter
// ---------------------------------------------------------------------------

pub struct S3Storage {
    client: aws_sdk_s3::Client,
    bucket: String,
}

impl S3Storage {
    #[allow(clippy::too_many_arguments)]
    pub async fn new(
        bucket: String,
        region: String,
        endpoint: Option<String>,
        access_key_id: String,
        secret_access_key: String,
        force_path_style: bool,
    ) -> Result<Self, String> {
        let credentials =
            Credentials::new(access_key_id, secret_access_key, None, None, "keepsafe-env");
        let mut loader = aws_config::defaults(BehaviorVersion::latest())
            .region(Region::new(region))
            .credentials_provider(credentials);
        if let Some(endpoint) = endpoint.as_deref() {
            loader = loader.endpoint_url(endpoint);
        }
        let shared = loader.load().await;
        let mut builder = aws_sdk_s3::config::Builder::from(&shared)
            .force_path_style(force_path_style)
            // Cloudflare R2 rejects the checksum headers the SDK adds by default.
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .response_checksum_validation(ResponseChecksumValidation::WhenRequired);
        if let Some(endpoint) = endpoint.as_deref() {
            builder = builder.endpoint_url(endpoint);
        }
        let client = aws_sdk_s3::Client::from_conf(builder.build());
        Ok(Self { client, bucket })
    }

    fn is_not_found<E, R>(error: &aws_sdk_s3::error::SdkError<E, R>) -> bool
    where
        E: aws_sdk_s3::error::ProvideErrorMetadata,
    {
        error
            .as_service_error()
            .and_then(|service| service.code())
            .is_some_and(|code| matches!(code, "NoSuchKey" | "NotFound" | "404"))
    }
}

#[async_trait]
impl ObjectStorage for S3Storage {
    async fn put(&self, key: &str, bytes: Bytes, content_type: &str) -> Result<(), StorageError> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type(content_type)
            .body(ByteStream::from(bytes))
            .send()
            .await
            .map_err(|_| StorageError::Backend("s3 put failed".to_string()))?;
        Ok(())
    }

    async fn put_file(
        &self,
        key: &str,
        file: &Path,
        content_type: &str,
    ) -> Result<(), StorageError> {
        let body = ByteStream::from_path(file)
            .await
            .map_err(|_| StorageError::Backend("s3 upload source unreadable".to_string()))?;
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type(content_type)
            .body(body)
            .send()
            .await
            .map_err(|_| StorageError::Backend("s3 put failed".to_string()))?;
        Ok(())
    }

    async fn open(&self, key: &str) -> Result<(ObjectReader, u64), StorageError> {
        let result = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await;
        match result {
            Ok(output) => {
                let size = output
                    .content_length()
                    .and_then(|length| u64::try_from(length).ok())
                    .ok_or_else(|| StorageError::Backend("s3 size missing".to_string()))?;
                Ok((Box::new(output.body.into_async_read()), size))
            }
            Err(error) if Self::is_not_found(&error) => Err(StorageError::NotFound),
            Err(_) => Err(StorageError::Backend("s3 get failed".to_string())),
        }
    }

    async fn get(&self, key: &str) -> Result<Bytes, StorageError> {
        let result = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await;
        match result {
            Ok(output) => output
                .body
                .collect()
                .await
                .map(|body| body.into_bytes())
                .map_err(|_| StorageError::Backend("s3 body read failed".to_string())),
            Err(error) if Self::is_not_found(&error) => Err(StorageError::NotFound),
            Err(_) => Err(StorageError::Backend("s3 get failed".to_string())),
        }
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        match self
            .client
            .delete_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(_) => Ok(()),
            Err(error) if Self::is_not_found(&error) => Ok(()),
            Err(_) => Err(StorageError::Backend("s3 delete failed".to_string())),
        }
    }

    async fn health_check(&self) -> Result<(), StorageError> {
        self.client
            .head_bucket()
            .bucket(&self.bucket)
            .send()
            .await
            .map(|_| ())
            .map_err(|_| StorageError::Backend("s3 bucket health check failed".to_string()))
    }

    async fn list(&self, prefix: &str) -> Result<Vec<StoredObject>, StorageError> {
        let mut objects = Vec::new();
        let mut continuation: Option<String> = None;
        loop {
            let mut request = self
                .client
                .list_objects_v2()
                .bucket(&self.bucket)
                .prefix(prefix);
            if let Some(token) = continuation.as_deref() {
                request = request.continuation_token(token);
            }
            let output = request
                .send()
                .await
                .map_err(|_| StorageError::Backend("s3 list failed".to_string()))?;
            for object in output.contents() {
                let key = object.key().unwrap_or_default().to_string();
                let last_modified = object.last_modified().and_then(|time| {
                    DateTime::<Utc>::from_timestamp(time.secs(), time.subsec_nanos())
                });
                objects.push(StoredObject { key, last_modified });
            }
            if output.is_truncated().unwrap_or(false) {
                continuation = output.next_continuation_token().map(str::to_string);
                if continuation.is_none() {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(objects)
    }
}

pub async fn build_storage(settings: &StorageSettings) -> Result<Arc<dyn ObjectStorage>, String> {
    match settings {
        StorageSettings::Local { path } => Ok(Arc::new(LocalStorage::new(path.clone())?)),
        StorageSettings::S3 {
            bucket,
            region,
            endpoint,
            access_key_id,
            secret_access_key,
            force_path_style,
        } => Ok(Arc::new(
            S3Storage::new(
                bucket.clone(),
                region.clone(),
                endpoint.clone(),
                access_key_id.clone(),
                secret_access_key.clone(),
                *force_path_style,
            )
            .await?,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("keepsafe-storage-{name}-{}", Uuid::new_v4()))
    }

    async fn assert_opens(storage: &dyn ObjectStorage, key: &str, expected: &[u8]) {
        let (mut reader, size) = storage.open(key).await.expect("open");
        let mut bytes = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut reader, &mut bytes)
            .await
            .expect("read");
        assert_eq!((size, bytes.as_slice()), (expected.len() as u64, expected));
    }

    #[tokio::test]
    async fn local_storage_put_get_delete_and_list() {
        let dir = temp_dir("roundtrip");
        let storage = LocalStorage::new(dir.clone()).expect("storage");
        storage
            .put("clean/abc.txt", Bytes::from_static(b"hello"), "text/plain")
            .await
            .expect("put");
        assert_eq!(
            storage.get("clean/abc.txt").await.expect("get"),
            Bytes::from_static(b"hello")
        );
        let source = dir.join("sumber.bin");
        std::fs::write(&source, b"dari berkas").expect("source");
        storage
            .put_file("clean/abc.txt", &source, "text/plain")
            .await
            .expect("put_file replaces the object");
        assert_opens(&storage, "clean/abc.txt", b"dari berkas").await;
        let listed = storage.list("clean/").await.expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].key, "clean/abc.txt");
        storage.delete("clean/abc.txt").await.expect("delete");
        assert!(matches!(
            storage.get("clean/abc.txt").await,
            Err(StorageError::NotFound)
        ));
        assert!(matches!(
            storage.open("clean/abc.txt").await,
            Err(StorageError::NotFound)
        ));
        storage
            .delete("clean/abc.txt")
            .await
            .expect("idempotent delete");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Exercises the real AWS SDK S3 adapter against any S3-compatible endpoint
    /// (MinIO, LocalStack, or a managed staging bucket). Skipped unless
    /// `TEST_S3_ENDPOINT`, `TEST_S3_BUCKET`, `TEST_S3_ACCESS_KEY_ID`, and
    /// `TEST_S3_SECRET_ACCESS_KEY` are set; `TEST_S3_REGION` defaults to
    /// `us-east-1`. The test only touches keys it creates and deletes them.
    #[tokio::test]
    async fn s3_storage_roundtrip_against_compatible_endpoint() {
        let Ok(endpoint) = std::env::var("TEST_S3_ENDPOINT") else {
            eprintln!(
                "SKIP s3_storage_roundtrip_against_compatible_endpoint: TEST_S3_ENDPOINT is not set"
            );
            return;
        };
        let bucket = std::env::var("TEST_S3_BUCKET").expect("TEST_S3_BUCKET");
        let access_key_id = std::env::var("TEST_S3_ACCESS_KEY_ID").expect("TEST_S3_ACCESS_KEY_ID");
        let secret_access_key =
            std::env::var("TEST_S3_SECRET_ACCESS_KEY").expect("TEST_S3_SECRET_ACCESS_KEY");
        let region = std::env::var("TEST_S3_REGION").unwrap_or_else(|_| "us-east-1".to_string());
        let storage = S3Storage::new(
            bucket.clone(),
            region,
            Some(endpoint),
            access_key_id,
            secret_access_key,
            true,
        )
        .await
        .expect("s3 storage");

        storage.health_check().await.expect("bucket is reachable");

        let id = Uuid::new_v4();
        let clean_key = format!("clean/{id}.pdf");
        let quarantine_key = format!("quarantine/{id}.pdf");
        let payload = Bytes::from_static(b"%PDF-1.7 s3 roundtrip payload");

        storage
            .put(&clean_key, payload.clone(), "application/pdf")
            .await
            .expect("put clean");
        storage
            .put(&quarantine_key, payload.clone(), "application/pdf")
            .await
            .expect("put quarantine");
        assert_eq!(storage.get(&clean_key).await.expect("get clean"), payload);
        let source = temp_dir("s3-source");
        std::fs::write(&source, &payload).expect("source");
        storage
            .put_file(&clean_key, &source, "application/pdf")
            .await
            .expect("put file");
        let _ = std::fs::remove_file(&source);
        assert_opens(&storage, &clean_key, &payload).await;

        // The bucket must be private: an anonymous client without credentials
        // gets no object bytes and cannot list the bucket.
        let endpoint = std::env::var("TEST_S3_ENDPOINT").expect("TEST_S3_ENDPOINT");
        let anonymous = reqwest::Client::new();
        let anonymous_get = anonymous
            .get(format!(
                "{}/{}/{}",
                endpoint.trim_end_matches('/'),
                bucket,
                clean_key
            ))
            .send()
            .await
            .expect("anonymous object request");
        assert!(
            matches!(anonymous_get.status().as_u16(), 401 | 403 | 404),
            "anonymous object GET must be denied, got {}",
            anonymous_get.status()
        );
        let anonymous_list = anonymous
            .get(format!(
                "{}/{}?list-type=2",
                endpoint.trim_end_matches('/'),
                bucket
            ))
            .send()
            .await
            .expect("anonymous list request");
        assert!(
            matches!(anonymous_list.status().as_u16(), 401 | 403 | 404),
            "anonymous bucket listing must be denied, got {}",
            anonymous_list.status()
        );

        let clean_objects = storage.list("clean/").await.expect("list clean");
        let listed = clean_objects
            .iter()
            .find(|object| object.key == clean_key)
            .expect("clean object listed");
        assert!(listed.last_modified.is_some());
        assert!(
            clean_objects
                .iter()
                .all(|object| object.key != quarantine_key),
            "prefix listing must not leak quarantine objects"
        );

        storage.delete(&clean_key).await.expect("delete clean");
        assert!(matches!(
            storage.get(&clean_key).await,
            Err(StorageError::NotFound)
        ));
        storage
            .delete(&clean_key)
            .await
            .expect("idempotent delete of missing key");
        storage
            .delete(&quarantine_key)
            .await
            .expect("delete quarantine");

        // A missing bucket or bad endpoint must surface as a backend error,
        // never as success (fail-closed).
        let broken = S3Storage::new(
            "keepsafe-bucket-that-does-not-exist".to_string(),
            "us-east-1".to_string(),
            Some(std::env::var("TEST_S3_ENDPOINT").unwrap_or_default()),
            "wrong".to_string(),
            "wrong".to_string(),
            true,
        )
        .await
        .expect("client");
        assert!(broken.health_check().await.is_err());
    }

    #[tokio::test]
    async fn local_storage_rejects_traversal_keys() {
        let dir = temp_dir("traversal");
        let storage = LocalStorage::new(dir.clone()).expect("storage");
        assert!(matches!(
            storage.get("../secret").await,
            Err(StorageError::Backend(_))
        ));
        assert!(matches!(
            storage.get("clean/../secret").await,
            Err(StorageError::Backend(_))
        ));
        assert!(matches!(
            storage.get("C:\\secret").await,
            Err(StorageError::Backend(_))
        ));
        let _ = std::fs::remove_dir_all(dir);
    }
}
