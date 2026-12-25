//! Pixabay static search provider (SFW, API key required).

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery, SortOrder};
use crate::providers::{SearchFuture, USER_AGENT};
use serde_json::Value;

pub const DEFAULT_BASE_URL: &str = "https://pixabay.com";
const PAGE_SIZE: u32 = 24;
const ERR_MISSING_CREDENTIALS: &str = "Pixabay needs an API key. Add it in Settings.";
const ERR_BAD_CREDENTIALS: &str = "Pixabay rejected the API key. Check it in Settings.";
const ERR_RATE_LIMIT: &str = "Pixabay is rate-limiting requests. Wait a minute and try again.";

pub struct PixabayProvider {
    client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

impl PixabayProvider {
    pub fn new(client: reqwest::Client, credentials: Credentials) -> Self {
        Self::with_client_and_base_url(client, DEFAULT_BASE_URL, credentials)
    }

    /// Test constructor: allows a local `wiremock` server and plain HTTP.
    pub fn with_base_url(base_url: impl Into<String>, credentials: Credentials) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("could not build Pixabay test client");
        Self::with_client_and_base_url(client, base_url, credentials)
    }

    pub fn with_client_and_base_url(
        client: reqwest::Client,
        base_url: impl Into<String>,
        credentials: Credentials,
    ) -> Self {
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            credentials,
        }
    }

    pub fn with_credentials(mut self, credentials: Credentials) -> Self {
        self.credentials = credentials;
        self
    }
}

impl crate::providers::Provider for PixabayProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "pixabay".to_string(),
            name: "Pixabay".to_string(),
            static_only: true,
            filters: vec!["minWidth".into(), "sort".into()],
            requires_credentials: true,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

fn parse_positive_u32(value: Option<&Value>) -> Option<u32> {
    let n = value?.as_u64()?;
    (n > 0 && n <= u32::MAX as u64).then_some(n as u32)
}

fn image_format(url: &str) -> Option<&'static str> {
    let parsed = url::Url::parse(url).ok()?;
    let file = parsed.path().rsplit('/').next()?;
    let ext = file.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some("jpg"),
        "png" => Some("png"),
        "webp" => Some("webp"),
        _ => None,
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
    let Some(allowed) = crate::providers::allowed_download_hosts("pixabay") else {
        return false;
    };
    image_format(url).is_some()
        && allowed.iter().any(|name| name.eq_ignore_ascii_case(host))
}

fn map_hit(hit: &Value, min_width: Option<u32>) -> Option<RemoteWallpaper> {
    let id = hit.get("id")?.as_u64().filter(|id| *id > 0)?;
    let full_url = hit.get("largeImageURL").and_then(Value::as_str)?;
    let thumb_url = hit
        .get("previewURL")
        .and_then(Value::as_str)
        .or_else(|| hit.get("webformatURL").and_then(Value::as_str))?;
    if !valid_image_url(full_url) || !valid_image_url(thumb_url) {
        return None;
    }
    let width = parse_positive_u32(hit.get("imageWidth"))
        .or_else(|| parse_positive_u32(hit.get("webformatWidth")));
    let height = parse_positive_u32(hit.get("imageHeight"))
        .or_else(|| parse_positive_u32(hit.get("webformatHeight")));
    if let Some(min) = min_width {
        if width.unwrap_or(0) < min {
            return None;
        }
    }
    let format = image_format(full_url)?;
    let tags = hit
        .get("tags")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|tags| !tags.is_empty());
    let title = tags
        .map(|tags| {
            tags.split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| format!("Pixabay photo {id}"));
    let author = hit
        .get("user")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|user| !user.is_empty())
        .map(str::to_string);
    let source_url = hit
        .get("pageURL")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://pixabay.com/photos/{id}/"));
    let credit_text = match &author {
        Some(author) => format!("{author} · Pixabay"),
        None => "Pixabay".to_string(),
    };
    Some(RemoteWallpaper {
        provider: "pixabay".to_string(),
        remote_id: id.to_string(),
        title,
        thumb_url: thumb_url.to_string(),
        full_url: full_url.to_string(),
        width,
        height,
        file_size: None,
        format: format.to_string(),
        source_url,
        author,
        license: Some("Pixabay Content License".to_string()),
        license_url: Some("https://pixabay.com/service/license-summary/".to_string()),
        credit_text: Some(credit_text),
    })
}

impl PixabayProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        let credential = self
            .credentials
            .get("pixabay")
            .ok_or_else(|| ERR_MISSING_CREDENTIALS.to_string())?;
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
            SortOrder::Relevance | SortOrder::Popular => "popular",
        };
        let mut params: Vec<(&str, String)> = vec![
            ("key", credential.secret),
            ("q", text.to_string()),
            ("image_type", "photo".to_string()),
            ("page", page.to_string()),
            ("per_page", PAGE_SIZE.to_string()),
            ("safesearch", "true".to_string()),
            ("order", order.to_string()),
        ];
        if let Some(min_width) = query.min_width.filter(|w| *w > 0) {
            params.push(("min_width", min_width.to_string()));
        }
        let response = self
            .client
            .get(format!("{}/api/", self.base_url))
            .query(&params)
            .send()
            .await
            .map_err(|e| format!("Could not reach Pixabay: {}", e.without_url()))?;
        let status = response.status().as_u16();
        if status == 401 || status == 403 {
            return Err(ERR_BAD_CREDENTIALS.to_string());
        }
        if status == 429 {
            return Err(ERR_RATE_LIMIT.to_string());
        }
        if status == 400 || status == 422 {
            return Err("Pixabay rejected the API key or search query. Check your key in Settings and try simpler terms.".to_string());
        }
        if !response.status().is_success() {
            return Err("Pixabay is temporarily unavailable. Try again later.".to_string());
        }
        let body: Value = response
            .json()
            .await
            .map_err(|e| format!("Pixabay returned invalid data: {}", e.without_url()))?;
        let entries = body["hits"].as_array().cloned().unwrap_or_default();
        let items = entries
            .iter()
            .filter_map(|entry| map_hit(entry, query.min_width))
            .collect();
        let total = body["totalHits"].as_u64().and_then(|n| u32::try_from(n).ok());
        let has_more = total
            .map(|total| page.saturating_mul(PAGE_SIZE) < total)
            .unwrap_or(entries.len() >= PAGE_SIZE as usize);
        Ok(SearchPage {
            items,
            page,
            has_more,
            total,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AspectFilter, SortOrder};
    use crate::providers::Provider;
    use serde_json::json;
    use wiremock::matchers::{method, path, query_param};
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
        credentials.set("pixabay", "", "test-key").unwrap();
        credentials
    }

    fn hit() -> Value {
        json!({
            "id": 195893,
            "pageURL": "https://pixabay.com/photos/tree-sunset-195893/",
            "tags": "tree, sunset, dusk",
            "previewURL": "https://cdn.pixabay.com/photo/2013/10/15/09/12/tree-195893_150.jpg",
            "webformatURL": "https://pixabay.com/get/abc_640.jpg",
            "largeImageURL": "https://pixabay.com/get/abc_1280.jpg",
            "imageWidth": 4000,
            "imageHeight": 3000,
            "user": "Hans"
        })
    }

    #[test]
    fn info_matches_contract() {
        let info = PixabayProvider::with_base_url("http://localhost", credentials()).info();
        assert_eq!(info.id, "pixabay");
        assert_eq!(info.name, "Pixabay");
        assert!(info.static_only);
        assert_eq!(info.filters, vec!["minWidth", "sort"]);
        assert!(info.requires_credentials);
    }

    #[tokio::test]
    async fn search_sends_key_and_maps_hit() {
        let server = MockServer::start().await;
        let body = json!({"totalHits": 500, "hits": [hit()]});
        Mock::given(method("GET"))
            .and(path("/api/"))
            .and(query_param("key", "test-key"))
            .and(query_param("q", "tree"))
            .and(query_param("image_type", "photo"))
            .and(query_param("page", "2"))
            .and(query_param("per_page", "24"))
            .and(query_param("safesearch", "true"))
            .and(query_param("order", "popular"))
            .and(query_param("min_width", "1920"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .expect(1)
            .mount(&server)
            .await;
        let provider = PixabayProvider::with_base_url(server.uri(), credentials());
        let page = provider
            .search(&SearchQuery { page: 2, min_width: Some(1920), ..query(" tree ") })
            .await
            .expect("search should succeed");
        assert_eq!(page.total, Some(500));
        assert!(page.has_more);
        let item = &page.items[0];
        assert_eq!(item.provider, "pixabay");
        assert_eq!(item.remote_id, "195893");
        assert_eq!(item.title, "tree, sunset, dusk");
        assert_eq!(item.full_url, "https://pixabay.com/get/abc_1280.jpg");
        assert_eq!(item.thumb_url, "https://cdn.pixabay.com/photo/2013/10/15/09/12/tree-195893_150.jpg");
        assert_eq!(item.width, Some(4000));
        assert_eq!(item.format, "jpg");
        assert_eq!(item.author.as_deref(), Some("Hans"));
        assert_eq!(item.source_url, "https://pixabay.com/photos/tree-sunset-195893/");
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
        let provider = PixabayProvider::with_base_url(server.uri(), Credentials::in_memory());
        let err = provider.search(&query("tree")).await.unwrap_err();
        assert_eq!(err, ERR_MISSING_CREDENTIALS);
        server.verify().await;
    }

    #[tokio::test]
    async fn search_skips_foreign_hosts_and_narrow_hits() {
        let mut foreign = hit();
        foreign["id"] = json!(2);
        foreign["largeImageURL"] = json!("https://evil.example/photo.jpg");
        let mut narrow = hit();
        narrow["id"] = json!(3);
        narrow["imageWidth"] = json!(800);
        let mut no_full = hit();
        no_full["id"] = json!(4);
        no_full.as_object_mut().unwrap().remove("largeImageURL");
        let body = json!({"totalHits": 3, "hits": [foreign, narrow, no_full]});
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        let provider = PixabayProvider::with_base_url(server.uri(), credentials());
        let page = provider
            .search(&SearchQuery { min_width: Some(1920), ..query("tree") })
            .await
            .expect("search should succeed");
        assert!(page.items.is_empty());
    }

    #[tokio::test]
    async fn transport_and_decode_errors_do_not_leak_api_key() {
        let slow = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(r#"{"totalHits":0,"hits":[]}"#)
                    .set_delay(std::time::Duration::from_millis(700)),
            )
            .mount(&slow)
            .await;
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .timeout(std::time::Duration::from_millis(120))
            .build()
            .expect("test client");
        let provider = PixabayProvider::with_client_and_base_url(client, slow.uri(), credentials());
        let err = provider.search(&query("tree")).await.unwrap_err();
        assert!(err.starts_with("Could not reach Pixabay:"), "got: {err}");
        assert!(!err.contains("test-key"), "timeout error leaked key: {err}");

        let bad = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&bad)
            .await;
        let provider = PixabayProvider::with_base_url(bad.uri(), credentials());
        let err = provider.search(&query("tree")).await.unwrap_err();
        assert!(err.starts_with("Pixabay returned invalid data:"), "got: {err}");
        assert!(!err.contains("test-key"), "decode error leaked key: {err}");
    }
}
