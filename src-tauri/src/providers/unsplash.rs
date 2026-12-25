//! Unsplash static search provider (SFW, API key required).

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery, SortOrder};
use crate::providers::{PrepareDownloadFuture, SearchFuture, USER_AGENT};
use serde_json::Value;

pub const DEFAULT_BASE_URL: &str = "https://api.unsplash.com";
const PAGE_SIZE: u32 = 24;
const ERR_MISSING_CREDENTIALS: &str = "Unsplash needs an API key. Add it in Settings.";
const ERR_BAD_CREDENTIALS: &str = "Unsplash rejected the API key. Check it in Settings.";
const ERR_RATE_LIMIT: &str = "Unsplash is rate-limiting requests. Wait a minute and try again.";

pub struct UnsplashProvider {
    client: reqwest::Client,
    tracking_client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

fn build_tracking_client(https_only: bool) -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .https_only(https_only)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("could not build Unsplash tracking client")
}

impl UnsplashProvider {
    pub fn new(client: reqwest::Client, credentials: Credentials) -> Self {
        Self {
            client,
            tracking_client: build_tracking_client(true),
            base_url: DEFAULT_BASE_URL.to_string(),
            credentials,
        }
    }

    /// Test constructor: allows a local `wiremock` server and plain HTTP.
    pub fn with_base_url(base_url: impl Into<String>, credentials: Credentials) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("could not build Unsplash test client");
        Self::with_client_and_base_url(client, base_url, credentials)
    }

    pub fn with_client_and_base_url(
        client: reqwest::Client,
        base_url: impl Into<String>,
        credentials: Credentials,
    ) -> Self {
        Self {
            client,
            tracking_client: build_tracking_client(false),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            credentials,
        }
    }

    pub fn with_credentials(mut self, credentials: Credentials) -> Self {
        self.credentials = credentials;
        self
    }

    fn authorization(&self) -> Result<String, String> {
        self.credentials
            .get("unsplash")
            .map(|credential| format!("Client-ID {}", credential.secret))
            .ok_or_else(|| ERR_MISSING_CREDENTIALS.to_string())
    }
}

impl crate::providers::Provider for UnsplashProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "unsplash".to_string(),
            name: "Unsplash".to_string(),
            static_only: true,
            filters: vec!["minWidth".into(), "sort".into()],
            requires_credentials: true,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }

    fn prepare_download<'a>(&'a self, remote_id: &'a str) -> PrepareDownloadFuture<'a> {
        Box::pin(self.prepare_download_impl(remote_id))
    }
}

fn safe_photo_id(raw: &str) -> Option<&str> {
    let id = raw.trim();
    let safe = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    safe.then_some(id)
}

fn parse_positive_u32(value: Option<&Value>) -> Option<u32> {
    let n = value?.as_u64()?;
    (n > 0 && n <= u32::MAX as u64).then_some(n as u32)
}

fn image_format(url: &str) -> &'static str {
    let parsed = match url::Url::parse(url) {
        Ok(parsed) => parsed,
        Err(_) => return "jpg",
    };
    let ext = parsed
        .path()
        .rsplit('/')
        .next()
        .and_then(|file| file.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase());
    match ext.as_deref() {
        Some("png") => "png",
        Some("webp") => "webp",
        _ => "jpg",
    }
}

fn valid_image_url(url: &str) -> bool {
    if url.chars().any(char::is_whitespace) {
        return false;
    }
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let Some(allowed) = crate::providers::allowed_download_hosts("unsplash") else {
        return false;
    };
    allowed.iter().any(|name| name.eq_ignore_ascii_case(host))
}

fn map_photo(entry: &Value, min_width: Option<u32>) -> Option<RemoteWallpaper> {
    let id = safe_photo_id(entry.get("id")?.as_str()?)?;
    let urls = entry.get("urls")?;
    let full_url = urls
        .get("full")
        .and_then(Value::as_str)
        .or_else(|| urls.get("raw").and_then(Value::as_str))?;
    let thumb_url = urls
        .get("small")
        .and_then(Value::as_str)
        .or_else(|| urls.get("regular").and_then(Value::as_str))
        .or_else(|| urls.get("thumb").and_then(Value::as_str))?;
    if !valid_image_url(full_url) || !valid_image_url(thumb_url) {
        return None;
    }
    let width = parse_positive_u32(entry.get("width"));
    let height = parse_positive_u32(entry.get("height"));
    if let Some(min) = min_width {
        if width.unwrap_or(0) < min {
            return None;
        }
    }
    let title = entry
        .get("description")
        .and_then(Value::as_str)
        .or_else(|| entry.get("alt_description").and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Unsplash {id}"));
    let author = entry
        .get("user")
        .and_then(|user| user.get("name").and_then(Value::as_str))
        .or_else(|| entry.get("user").and_then(|user| user.get("username").and_then(Value::as_str)))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let source_url = entry
        .get("links")
        .and_then(|links| links.get("html"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://unsplash.com/photos/{id}"));
    let credit_text = match &author {
        Some(author) => format!("{author} · Unsplash"),
        None => "Unsplash".to_string(),
    };
    Some(RemoteWallpaper {
        provider: "unsplash".to_string(),
        remote_id: id.to_string(),
        title,
        thumb_url: thumb_url.to_string(),
        full_url: full_url.to_string(),
        width,
        height,
        file_size: None,
        format: image_format(full_url).to_string(),
        source_url,
        author,
        license: Some("Unsplash License".to_string()),
        license_url: Some("https://unsplash.com/license".to_string()),
        credit_text: Some(credit_text),
    })
}

impl UnsplashProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        let authorization = self.authorization()?;
        let text = query.text.trim();
        if text.is_empty() {
            return Ok(SearchPage {
                items: Vec::new(),
                page: query.page,
                has_more: false,
                total: None,
            });
        }
        let page = query.page.max(1);
        let order = match query.sort {
            SortOrder::Latest => "latest",
            SortOrder::Relevance | SortOrder::Popular => "relevant",
        };
        let params: Vec<(&str, String)> = vec![
            ("query", text.to_string()),
            ("page", page.to_string()),
            ("per_page", PAGE_SIZE.to_string()),
            ("content_filter", "high".to_string()),
            ("order_by", order.to_string()),
        ];
        let response = self
            .client
            .get(format!("{}/search/photos", self.base_url))
            .header("Authorization", authorization)
            .header("Accept-Version", "v1")
            .query(&params)
            .send()
            .await
            .map_err(|e| format!("Could not reach Unsplash: {e}"))?;
        let status = response.status().as_u16();
        if status == 401 || status == 403 {
            return Err(ERR_BAD_CREDENTIALS.to_string());
        }
        if status == 429 {
            return Err(ERR_RATE_LIMIT.to_string());
        }
        if status == 400 || status == 422 {
            return Err("Unsplash rejected the search query. Try fewer or simpler terms.".to_string());
        }
        if !response.status().is_success() {
            return Err("Unsplash is temporarily unavailable. Try again later.".to_string());
        }
        let body: Value = response
            .json()
            .await
            .map_err(|e| format!("Unsplash returned invalid data: {e}"))?;
        let entries = body["results"].as_array().cloned().unwrap_or_default();
        let items = entries
            .iter()
            .filter_map(|entry| map_photo(entry, query.min_width))
            .collect();
        let total_pages = body["total_pages"].as_u64().unwrap_or(0) as u32;
        let has_more = if total_pages > 0 {
            page < total_pages
        } else {
            entries.len() >= PAGE_SIZE as usize
        };
        let total = body["total"].as_u64().and_then(|n| u32::try_from(n).ok());
        Ok(SearchPage {
            items,
            page,
            has_more,
            total,
        })
    }

    async fn prepare_download_impl(&self, remote_id: &str) -> Result<(), String> {
        let authorization = self.authorization()?;
        let id = safe_photo_id(remote_id)
            .ok_or_else(|| "Unsplash photo id is invalid.".to_string())?;
        let response = self
            .tracking_client
            .get(format!("{}/photos/{id}/download", self.base_url))
            .header("Authorization", authorization)
            .header("Accept-Version", "v1")
            .send()
            .await
            .map_err(|e| format!("Could not record the Unsplash download: {e}"))?;
        let status = response.status().as_u16();
        if status == 401 || status == 403 {
            return Err(ERR_BAD_CREDENTIALS.to_string());
        }
        if status == 429 {
            return Err(ERR_RATE_LIMIT.to_string());
        }
        if response.status().is_success() || response.status().is_redirection() {
            return Ok(());
        }
        Err("Unsplash could not record the download. Try again later.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AspectFilter, SortOrder};
    use crate::providers::Provider;
    use serde_json::json;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_string(),
            page: 1,
            min_width: None,
            aspect: AspectFilter::Any,
            sort: SortOrder::Relevance,
        }
    }

    fn credentials() -> Credentials {
        let credentials = Credentials::in_memory();
        credentials.set("unsplash", "", "test-key").unwrap();
        credentials
    }

    fn photo() -> Value {
        json!({
            "id": "eOpewngf68w",
            "width": 5472,
            "height": 3648,
            "description": "Mountain lake at dusk",
            "alt_description": "lake",
            "urls": {
                "raw": "https://images.unsplash.com/photo-1?raw=1",
                "full": "https://images.unsplash.com/photo-1?ixid=abc&q=85",
                "small": "https://images.unsplash.com/photo-1?ixid=abc&w=400"
            },
            "links": {
                "html": "https://unsplash.com/photos/eOpewngf68w",
                "download_location": "https://api.unsplash.com/photos/eOpewngf68w/download?ixid=abc"
            },
            "user": {"name": "Jane Doe", "username": "janedoe"}
        })
    }

    #[test]
    fn info_matches_contract() {
        let info = UnsplashProvider::with_base_url("http://localhost", credentials()).info();
        assert_eq!(info.id, "unsplash");
        assert_eq!(info.name, "Unsplash");
        assert!(info.static_only);
        assert_eq!(info.filters, vec!["minWidth", "sort"]);
        assert!(info.requires_credentials);
    }

    #[tokio::test]
    async fn search_sends_key_and_maps_photo() {
        let server = MockServer::start().await;
        let body = json!({"total": 42, "total_pages": 3, "results": [photo()]});
        Mock::given(method("GET"))
            .and(path("/search/photos"))
            .and(header("authorization", "Client-ID test-key"))
            .and(query_param("query", "lake"))
            .and(query_param("page", "2"))
            .and(query_param("per_page", "24"))
            .and(query_param("content_filter", "high"))
            .and(query_param("order_by", "relevant"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .expect(1)
            .mount(&server)
            .await;
        let provider = UnsplashProvider::with_base_url(server.uri(), credentials());
        let page = provider
            .search(&SearchQuery { page: 2, ..query(" lake ") })
            .await
            .expect("search should succeed");
        assert_eq!(page.total, Some(42));
        assert!(page.has_more);
        let item = &page.items[0];
        assert_eq!(item.provider, "unsplash");
        assert_eq!(item.remote_id, "eOpewngf68w");
        assert_eq!(item.title, "Mountain lake at dusk");
        assert_eq!(item.full_url, "https://images.unsplash.com/photo-1?ixid=abc&q=85");
        assert_eq!(item.thumb_url, "https://images.unsplash.com/photo-1?ixid=abc&w=400");
        assert_eq!(item.width, Some(5472));
        assert_eq!(item.format, "jpg");
        assert_eq!(item.author.as_deref(), Some("Jane Doe"));
        assert_eq!(item.source_url, "https://unsplash.com/photos/eOpewngf68w");
        server.verify().await;
    }

    #[tokio::test]
    async fn missing_key_is_rejected_before_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&server)
            .await;
        let provider = UnsplashProvider::with_base_url(server.uri(), Credentials::in_memory());
        let err = provider.search(&query("lake")).await.unwrap_err();
        assert_eq!(err, ERR_MISSING_CREDENTIALS);
        server.verify().await;
    }

    #[tokio::test]
    async fn search_skips_foreign_hosts_and_narrow_photos() {
        let mut foreign = photo();
        foreign["id"] = json!("foreign123");
        foreign["urls"]["full"] = json!("https://evil.example/photo.jpg");
        let mut narrow = photo();
        narrow["id"] = json!("narrow123");
        narrow["width"] = json!(800);
        let body = json!({"total": 2, "total_pages": 1, "results": [foreign, narrow]});
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search/photos"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        let provider = UnsplashProvider::with_base_url(server.uri(), credentials());
        let page = provider
            .search(&SearchQuery { min_width: Some(1920), ..query("lake") })
            .await
            .expect("search should succeed");
        assert!(page.items.is_empty());
    }

    #[tokio::test]
    async fn prepare_download_triggers_tracking_endpoint_without_following_redirects() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/photos/eOpewngf68w/download"))
            .and(header("authorization", "Client-ID test-key"))
            .and(header("accept-version", "v1"))
            .respond_with(ResponseTemplate::new(302).insert_header("Location", "/redirected"))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/redirected"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        let provider = UnsplashProvider::with_base_url(server.uri(), credentials());
        provider.prepare_download("eOpewngf68w").await.expect("trigger should succeed");
        server.verify().await;
        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url.path(), "/photos/eOpewngf68w/download");
    }

    #[tokio::test]
    async fn prepare_download_rejects_bad_id_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&server)
            .await;
        let provider = UnsplashProvider::with_base_url(server.uri(), credentials());
        for bad in ["", "   ", "../other", "a/b", "a?b=1", "a b", &"x".repeat(129)] {
            assert!(
                provider.prepare_download(bad).await.is_err(),
                "id {bad:?} must be rejected"
            );
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn prepare_download_fails_closed_when_tracking_fails_or_key_missing() {
        for (status, expected) in [
            (401u16, ERR_BAD_CREDENTIALS),
            (403, ERR_BAD_CREDENTIALS),
            (429, ERR_RATE_LIMIT),
            (500, "Unsplash could not record the download. Try again later."),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/photos/eOpewngf68w/download"))
                .respond_with(ResponseTemplate::new(status))
                .expect(1)
                .mount(&server)
                .await;
            let provider = UnsplashProvider::with_base_url(server.uri(), credentials());
            let err = provider.prepare_download("eOpewngf68w").await.unwrap_err();
            assert_eq!(err, expected, "status {status}");
            assert!(!err.contains("test-key"), "error leaked key: {err}");
            server.verify().await;
        }

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&server)
            .await;
        let provider = UnsplashProvider::with_base_url(server.uri(), Credentials::in_memory());
        let err = provider.prepare_download("eOpewngf68w").await.unwrap_err();
        assert_eq!(err, ERR_MISSING_CREDENTIALS);
        server.verify().await;
    }

    #[tokio::test]
    async fn empty_query_returns_empty_page_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&server)
            .await;
        let provider = UnsplashProvider::with_base_url(server.uri(), credentials());
        let page = provider.search(&query("   ")).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        server.verify().await;
    }
}
