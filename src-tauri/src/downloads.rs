//! Static download pipeline for remote wallpapers.
//!
//! Downloads are validated before any request is made, streamed with a hard
//! size cap, decoded as a supported still image, de-duplicated by source and
//! by content hash, and only then copied into the managed library. Progress
//! is reported through a caller-supplied event sink so Tauri commands and
//! tests share exactly the same code path.

use crate::db::Db;
use crate::models::{
    DownloadEvent, DownloadState, Origin, RemoteWallpaper, Wallpaper, WallpaperKind,
};
use crate::paths::AppPaths;
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;
use uuid::Uuid;

/// Hard cap for a single download in production (100 MB).
pub const MAX_DOWNLOAD_BYTES: u64 = 100 * 1024 * 1024;

const PROGRESS_BYTES: u64 = 64 * 1024;
const PROGRESS_TIME: Duration = Duration::from_millis(100);

const RATE_LIMIT_MESSAGE: &str =
    "The provider is rate-limiting requests. Wait a minute and try again.";
const TOO_LARGE_MESSAGE: &str = "The image is too large to download (over the size limit).";
const NOT_IMAGE_MESSAGE: &str = "The provider returned a file that is not a supported image.";

/// Where the allowed download hosts come from.
///
/// `Any` is a test-only escape hatch for local mock servers: it skips both
/// host and `https` checks. Production always uses `Providers`.
#[derive(Debug, Clone, PartialEq)]
pub enum AllowedHosts {
    /// Delegate to `providers::allowed_download_hosts`.
    Providers,
    /// Explicit list used for both full and thumbnail URLs.
    List(&'static [&'static str]),
    /// Skip host and scheme checks (local mock servers in tests).
    Any,
}

// ---- IMPLEMENTATION ----

fn validate(item: &RemoteWallpaper, hosts: &AllowedHosts) -> Result<Origin, String> {
    let origin = match item.provider.as_str() {
        "wallhaven" => Origin::Wallhaven,
        "wikimedia" => Origin::Wikimedia,
        "nasa" => Origin::Nasa,
        "cleveland" => Origin::Cleveland,
        "unsplash" => Origin::Unsplash,
        "pixabay" => Origin::Pixabay,
        "danbooru" => Origin::Danbooru,
        "e621" => Origin::E621,
        "yandere" => Origin::Yandere,
        "gelbooru" => Origin::Gelbooru,
        "rule34" => Origin::Rule34,
        other => return Err(format!("Unknown provider: {other}")),
    };
    if origin == Origin::Wikimedia
        && (item.author.as_deref().unwrap_or("").is_empty()
            || item.license.as_deref().unwrap_or("").is_empty()
            || item.source_url.trim().is_empty())
    {
        return Err("Wikimedia downloads require author and license information".to_string());
    }
    if *hosts == AllowedHosts::Any {
        return Ok(origin);
    }

    let allowed = match hosts {
        AllowedHosts::Providers => {
            crate::providers::allowed_download_hosts(&item.provider).unwrap_or(&[])
        }
        AllowedHosts::List(list) => list,
        AllowedHosts::Any => unreachable!(),
    };
    let check = |url: &str, label: &str| -> Result<(), String> {
        let parsed = Url::parse(url).map_err(|_| format!("Invalid {label} URL"))?;
        if parsed.scheme() != "https" {
            return Err(format!("{label} URL must be https"));
        }
        let host = parsed.host_str().unwrap_or("");
        if !allowed.iter().any(|name| name.eq_ignore_ascii_case(host)) {
            return Err(format!("{label} host is not allowed: {host}"));
        }
        Ok(())
    };
    check(&item.full_url, "download")?;
    {
        let parsed = Url::parse(&item.source_url).map_err(|_| "Invalid source URL".to_string())?;
        if parsed.scheme() != "https" {
            return Err("source URL must be https".to_string());
        }
    }
    {
        let parsed = Url::parse(&item.thumb_url).map_err(|_| "Invalid thumbnail URL".to_string())?;
        if parsed.scheme() != "https" {
            return Err("thumbnail URL must be https".to_string());
        }
        let host = parsed.host_str().unwrap_or("");
        let thumb_allowed = match &item.provider[..] {
            "wallhaven" => host.eq_ignore_ascii_case("th.wallhaven.cc") || allowed.iter().any(|name| name.eq_ignore_ascii_case(host)),
            "wikimedia" => host.eq_ignore_ascii_case("upload.wikimedia.org"),
            _ => allowed.iter().any(|name| name.eq_ignore_ascii_case(host)),
        };
        if !thumb_allowed {
            return Err(format!("thumbnail host is not allowed: {host}"));
        }
    }
    Ok(origin)
}

fn check_stream_limit(max: u64, received: u64) -> Result<(), String> {
    if received > max {
        Err(TOO_LARGE_MESSAGE.to_string())
    } else {
        Ok(())
    }
}

struct InFlightGuard(Arc<Mutex<HashSet<String>>>, String);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.lock().unwrap().remove(&self.1);
    }
}

pub struct DownloadManager {
    paths: AppPaths,
    db: Db,
    client: reqwest::Client,
    allowed_hosts: AllowedHosts,
    max_bytes: u64,
    in_flight: Arc<Mutex<HashSet<String>>>,
}

impl DownloadManager {
    pub fn new(paths: AppPaths, db: Db, client: reqwest::Client) -> Self {
        Self {
            paths,
            db,
            client,
            allowed_hosts: AllowedHosts::Providers,
            max_bytes: MAX_DOWNLOAD_BYTES,
            in_flight: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn with_policy(mut self, hosts: AllowedHosts) -> Self {
        self.allowed_hosts = hosts;
        self
    }

    pub fn max_bytes(mut self, max: u64) -> Self {
        self.max_bytes = max;
        self
    }

    pub async fn download(
        &self,
        item: RemoteWallpaper,
        emit: &impl Fn(DownloadEvent),
        changed: &impl Fn(),
    ) -> Result<Wallpaper, String> {
        let task_id = Uuid::new_v4().to_string();
        let make_event = |state: DownloadState, received: u64, error: Option<String>, id: Option<String>| DownloadEvent {
            task_id: task_id.clone(),
            provider: item.provider.clone(),
            remote_id: item.remote_id.clone(),
            title: item.title.clone(),
            received,
            total: item.file_size,
            state,
            error,
            wallpaper_id: id,
        };

        let origin = validate(&item, &self.allowed_hosts)?;
        if let Some(existing) = self.db.find_by_source(&origin, &item.remote_id) {
            return Ok(existing);
        }

        let key = format!("{}:{}", item.provider, item.remote_id);
        {
            let mut in_flight = self.in_flight.lock().unwrap();
            if !in_flight.insert(key.clone()) {
                return Err("Already downloading this wallpaper".to_string());
            }
        }
        let _guard = InFlightGuard(Arc::clone(&self.in_flight), key);

        let result = self
            .download_inner(&item, origin, &task_id, emit)
            .await;
        match result {
            Ok(wallpaper) => {
                emit(make_event(DownloadState::Done, wallpaper.file_size, None, Some(wallpaper.id.clone())));
                changed();
                Ok(wallpaper)
            }
            Err(error) => {
                emit(make_event(DownloadState::Failed, 0, Some(error.clone()), None));
                Err(error)
            }
        }
    }
}

impl DownloadManager {
    async fn download_inner(
        &self,
        item: &RemoteWallpaper,
        origin: Origin,
        task_id: &str,
        emit: &impl Fn(DownloadEvent),
    ) -> Result<Wallpaper, String> {
        emit(DownloadEvent {
            task_id: task_id.to_string(),
            provider: item.provider.clone(),
            remote_id: item.remote_id.clone(),
            title: item.title.clone(),
            received: 0,
            total: item.file_size,
            state: DownloadState::Queued,
            error: None,
            wallpaper_id: None,
        });

        let response = self
            .client
            .get(&item.full_url)
            .send()
            .await
            .map_err(|e| format!("Download failed: {e}"))?;
        if response.status() == 429 {
            return Err(RATE_LIMIT_MESSAGE.to_string());
        }
        if !response.status().is_success() {
            return Err(format!("Download failed (HTTP {}).", response.status().as_u16()));
        }
        if let Some(length) = response.content_length() {
            check_stream_limit(self.max_bytes, length)?;
        }

        let part = self.paths.downloads_dir.join(format!("{task_id}.part"));
        let mut bytes = Vec::new();
        let mut stream = response.bytes_stream();
        let mut last_emit = Instant::now();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("Download failed: {e}"))?;
            bytes.extend_from_slice(&chunk);
            check_stream_limit(self.max_bytes, bytes.len() as u64)?;
            if bytes.len() as u64 >= 64 * 1024 && last_emit.elapsed() >= Duration::from_millis(100) {
                emit(DownloadEvent {
                    task_id: task_id.to_string(),
                    provider: item.provider.clone(),
                    remote_id: item.remote_id.clone(),
                    title: item.title.clone(),
                    received: bytes.len() as u64,
                    total: item.file_size,
                    state: DownloadState::Downloading,
                    error: None,
                    wallpaper_id: None,
                });
                last_emit = Instant::now();
            }
        }
        emit(DownloadEvent {
            task_id: task_id.to_string(),
            provider: item.provider.clone(),
            remote_id: item.remote_id.clone(),
            title: item.title.clone(),
            received: bytes.len() as u64,
            total: item.file_size,
            state: DownloadState::Downloading,
            error: None,
            wallpaper_id: None,
        });

        let format = match image::guess_format(&bytes) {
            Ok(image::ImageFormat::Jpeg) => "jpg",
            Ok(image::ImageFormat::Png) => "png",
            Ok(image::ImageFormat::WebP) => "webp",
            Ok(image::ImageFormat::Bmp) => "bmp",
            _ => return Err(NOT_IMAGE_MESSAGE.to_string()),
        };
        let image = image::load_from_memory(&bytes)
            .map_err(|_| NOT_IMAGE_MESSAGE.to_string())?;
        use image::GenericImageView;
        let (width, height) = image.dimensions();

        use sha2::{Digest, Sha256};
        let hash = hex::encode(Sha256::digest(&bytes));
        if let Some(existing) = self.db.find_by_hash(&hash) {
            let _ = std::fs::remove_file(&part);
            return Ok(existing);
        }

        let id = Uuid::new_v4().to_string();
        let dest = self.paths.downloads_dir.join(format!("{id}.{format}"));
        std::fs::write(&part, &bytes).map_err(|e| format!("could not write download: {e}"))?;
        std::fs::rename(&part, &dest).map_err(|e| format!("could not store download: {e}"))?;
        let thumb = self.paths.thumbs_dir.join(format!("{id}.jpg"));
        let thumb_ok = crate::thumbnails::generate_static(&dest, &thumb, 640).is_ok();
        let accent = crate::thumbnails::accent_color(&dest);

        let wallpaper = Wallpaper {
            id,
            kind: WallpaperKind::Image,
            title: if item.title.trim().is_empty() {
                item.remote_id.clone()
            } else {
                item.title.clone()
            },
            path: dest.to_string_lossy().into_owned(),
            thumb_path: if thumb_ok { Some(thumb.to_string_lossy().into_owned()) } else { None },
            file_name: item.remote_id.clone(),
            format: format.to_string(),
            file_size: bytes.len() as u64,
            width: Some(width),
            height: Some(height),
            duration_ms: None,
            favorite: false,
            origin,
            accent_color: accent,
            source_id: Some(item.remote_id.clone()),
            source_url: Some(item.source_url.clone()),
            author: item.author.clone(),
            license: item.license.clone(),
            license_url: item.license_url.clone(),
            credit_text: item.credit_text.clone(),
            added_at: SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64,
        };

        if let Err(error) = self.db.insert(&wallpaper, &hash) {
            let _ = std::fs::remove_file(&dest);
            if thumb_ok { let _ = std::fs::remove_file(&thumb); }
            if let Some(existing) = self.db.find_by_hash(&hash).or_else(|| self.db.find_by_source(&origin, &item.remote_id)) {
                return Ok(existing);
            }
            return Err(error.to_string());
        }
        Ok(wallpaper)
    }
}

// ---- END IMPLEMENTATION ----

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn png_bytes() -> Vec<u8> {
        let mut img = image::RgbImage::new(8, 6);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            *pixel = image::Rgb([(x * 30) as u8, (y * 40) as u8, 128]);
        }
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    fn test_client() -> reqwest::Client {
        reqwest::Client::builder().https_only(false).build().unwrap()
    }

    fn sample_item() -> RemoteWallpaper {
        RemoteWallpaper {
            provider: "wallhaven".into(),
            remote_id: "abc123".into(),
            title: "Picture abc123".into(),
            thumb_url: "https://th.wallhaven.cc/lg/ab/abc123.jpg".into(),
            full_url: "https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg".into(),
            width: Some(8),
            height: Some(6),
            file_size: Some(1024),
            format: "png".into(),
            source_url: "https://wallhaven.cc/w/abc123".into(),
            author: Some("Jane Doe".into()),
            license: Some("CC BY-SA 4.0".into()),
            license_url: Some("https://example.org/license".into()),
            credit_text: Some("Jane Doe · CC BY-SA 4.0 · Wikimedia Commons".into()),
        }
    }

    fn remote(
        server: &MockServer,
        provider: &str,
        id: &str,
        file_path: &str,
        size: Option<u64>,
    ) -> RemoteWallpaper {
        let base = server.uri();
        RemoteWallpaper {
            provider: provider.into(),
            remote_id: id.into(),
            title: format!("Picture {id}"),
            thumb_url: format!("{base}/thumb.png"),
            full_url: format!("{base}{file_path}"),
            width: Some(8),
            height: Some(6),
            file_size: size,
            format: "png".into(),
            source_url: format!("{base}/source/{id}"),
            author: Some("Jane Doe".into()),
            license: Some("CC BY-SA 4.0".into()),
            license_url: Some("https://example.org/license".into()),
            credit_text: Some("Jane Doe · CC BY-SA 4.0 · Wikimedia Commons".into()),
        }
    }

    struct TestRig {
        _temp: tempfile::TempDir,
        manager: DownloadManager,
        events: Arc<Mutex<Vec<DownloadEvent>>>,
        changed: Arc<AtomicUsize>,
    }

    impl TestRig {
        fn new(hosts: AllowedHosts) -> Self {
            Self::with_limits(hosts, MAX_DOWNLOAD_BYTES)
        }

        fn with_limits(hosts: AllowedHosts, max_bytes: u64) -> Self {
            let temp = tempfile::tempdir().unwrap();
            let paths = AppPaths::at(temp.path());
            paths.ensure_dirs().unwrap();
            let db = Db::open_in_memory().unwrap();
            let manager = DownloadManager::new(paths, db, test_client())
                .with_policy(hosts)
                .max_bytes(max_bytes);
            Self {
                _temp: temp,
                manager,
                events: Arc::new(Mutex::new(Vec::new())),
                changed: Arc::new(AtomicUsize::new(0)),
            }
        }

        async fn run(&self, item: RemoteWallpaper) -> Result<Wallpaper, String> {
            let events = Arc::clone(&self.events);
            let changed = Arc::clone(&self.changed);
            self.manager
                .download(
                    item,
                    &move |event| events.lock().unwrap().push(event),
                    &move || {
                        changed.fetch_add(1, Ordering::SeqCst);
                    },
                )
                .await
        }

        fn snapshot(&self) -> Vec<DownloadEvent> {
            self.events.lock().unwrap().clone()
        }
    }

    #[tokio::test]
    async fn downloads_valid_png_and_emits_progress() {
        let png = png_bytes();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/file.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png.clone()))
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Any);
        let item = remote(&server, "wallhaven", "abc123", "/file.png", Some(png.len() as u64));
        let wallpaper = rig.run(item).await.expect("download should succeed");

        assert_eq!(wallpaper.kind, WallpaperKind::Image);
        assert_eq!(wallpaper.origin, Origin::Wallhaven);
        assert_eq!(wallpaper.source_id.as_deref(), Some("abc123"));
        assert_eq!(wallpaper.author.as_deref(), Some("Jane Doe"));
        assert_eq!(wallpaper.license.as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!(wallpaper.width, Some(8));
        assert_eq!(wallpaper.height, Some(6));
        let accent = wallpaper.accent_color.as_deref().expect("accent color");
        assert!(accent.starts_with('#') && accent.len() == 7, "accent = {accent}");

        assert_eq!(std::fs::read(&wallpaper.path).unwrap(), png);
        assert!(rig.manager.db.get(&wallpaper.id).is_some());
        let thumb = wallpaper.thumb_path.as_deref().expect("thumbnail path");
        assert!(std::fs::metadata(thumb).is_ok(), "thumbnail should exist");

        let events = rig.snapshot();
        assert_eq!(events.first().unwrap().state, DownloadState::Queued);
        assert!(events.iter().any(|e| e.state == DownloadState::Downloading));
        let last = events.last().unwrap();
        assert_eq!(last.state, DownloadState::Done);
        assert_eq!(last.wallpaper_id.as_deref(), Some(wallpaper.id.as_str()));
        assert_eq!(rig.changed.load(Ordering::SeqCst), 1);
        assert_eq!(std::fs::read_dir(&rig.manager.paths.downloads_dir).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn duplicate_remote_returns_existing_without_second_file() {
        let png = png_bytes();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/same.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png))
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Any);
        let item = remote(&server, "wallhaven", "same-id", "/same.png", None);
        let first = rig.run(item.clone()).await.unwrap();
        let second = rig.run(item).await.unwrap();

        assert_eq!(first.id, second.id);
        assert_eq!(rig.manager.db.counts().all, 1);
        assert_eq!(std::fs::read_dir(&rig.manager.paths.downloads_dir).unwrap().count(), 1);
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn identical_bytes_from_different_source_dedupes_by_hash() {
        let png = png_bytes();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/bytes.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png))
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Any);
        let first_item = remote(&server, "wallhaven", "source-a", "/bytes.png", None);
        let second_item = remote(&server, "wallhaven", "source-b", "/bytes.png", None);
        let first = rig.run(first_item).await.unwrap();
        let second = rig.run(second_item).await.unwrap();

        assert_eq!(first.id, second.id);
        assert_eq!(rig.manager.db.counts().all, 1);
        assert_eq!(std::fs::read_dir(&rig.manager.paths.downloads_dir).unwrap().count(), 1);
        assert_eq!(server.received_requests().await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn html_error_page_never_enters_library() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/error.html"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("Content-Type", "text/html")
                    .set_body_string("<html><body>Not found</body></html>"),
            )
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Any);
        let item = remote(&server, "wallhaven", "html", "/error.html", None);
        let error = rig.run(item).await.expect_err("html must be rejected");
        assert!(error.contains("not a supported image"), "{error}");

        assert_eq!(rig.manager.db.counts().all, 0);
        assert_eq!(std::fs::read_dir(&rig.manager.paths.downloads_dir).unwrap().count(), 0);
        assert!(rig.snapshot().iter().any(|e| {
            e.state == DownloadState::Failed && e.error.as_deref().is_some()
        }));
    }

    #[tokio::test]
    async fn rejects_disallowed_hosts_and_non_https_before_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png_bytes()))
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Providers);

        let mut http_item = remote(&server, "wallhaven", "http", "/file.png", None);
        http_item.source_url = "https://wallhaven.cc/w/http".into();
        assert!(rig.run(http_item).await.is_err(), "http full_url must be rejected");

        let mut evil_item = remote(&server, "wallhaven", "evil", "/file.png", None);
        evil_item.full_url = "https://evil.example/file.png".into();
        evil_item.thumb_url = "https://th.wallhaven.cc/x.jpg".into();
        evil_item.source_url = "https://wallhaven.cc/w/evil".into();
        assert!(rig.run(evil_item).await.is_err(), "unknown host must be rejected");

        assert_eq!(server.received_requests().await.unwrap().len(), 0);
        assert_eq!(rig.manager.db.counts().all, 0);
    }

    #[tokio::test]
    async fn aborts_oversize_by_content_length_and_by_streamed_bytes() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/length.png"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("Content-Length", "5000")
                    .set_body_bytes(vec![0u8; 5000]),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/stream.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0u8; 2000]))
            .mount(&server)
            .await;

        let rig = TestRig::with_limits(AllowedHosts::Any, 1024);
        for file_path in ["/length.png", "/stream.png"] {
            let item = remote(&server, "wallhaven", file_path, file_path, None);
            let error = rig.run(item).await.expect_err("oversize must be rejected");
            assert!(error.contains("too large"), "{error}");
            assert_eq!(rig.manager.db.counts().all, 0);
            assert_eq!(std::fs::read_dir(&rig.manager.paths.downloads_dir).unwrap().count(), 0);
        }
        assert!(rig.snapshot().iter().any(|e| e.state == DownloadState::Failed));
    }

    #[tokio::test]
    async fn maps_429_and_server_error_with_friendly_message() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rate.png"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/boom.png"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Any);
        let rate = rig
            .run(remote(&server, "wallhaven", "rate", "/rate.png", None))
            .await
            .expect_err("429 must fail");
        assert!(rate.contains("rate-limiting"), "{rate}");
        let boom = rig
            .run(remote(&server, "wallhaven", "boom", "/boom.png", None))
            .await
            .expect_err("500 must fail");
        assert!(boom.contains("HTTP 500"), "{boom}");

        assert_eq!(std::fs::read_dir(&rig.manager.paths.downloads_dir).unwrap().count(), 0);
        assert_eq!(rig.manager.db.counts().all, 0);
    }

    #[tokio::test]
    async fn concurrent_duplicate_download_is_rejected() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/slow.png"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(png_bytes())
                    .set_delay(Duration::from_millis(400)),
            )
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Any);
        let item = remote(&server, "wallhaven", "same", "/slow.png", None);
        let (first, second) = tokio::join!(rig.run(item.clone()), rig.run(item));

        assert!(first.is_ok(), "first download should succeed: {first:?}");
        let error = second.expect_err("second download must be rejected");
        assert!(error.contains("Already downloading"), "{error}");
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
        assert_eq!(rig.manager.db.counts().all, 1);
        assert_eq!(std::fs::read_dir(&rig.manager.paths.downloads_dir).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn wiki_item_missing_credit_is_rejected() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png_bytes()))
            .mount(&server)
            .await;

        let rig = TestRig::new(AllowedHosts::Any);

        let mut no_author = remote(&server, "wikimedia", "no-author", "/file.png", None);
        no_author.author = None;
        assert!(rig.run(no_author).await.is_err(), "author is required for Wikimedia");

        let mut no_license = remote(&server, "wikimedia", "no-license", "/file.png", None);
        no_license.license = None;
        assert!(rig.run(no_license).await.is_err(), "license is required for Wikimedia");

        let mut no_source = remote(&server, "wikimedia", "no-source", "/file.png", None);
        no_source.source_url = String::new();
        assert!(rig.run(no_source).await.is_err(), "source_url is required for Wikimedia");

        assert_eq!(server.received_requests().await.unwrap().len(), 0);
    }

    #[test]
    fn validation_rejects_unknown_provider_http_and_bad_urls() {
        let item = sample_item();
        assert_eq!(validate(&item, &AllowedHosts::Providers).unwrap(), Origin::Wallhaven);

        let mut unknown = item.clone();
        unknown.provider = "pexels".into();
        assert!(validate(&unknown, &AllowedHosts::Providers).is_err());

        let mut http = item.clone();
        http.full_url = "http://w.wallhaven.cc/x.jpg".into();
        assert!(validate(&http, &AllowedHosts::Providers).is_err());
        assert!(validate(&http, &AllowedHosts::Any).is_ok());

        let mut wrong_host = item.clone();
        wrong_host.full_url = "https://evil.example/x.jpg".into();
        assert!(validate(&wrong_host, &AllowedHosts::Providers).is_err());

        let mut bad_thumb = item.clone();
        bad_thumb.thumb_url = "https://evil.example/t.jpg".into();
        assert!(validate(&bad_thumb, &AllowedHosts::Providers).is_err());

        let mut api_cdn = sample_item();
        api_cdn.provider = "rule34".into();
        api_cdn.full_url = "https://api-cdn.rule34.xxx/images/1.jpg".into();
        api_cdn.thumb_url = "https://wimg.rule34.xxx/thumbnails/1.jpg".into();
        assert!(validate(&api_cdn, &AllowedHosts::Providers).is_err());

        let mut wiki = remote_for_wiki();
        assert_eq!(validate(&wiki, &AllowedHosts::Providers).unwrap(), Origin::Wikimedia);
        wiki.author = None;
        assert!(validate(&wiki, &AllowedHosts::Providers).is_err());

        for (provider, origin, full_url, thumb_url) in [
            (
                "danbooru",
                Origin::Danbooru,
                "https://cdn.donmai.us/original/ab/cd/abcd.jpg",
                "https://cdn.donmai.us/preview/ab/cd/abcd.jpg",
            ),
            (
                "e621",
                Origin::E621,
                "https://static1.e621.net/data/ab/cd/1.jpg",
                "https://static.e621.net/data/preview/ab/cd/1.jpg",
            ),
            (
                "yandere",
                Origin::Yandere,
                "https://files.yande.re/image/1.jpg",
                "https://assets.yande.re/data/preview/1.jpg",
            ),
            (
                "gelbooru",
                Origin::Gelbooru,
                "https://img.gelbooru.com/images/ab/cd/abcd.jpg",
                "https://img3.gelbooru.com/thumbnails/ab/cd/abcd.jpg",
            ),
            (
                "rule34",
                Origin::Rule34,
                "https://wimg.rule34.xxx/images/123/abcd.jpg",
                "https://himg.rule34.xxx/thumbnails/123/abcd.jpg",
            ),
        ] {
            let mut nsfw = sample_item();
            nsfw.provider = provider.into();
            nsfw.full_url = full_url.into();
            nsfw.thumb_url = thumb_url.into();
            assert_eq!(validate(&nsfw, &AllowedHosts::Providers).unwrap(), origin);
            nsfw.full_url = "https://evil.example/x.jpg".into();
            assert!(validate(&nsfw, &AllowedHosts::Providers).is_err());
        }
    }

    #[test]
    fn validation_maps_new_sfw_providers_and_rejects_foreign_hosts() {
        for (provider, origin, full_url, thumb_url) in [
            (
                "nasa",
                Origin::Nasa,
                "https://images-assets.nasa.gov/image/PIA14417/PIA14417~orig.jpg",
                "https://images-assets.nasa.gov/image/PIA14417/PIA14417~thumb.jpg",
            ),
            (
                "cleveland",
                Origin::Cleveland,
                "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_print.jpg",
                "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_web.jpg",
            ),
            (
                "unsplash",
                Origin::Unsplash,
                "https://images.unsplash.com/photo-1?ixid=abc&q=85",
                "https://images.unsplash.com/photo-1?ixid=abc&w=400",
            ),
            (
                "pixabay",
                Origin::Pixabay,
                "https://pixabay.com/get/abc_1280.jpg",
                "https://cdn.pixabay.com/photo/2013/10/15/09/12/tree-195893_150.jpg",
            ),
        ] {
            let mut item = sample_item();
            item.provider = provider.into();
            item.full_url = full_url.into();
            item.thumb_url = thumb_url.into();
            item.source_url = format!("https://example.org/{provider}");
            assert_eq!(validate(&item, &AllowedHosts::Providers).unwrap(), origin);

            let mut foreign_full = item.clone();
            foreign_full.full_url = "https://evil.example/x.jpg".into();
            assert!(
                validate(&foreign_full, &AllowedHosts::Providers).is_err(),
                "{provider} full host must be rejected"
            );

            let mut foreign_thumb = item.clone();
            foreign_thumb.thumb_url = "https://evil.example/t.jpg".into();
            assert!(
                validate(&foreign_thumb, &AllowedHosts::Providers).is_err(),
                "{provider} thumb host must be rejected"
            );

            let mut spoof = item.clone();
            spoof.full_url = format!("https://evil.example/{full_url}");
            assert!(
                validate(&spoof, &AllowedHosts::Providers).is_err(),
                "{provider} spoofed URL must be rejected"
            );

            let mut http = item.clone();
            http.full_url = full_url.replacen("https://", "http://", 1);
            assert!(
                validate(&http, &AllowedHosts::Providers).is_err(),
                "{provider} http URL must be rejected"
            );
        }

        // Pixabay allows either allowed host for full and thumb URLs.
        let mut pixabay = sample_item();
        pixabay.provider = "pixabay".into();
        pixabay.full_url = "https://cdn.pixabay.com/photo/1.jpg".into();
        pixabay.thumb_url = "https://pixabay.com/get/1_640.jpg".into();
        assert_eq!(validate(&pixabay, &AllowedHosts::Providers).unwrap(), Origin::Pixabay);
    }

    fn remote_for_wiki() -> RemoteWallpaper {
        let mut item = sample_item();
        item.provider = "wikimedia".into();
        item.full_url = "https://upload.wikimedia.org/wikipedia/commons/a/ab/x.jpg".into();
        item.thumb_url = "https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/x.jpg/640px-x.jpg".into();
        item.source_url = "https://commons.wikimedia.org/wiki/File:x.jpg".into();
        item
    }

    #[test]
    fn stream_limit_helper_enforces_the_cap() {
        assert!(check_stream_limit(1024, 0).is_ok());
        assert!(check_stream_limit(1024, 1024).is_ok());
        assert!(check_stream_limit(1024, 1025).is_err());
        assert!(check_stream_limit(u64::MAX, u64::MAX).is_ok());
    }
}
