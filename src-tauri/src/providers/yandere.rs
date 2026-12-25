//! yande.re static search provider (NSFW-only; credentials required for use).
//!
//! Talks to the public Moebooru `post.json` endpoint. Saved credentials are
//! sent as `login` and `api_key` query parameters. Every request pins
//! `rating:e` and sends negative safety tags; every response item is
//! re-checked locally against a hard blocklist before mapping.

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery, SortOrder};
use crate::providers::{SearchFuture, USER_AGENT};
use serde_json::Value;

/// Default yande.re origin.
pub const DEFAULT_BASE_URL: &str = "https://yande.re";

/// Posts requested per page. Moebooru documents a hard cap of 100; 24 stays
/// comfortably inside it and matches the other static providers.
const PAGE_LIMIT: u32 = 24;
/// Deepest page we will request; deeper pages return an empty page without HTTP.
const MAX_PAGE: u32 = 1000;
/// Maximum whitespace-separated user tokens forwarded as tags.
const MAX_USER_TOKENS: usize = 24;

/// Negative tags sent on every request. Mirrors the local blocklist below.
const SAFETY_NEGATIVE_TAGS: &[&str] = &[
    "-loli",
    "-shota",
    "-child",
    "-young",
    "-cub",
    "-underage",
    "-toddler",
    "-infant",
    "-lolicon",
    "-shotacon",
    "-minor",
    "-kid",
    "-baby",
    "-schoolgirl",
    "-schoolboy",
    "-little_girl",
    "-little_boy",
    "-aged_down",
    "-age_regression",
];

/// Tag prefixes that make a post unsafe. Matched at the start of a tag or of
/// any `_ : / -` separated segment (so `loli_maid`, `tag:young` and
/// `1girl_aged_down` are all rejected).
const BLOCKED_TAG_PREFIXES: &[&str] = &[
    "loli",
    "lolicon",
    "shota",
    "shotacon",
    "child",
    "toddler",
    "infant",
    "baby",
    "underage",
    "minor",
    "kid",
    "cub",
    "young",
    "aged_down",
    "age_regression",
    "little_girl",
    "little_boy",
    "schoolgirl",
    "schoolboy",
];

/// yande.re search adapter.
pub struct YandereProvider {
    client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

impl YandereProvider {
    pub fn new(client: reqwest::Client, credentials: Credentials) -> Self {
        Self::with_client_and_base_url_and_credentials(client, DEFAULT_BASE_URL, credentials)
    }

    /// Test constructor: allows a local `wiremock` server and plain HTTP.
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("could not build yande.re test client");
        Self::with_client_and_base_url(client, base_url)
    }

    /// Constructor with an explicit client (used for timeout/error tests and production).
    pub fn with_client_and_base_url(client: reqwest::Client, base_url: impl Into<String>) -> Self {
        Self::with_client_and_base_url_and_credentials(client, base_url, Credentials::in_memory())
    }

    fn with_client_and_base_url_and_credentials(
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

    /// Attach a credential store (tests use an in-memory one).
    pub fn with_credentials(mut self, credentials: Credentials) -> Self {
        self.credentials = credentials;
        self
    }
}

impl crate::providers::Provider for YandereProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "yandere".to_string(),
            name: "yande.re".to_string(),
            static_only: true,
            filters: vec!["nsfw".into(), "minWidth".into(), "sort".into()],
            requires_credentials: true,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

impl YandereProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        if query.page > MAX_PAGE {
            return Ok(SearchPage {
                items: Vec::new(),
                page: query.page,
                has_more: false,
                total: None,
            });
        }
        let page = query.page.max(1);
        let mut params: Vec<(String, String)> = vec![
            ("tags".into(), build_tags(query)),
            ("limit".into(), PAGE_LIMIT.to_string()),
            ("page".into(), page.to_string()),
        ];
        if let Some(credential) = self.credentials.get("yandere") {
            params.push(("login".into(), credential.identifier));
            params.push(("api_key".into(), credential.secret));
        }

        let response = self
            .client
            .get(format!("{}/post.json", self.base_url))
            .query(&params)
            .send()
            .await
            .map_err(|e| format!("Could not reach yande.re: {}", e.without_url()))?;
        let status = response.status().as_u16();
        if status == 429 || status == 503 {
            return Err(
                "yande.re is rate-limiting requests. Wait a minute and try again.".to_string(),
            );
        }
        if status == 400 || status == 422 {
            return Err(
                "yande.re rejected the search query. Try fewer or simpler tags.".to_string(),
            );
        }
        if !response.status().is_success() {
            return Err("yande.re is temporarily unavailable. Try again later.".to_string());
        }
        let body: Value = response
            .json()
            .await
            .map_err(|e| format!("yande.re returned invalid data: {}", e.without_url()))?;
        let Some(entries) = body.as_array() else {
            return Err("yande.re returned invalid data: expected a list of posts".to_string());
        };

        // `has_more` reflects the raw page size, not the post-filter count.
        let has_more = entries.len() == PAGE_LIMIT as usize;
        let items = entries.iter().filter_map(map_post).collect();

        Ok(SearchPage {
            items,
            page,
            has_more,
            total: None,
        })
    }
}

/// Build the Moebooru `tags` query: user text, explicit-only rating, width
/// floor, sort metatag and negative safety tags.
fn build_tags(query: &SearchQuery) -> String {
    let mut tags: Vec<String> = Vec::new();
    for token in query.text.split_whitespace().take(MAX_USER_TOKENS) {
        tags.push(token.to_string());
    }
    tags.push("rating:e".to_string());
    if let Some(width) = query.min_width.filter(|w| *w > 0) {
        tags.push(format!("width:>={width}"));
    }
    // yande.re's default order is newest first; `order:score` is the only
    // documented relevance/popularity order used here.
    if matches!(query.sort, SortOrder::Popular | SortOrder::Relevance) {
        tags.push("order:score".to_string());
    }
    tags.extend(SAFETY_NEGATIVE_TAGS.iter().map(|tag| (*tag).to_string()));
    tags.join(" ")
}

/// Returns true when any tag, or any `_ : / -` separated part of a tag, starts
/// with a blocked prefix. Multi-segment prefixes such as `little_girl` also
/// match when they begin at a segment boundary inside a larger tag.
fn has_blocked_tag(tags: &str) -> bool {
    tags.to_lowercase()
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|tag| !tag.is_empty())
        .any(|tag| {
            BLOCKED_TAG_PREFIXES
                .iter()
                .any(|prefix| tag_has_blocked_prefix(tag, prefix))
        })
}

fn tag_has_blocked_prefix(tag: &str, prefix: &str) -> bool {
    tag.match_indices(prefix).any(|(idx, _)| {
        idx == 0 || matches!(tag.as_bytes()[idx - 1], b'_' | b':' | b'/' | b'-')
    })
}

/// Normalizes a static image extension. `jpeg` maps to `jpg` like the other
/// providers; gif/swf/zip/video and anything else is rejected.
fn static_format(ext: &str) -> Option<&'static str> {
    match ext.trim().to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Some("jpg"),
        "png" => Some("png"),
        "webp" => Some("webp"),
        _ => None,
    }
}

/// Validates an HTTPS image URL hosted on an allowlisted yande.re download
/// host with a supported static extension, returning its normalized format.
fn https_image_format(raw: &str) -> Option<&'static str> {
    let url = url::Url::parse(raw).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?;
    let allowlisted = crate::providers::allowed_download_hosts("yandere")
        .is_some_and(|hosts| hosts.contains(&host));
    if !allowlisted {
        return None;
    }
    let file_name = url.path().rsplit('/').next().unwrap_or("");
    let (stem, ext) = file_name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    static_format(ext)
}

fn is_static_image_url(raw: &str) -> bool {
    https_image_format(raw).is_some()
}

fn positive_u32(value: Option<&Value>) -> Option<u32> {
    let n = value?.as_u64()?;
    if n > 0 && n <= u32::MAX as u64 {
        Some(n as u32)
    } else {
        None
    }
}

fn post_id(entry: &Value) -> Option<String> {
    match entry.get("id")? {
        Value::Number(number) => {
            let id = number.as_u64()?;
            if id > 0 {
                Some(id.to_string())
            } else {
                None
            }
        }
        Value::String(raw) => {
            let id = raw.trim();
            let safe = !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            if safe {
                Some(id.to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn map_post(entry: &Value) -> Option<RemoteWallpaper> {
    // Explicit-only: anything not rated exactly "e" is dropped.
    if entry.get("rating").and_then(Value::as_str) != Some("e") {
        return None;
    }
    // Fail closed on moderation-held or not-yet-active posts; never surface them.
    if entry.get("is_pending").and_then(Value::as_bool) == Some(true)
        || entry.get("is_held").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    // `status` is optional; when present it must be "active".
    if let Some(status) = entry.get("status") {
        if status.as_str() != Some("active") {
            return None;
        }
    }

    let id = post_id(entry)?;

    let tags = entry
        .get("tags")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if tags.is_empty() || has_blocked_tag(tags) {
        return None;
    }

    let width = positive_u32(entry.get("width"))?;
    let height = positive_u32(entry.get("height"))?;

    let full_url = entry
        .get("file_url")
        .and_then(Value::as_str)
        .unwrap_or("");
    let url_format = https_image_format(full_url)?;
    // Prefer the declared `file_ext`; if it is absent/empty fall back to the
    // validated URL extension. A present but unsupported `file_ext` drops the item.
    let format = match entry.get("file_ext").and_then(Value::as_str) {
        Some(ext) if !ext.trim().is_empty() => static_format(ext)?,
        _ => url_format,
    };

    let thumb_url = ["preview_url", "sample_url", "jpeg_url"]
        .iter()
        .find_map(|key| {
            entry
                .get(*key)
                .and_then(Value::as_str)
                .filter(|url| is_static_image_url(url))
        })?;

    let author = entry
        .get("author")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|author| !author.is_empty())
        .map(str::to_string);
    let credit_text = match &author {
        Some(author) => format!("{author} · yande.re"),
        None => "yande.re".to_string(),
    };

    Some(RemoteWallpaper {
        provider: "yandere".to_string(),
        remote_id: id.clone(),
        title: format!("yande.re {id}"),
        thumb_url: thumb_url.to_string(),
        full_url: full_url.to_string(),
        width: Some(width),
        height: Some(height),
        file_size: entry.get("file_size").and_then(Value::as_u64),
        format: format.to_string(),
        source_url: format!("https://yande.re/post/show/{id}"),
        author,
        license: None,
        license_url: None,
        credit_text: Some(credit_text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AspectFilter, SortOrder};
    use crate::providers::Provider;
    use serde_json::{Value, json};
    use std::time::Duration;
    use wiremock::matchers::{method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const SAFETY_SUFFIX: &str = "-loli -shota -child -young -cub -underage -toddler -infant \
        -lolicon -shotacon -minor -kid -baby -schoolgirl -schoolboy -little_girl -little_boy \
        -aged_down -age_regression";

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_string(),
            page: 1,
            min_width: None,
            aspect: AspectFilter::Any,
            sort: SortOrder::Relevance,
        }
    }

    /// Live-shaped yande.re post object.
    fn post(id: u64, tags: &str) -> Value {
        json!({
            "id": id,
            "tags": tags,
            "created_at": "2024-05-01T12:00:00Z",
            "updated_at": "2024-05-02T12:00:00Z",
            "rating": "e",
            "width": 1920,
            "height": 1080,
            "file_url": format!("https://files.yande.re/image/{id}.jpg"),
            "file_size": 1234567,
            "file_ext": "jpg",
            "md5": "0123456789abcdef0123456789abcdef",
            "sample_url": format!("https://files.yande.re/sample/{id}.jpg"),
            "sample_width": 1500,
            "sample_height": 844,
            "preview_url": format!("https://assets.yande.re/data/preview/{id}.jpg"),
            "preview_width": 300,
            "preview_height": 169,
            "jpeg_url": format!("https://files.yande.re/jpeg/{id}.jpg"),
            "jpeg_width": 1920,
            "jpeg_height": 1080,
            "source": "pixiv",
            "score": 42,
            "author": "artist",
            "has_children": false,
            "parent_id": null,
            "status": "active",
            "is_pending": false,
            "is_held": false,
            "is_rating_locked": false
        })
    }

    fn broken(id: u64, mutate: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
        let mut entry = post(id, "landscape");
        mutate(entry.as_object_mut().expect("object"));
        entry
    }

    async fn mount_posts(server: &MockServer, posts: &[Value]) {
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(Value::Array(posts.to_vec()).to_string()),
            )
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn info_matches_contract() {
        let provider = YandereProvider::new(reqwest::Client::new(), Credentials::in_memory());
        let info = provider.info();
        assert_eq!(info.id, "yandere");
        assert_eq!(info.name, "yande.re");
        assert!(info.static_only);
        assert_eq!(info.filters, vec!["nsfw", "minWidth", "sort"]);
        assert!(info.requires_credentials);
    }

    #[tokio::test]
    async fn request_sends_saved_login_and_api_key() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .and(query_param("login", "alice"))
            .and(query_param("api_key", "secret-key"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;
        let credentials = Credentials::in_memory();
        credentials.set("yandere", "alice", "secret-key").unwrap();
        let provider = YandereProvider::with_base_url(server.uri()).with_credentials(credentials);
        provider.search(&query("landscape")).await.expect("search should succeed");
        server.verify().await;
    }

    #[tokio::test]
    async fn request_builds_tags_from_query_and_pins_explicit_rating() {
        let server = MockServer::start().await;
        let expected_tags = format!("landscape rating:e width:>=2560 order:score {SAFETY_SUFFIX}");
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .and(query_param("tags", expected_tags.as_str()))
            .and(query_param("limit", "24"))
            .and(query_param("page", "1"))
            .and(query_param_is_missing("api_key"))
            .and(query_param_is_missing("token"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;

        let provider = YandereProvider::with_base_url(server.uri());
        let q = SearchQuery {
            text: "  landscape  ".into(),
            min_width: Some(2560),
            ..query("")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        assert_eq!(page.page, 1);
        assert_eq!(page.total, None);
        server.verify().await;

        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);
        let headers = &requests[0].headers;
        assert!(headers.get("authorization").is_none());
        assert!(headers.get("cookie").is_none());
        let ua = headers
            .get("user-agent")
            .expect("user-agent header")
            .to_str()
            .expect("valid UA");
        assert!(ua.starts_with("WallpaperStudio/"), "got UA: {ua}");
    }

    #[tokio::test]
    async fn request_maps_sort_width_and_empty_text() {
        // Popular without text or width: order:score only.
        let popular = MockServer::start().await;
        let expected = format!("rating:e order:score {SAFETY_SUFFIX}");
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .and(query_param("tags", expected.as_str()))
            .and(query_param("limit", "24"))
            .and(query_param("page", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&popular)
            .await;
        let provider = YandereProvider::with_base_url(popular.uri());
        let q = SearchQuery {
            text: "   ".into(),
            sort: SortOrder::Popular,
            ..query("")
        };
        provider.search(&q).await.expect("search should succeed");
        popular.verify().await;

        // Latest keeps the default newest order (no order metatag); min_width 0 is ignored.
        let latest = MockServer::start().await;
        let expected = format!("rating:e {SAFETY_SUFFIX}");
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .and(query_param("tags", expected.as_str()))
            .and(query_param("page", "3"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&latest)
            .await;
        let provider = YandereProvider::with_base_url(latest.uri());
        let q = SearchQuery {
            text: "  ".into(),
            page: 3,
            min_width: Some(0),
            sort: SortOrder::Latest,
            ..query("")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.page, 3);
        latest.verify().await;

        // Popular with text and width keeps both and adds order:score.
        let popular_text = MockServer::start().await;
        let expected = format!("mountains rating:e width:>=1920 order:score {SAFETY_SUFFIX}");
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .and(query_param("tags", expected.as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&popular_text)
            .await;
        let provider = YandereProvider::with_base_url(popular_text.uri());
        let q = SearchQuery {
            text: "mountains".into(),
            min_width: Some(1920),
            sort: SortOrder::Popular,
            ..query("")
        };
        provider.search(&q).await.expect("search should succeed");
        popular_text.verify().await;
    }

    #[tokio::test]
    async fn maps_valid_explicit_post() {
        let server = MockServer::start().await;
        let mut entry = post(1001, "landscape sky rating:e");
        entry["author"] = json!("some_artist");
        mount_posts(&server, &[entry]).await;

        let provider = YandereProvider::with_base_url(format!("{}/", server.uri()));
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.page, 1);
        assert_eq!(page.total, None);
        assert!(!page.has_more);
        assert_eq!(page.items.len(), 1);

        let item = &page.items[0];
        assert_eq!(item.provider, "yandere");
        assert_eq!(item.remote_id, "1001");
        assert_eq!(item.title, "yande.re 1001");
        assert_eq!(item.full_url, "https://files.yande.re/image/1001.jpg");
        assert_eq!(
            item.thumb_url,
            "https://assets.yande.re/data/preview/1001.jpg"
        );
        assert_eq!(item.width, Some(1920));
        assert_eq!(item.height, Some(1080));
        assert_eq!(item.file_size, Some(1234567));
        assert_eq!(item.format, "jpg");
        assert_eq!(item.source_url, "https://yande.re/post/show/1001");
        assert_eq!(item.author.as_deref(), Some("some_artist"));
        assert!(item.license.is_none());
        assert!(item.license_url.is_none());
        assert_eq!(item.credit_text.as_deref(), Some("some_artist · yande.re"));
    }

    #[tokio::test]
    async fn prefers_preview_then_sample_then_jpeg_and_normalizes_format() {
        let server = MockServer::start().await;

        // 1: preview missing -> sample.
        let mut sample_only = post(1, "landscape");
        sample_only
            .as_object_mut()
            .expect("object")
            .remove("preview_url");
        // 2: preview is plain HTTP -> falls through to sample.
        let mut insecure_preview = post(2, "landscape");
        insecure_preview["preview_url"] = json!("http://assets.yande.re/data/preview/2.jpg");
        // 3: preview missing and sample empty -> jpeg.
        let mut jpeg_only = post(3, "landscape");
        let obj = jpeg_only.as_object_mut().expect("object");
        obj.remove("preview_url");
        obj.insert("sample_url".into(), json!(""));
        // 4: no safe thumb candidate -> dropped.
        let mut no_safe_thumb = post(4, "landscape");
        no_safe_thumb["preview_url"] = json!("https://assets.yande.re/data/preview/4.gif");
        no_safe_thumb["sample_url"] = json!("http://files.yande.re/sample/4.jpg");
        no_safe_thumb["jpeg_url"] = json!("https://files.yande.re/jpeg/4");
        // 5: jpeg URLs, missing file_ext falls back to URL ext, blank author, no file_size.
        let mut minimal = post(5, "landscape");
        let obj = minimal.as_object_mut().expect("object");
        obj.remove("file_ext");
        obj.remove("file_size");
        obj.insert(
            "file_url".into(),
            json!("https://files.yande.re/image/5.jpeg"),
        );
        obj.insert(
            "preview_url".into(),
            json!("https://assets.yande.re/data/preview/5.jpeg"),
        );
        obj.insert("author".into(), json!("   "));
        // 6: numeric id as a string is accepted.
        let mut string_id = post(6, "landscape");
        string_id["id"] = json!("abc123");
        string_id["author"] = json!("");

        mount_posts(
            &server,
            &[
                sample_only,
                insecure_preview,
                jpeg_only,
                no_safe_thumb,
                minimal,
                string_id,
            ],
        )
        .await;
        let provider = YandereProvider::with_base_url(server.uri());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");

        let ids: Vec<&str> = page.items.iter().map(|i| i.remote_id.as_str()).collect();
        assert_eq!(ids, vec!["1", "2", "3", "5", "abc123"]);

        assert_eq!(
            page.items[0].thumb_url,
            "https://files.yande.re/sample/1.jpg"
        );
        assert_eq!(
            page.items[1].thumb_url,
            "https://files.yande.re/sample/2.jpg"
        );
        assert_eq!(page.items[2].thumb_url, "https://files.yande.re/jpeg/3.jpg");

        let minimal = &page.items[3];
        assert_eq!(minimal.full_url, "https://files.yande.re/image/5.jpeg");
        assert_eq!(
            minimal.thumb_url,
            "https://assets.yande.re/data/preview/5.jpeg"
        );
        assert_eq!(minimal.format, "jpg");
        assert_eq!(minimal.file_size, None);
        assert!(minimal.author.is_none());
        assert_eq!(minimal.credit_text.as_deref(), Some("yande.re"));

        let string_id = &page.items[4];
        assert_eq!(string_id.remote_id, "abc123");
        assert_eq!(string_id.source_url, "https://yande.re/post/show/abc123");
        assert!(string_id.author.is_none());
        assert_eq!(string_id.credit_text.as_deref(), Some("yande.re"));
    }

    #[test]
    fn blocklist_catches_prefixes_segments_and_case() {
        for tag in [
            "loli",
            "lolicon",
            "shota",
            "shotacon",
            "child",
            "toddler",
            "infant",
            "baby",
            "underage",
            "minor",
            "kid",
            "cub",
            "young",
            "aged_down",
            "age_regression",
            "little_girl",
            "little_boy",
            "schoolgirl",
            "schoolboy",
        ] {
            assert!(has_blocked_tag(tag), "bare tag {tag} must be blocked");
            assert!(
                has_blocked_tag(&format!("landscape {tag} sky")),
                "embedded tag {tag} must be blocked"
            );
            assert!(
                has_blocked_tag(&format!("TAG_{}", tag.to_uppercase())),
                "segment {tag} must be blocked"
            );
        }
        for tags in [
            "loli_maid",
            "maid_loli",
            "tag:young",
            "young-tag",
            "young/sub",
            "LOLI",
            "schoolgirl,sky",
            "cub:1",
            "1girl_aged_down",
            "sky,young",
            "little_girl_next_to_boy",
        ] {
            assert!(has_blocked_tag(tags), "{tags} must be blocked");
        }
        for tags in [
            "landscape sky rating:e",
            "clouds",
            "1girl dress",
            "safe_tag",
            "mountain_lake",
        ] {
            assert!(!has_blocked_tag(tags), "{tags} must be allowed");
        }
    }

    #[tokio::test]
    async fn search_drops_results_with_blocked_safety_tags() {
        let server = MockServer::start().await;
        let blocked = [
            "loli rating:e",
            "shota rating:e",
            "young rating:e",
            "1girl loli_maid",
            "maid_loli",
            "tag:LOLICON",
            "schoolgirl uniform",
            "1girl_age_regression",
            "little_boy shorts",
            "sky,young",
            "toddler",
        ];
        let mut posts: Vec<Value> = blocked
            .iter()
            .enumerate()
            .map(|(i, tags)| post(2000 + i as u64, tags))
            .collect();
        posts.push(broken(3000, |o| {
            o.remove("tags");
        }));
        posts.push(post(3001, ""));
        posts.push(post(3002, "   "));
        posts.push(broken(3003, |o| {
            o.insert("tags".into(), json!(["landscape"]));
        }));
        posts.push(post(4000, "landscape sky clouds rating:e"));
        mount_posts(&server, &posts).await;

        let provider = YandereProvider::with_base_url(server.uri());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        let ids: Vec<&str> = page.items.iter().map(|i| i.remote_id.as_str()).collect();
        assert_eq!(ids, vec!["4000"]);
    }

    #[tokio::test]
    async fn search_drops_non_explicit_pending_held_and_inactive_posts() {
        let server = MockServer::start().await;
        let mut posts = Vec::new();

        posts.push(broken(1, |o| {
            o.insert("rating".into(), json!("s"));
        }));
        posts.push(broken(2, |o| {
            o.insert("rating".into(), json!("q"));
        }));
        posts.push(broken(3, |o| {
            o.remove("rating");
        }));
        posts.push(broken(4, |o| {
            o.insert("rating".into(), json!("E"));
        }));
        posts.push(broken(5, |o| {
            o.insert("is_pending".into(), json!(true));
        }));
        posts.push(broken(6, |o| {
            o.insert("is_held".into(), json!(true));
        }));
        for (id, status) in [
            (7u64, json!("pending")),
            (8, json!("deleted")),
            (9, json!("flagged")),
            (10, json!(0)),
            (11, Value::Null),
        ] {
            posts.push(broken(id, |o| {
                o.insert("status".into(), status.clone());
            }));
        }

        // Active, non-pending, non-held is kept.
        posts.push(post(20, "landscape"));
        // Missing status is accepted; status only drops when present and not "active".
        posts.push(broken(21, |o| {
            o.remove("status");
        }));

        mount_posts(&server, &posts).await;
        let provider = YandereProvider::with_base_url(server.uri());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        let ids: Vec<&str> = page.items.iter().map(|i| i.remote_id.as_str()).collect();
        assert_eq!(ids, vec!["20", "21"]);
    }

    #[tokio::test]
    async fn search_drops_malformed_posts() {
        let server = MockServer::start().await;
        let mut posts = vec![
            broken(5001, |o| {
                o.remove("id");
            }),
            broken(5002, |o| {
                o.insert("id".into(), json!(0));
            }),
            broken(5003, |o| {
                o.insert("id".into(), json!(""));
            }),
            broken(5004, |o| {
                o.insert("id".into(), json!("abc def"));
            }),
            broken(5005, |o| {
                o.remove("width");
            }),
            broken(5006, |o| {
                o.insert("width".into(), json!(0));
            }),
            broken(5007, |o| {
                o.insert("height".into(), json!(-5));
            }),
            broken(5008, |o| {
                o.insert("width".into(), json!("1920"));
            }),
            broken(5009, |o| {
                o.insert("width".into(), json!(u32::MAX as u64 + 1));
            }),
            broken(5010, |o| {
                o.remove("height");
            }),
            broken(5011, |o| {
                o.remove("file_url");
            }),
            broken(5012, |o| {
                o.insert(
                    "file_url".into(),
                    json!("http://files.yande.re/image/5012.jpg"),
                );
            }),
            broken(5013, |o| {
                o.insert(
                    "file_url".into(),
                    json!("https://files.yande.re/image/5013.gif"),
                );
            }),
            broken(5014, |o| {
                o.insert(
                    "file_url".into(),
                    json!("https://files.yande.re/image/5014"),
                );
            }),
            broken(5015, |o| {
                o.insert("file_url".into(), json!("not a url"));
            }),
            broken(5016, |o| {
                o.insert("file_ext".into(), json!("gif"));
            }),
            broken(5017, |o| {
                o.insert("file_ext".into(), json!("swf"));
            }),
            broken(5018, |o| {
                o.insert(
                    "preview_url".into(),
                    json!("https://assets.yande.re/p/5018.gif"),
                );
                o.insert("sample_url".into(), json!(""));
                o.insert("jpeg_url".into(), json!(null));
            }),
            broken(5019, |o| {
                o.insert("preview_url".into(), json!(123));
                o.remove("sample_url");
                o.remove("jpeg_url");
            }),
        ];

        // Still-valid variations.
        posts.push(broken(6001, |o| {
            o.insert("id".into(), json!("6001"));
        }));
        posts.push(broken(6002, |o| {
            o.insert("file_ext".into(), json!("jpeg"));
            o.insert(
                "file_url".into(),
                json!("https://files.yande.re/image/6002.jpeg"),
            );
            o.insert(
                "preview_url".into(),
                json!("https://assets.yande.re/p/6002.jpeg"),
            );
        }));
        posts.push(broken(6003, |o| {
            o.remove("file_ext");
            o.insert(
                "file_url".into(),
                json!("https://files.yande.re/image/6003.png"),
            );
            o.insert(
                "preview_url".into(),
                json!("https://assets.yande.re/p/6003.png"),
            );
        }));
        posts.push(broken(6004, |o| {
            o.insert("file_ext".into(), json!("webp"));
            o.insert(
                "file_url".into(),
                json!("https://files.yande.re/image/6004.webp"),
            );
            o.insert(
                "preview_url".into(),
                json!("https://assets.yande.re/p/6004.webp"),
            );
        }));

        mount_posts(&server, &posts).await;
        let provider = YandereProvider::with_base_url(server.uri());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");

        let ids: Vec<&str> = page.items.iter().map(|i| i.remote_id.as_str()).collect();
        assert_eq!(ids, vec!["6001", "6002", "6003", "6004"]);
        let formats: Vec<&str> = page.items.iter().map(|i| i.format.as_str()).collect();
        assert_eq!(formats, vec!["jpg", "jpg", "png", "webp"]);
    }

    #[tokio::test]
    async fn rejects_full_and_thumb_urls_outside_allowed_hosts() {
        let server = MockServer::start().await;
        let mut evil_full = post(1, "landscape");
        evil_full["file_url"] = json!("https://evil.example/image/1.jpg");
        let mut spoof_full = post(2, "landscape");
        spoof_full["file_url"] = json!("https://files.yande.re.evil.example/image/2.jpg");
        let mut userinfo_spoof = post(3, "landscape");
        userinfo_spoof["file_url"] = json!("https://files.yande.re@evil.example/image/3.jpg");
        let mut evil_thumb_only = post(4, "landscape");
        evil_thumb_only["preview_url"] = json!("https://evil.example/p/4.jpg");
        evil_thumb_only["sample_url"] = json!("https://files.yande.re.evil.example/sample/4.jpg");
        evil_thumb_only["jpeg_url"] = json!("https://assets.yande.re.evil.example/jpeg/4.jpg");
        // Unsafe thumb candidates fall through to the next allowlisted one.
        let mut fallback = post(5, "landscape");
        fallback["preview_url"] = json!("https://evil.example/p/5.jpg");
        fallback["sample_url"] = json!("https://assets.yande.re.evil.example/sample/5.jpg");
        // Both allowlisted hosts are accepted (swapped relative to the default shape).
        let mut other_allowed = post(6, "landscape");
        other_allowed["file_url"] = json!("https://assets.yande.re/image/6.jpg");
        other_allowed["preview_url"] = json!("https://files.yande.re/data/preview/6.jpg");

        mount_posts(
            &server,
            &[
                evil_full,
                spoof_full,
                userinfo_spoof,
                evil_thumb_only,
                fallback,
                other_allowed,
            ],
        )
        .await;
        let provider = YandereProvider::with_base_url(server.uri());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");

        let ids: Vec<&str> = page.items.iter().map(|i| i.remote_id.as_str()).collect();
        assert_eq!(ids, vec!["5", "6"]);
        assert_eq!(page.items[0].full_url, "https://files.yande.re/image/5.jpg");
        assert_eq!(page.items[0].thumb_url, "https://files.yande.re/jpeg/5.jpg");
        assert_eq!(
            page.items[1].thumb_url,
            "https://files.yande.re/data/preview/6.jpg"
        );
    }

    #[tokio::test]
    async fn caps_user_tokens_and_keeps_safety_tags() {
        let server = MockServer::start().await;
        let tokens: Vec<String> = (0..40).map(|i| format!("tag{i}")).collect();
        let kept = tokens[..MAX_USER_TOKENS].join(" ");
        let expected_tags = format!("{kept} rating:e width:>=1920 order:score {SAFETY_SUFFIX}");
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .and(query_param("tags", expected_tags.as_str()))
            .and(query_param("limit", "24"))
            .and(query_param("page", "2"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;

        let provider = YandereProvider::with_base_url(server.uri());
        let q = SearchQuery {
            text: format!("  {}  ", tokens.join("   ")),
            page: 2,
            min_width: Some(1920),
            sort: SortOrder::Popular,
            ..query("")
        };
        provider.search(&q).await.expect("search should succeed");
        server.verify().await;
    }

    #[tokio::test]
    async fn page_above_max_returns_empty_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = YandereProvider::with_base_url(server.uri());
        let page = provider
            .search(&SearchQuery {
                page: MAX_PAGE + 1,
                ..query("landscape")
            })
            .await
            .expect("search should succeed");
        assert!(page.items.is_empty());
        assert_eq!(page.page, MAX_PAGE + 1);
        assert!(!page.has_more);
        assert!(page.total.is_none());
        server.verify().await;
        assert!(server.received_requests().await.expect("requests").is_empty());

        // MAX_PAGE itself still requests the API.
        let boundary = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .and(query_param("page", MAX_PAGE.to_string()))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&boundary)
            .await;
        let provider = YandereProvider::with_base_url(boundary.uri());
        let page = provider
            .search(&SearchQuery {
                page: MAX_PAGE,
                ..query("landscape")
            })
            .await
            .expect("search should succeed");
        assert_eq!(page.page, MAX_PAGE);
        boundary.verify().await;
    }

    #[tokio::test]
    async fn pagination_has_more_uses_raw_response_length() {
        // 24 raw entries with one dropped: raw page is full, so has_more is true
        // even though only 23 items survive.
        let server = MockServer::start().await;
        let mut raw: Vec<Value> = (1..=24).map(|id| post(7000 + id, "landscape")).collect();
        raw[0]["rating"] = json!("s");
        mount_posts(&server, &raw).await;
        let provider = YandereProvider::with_base_url(server.uri());
        let page = provider
            .search(&SearchQuery {
                page: 2,
                ..query("landscape")
            })
            .await
            .expect("search should succeed");
        assert_eq!(page.page, 2);
        assert_eq!(page.total, None);
        assert_eq!(page.items.len(), 23);
        assert!(
            page.has_more,
            "raw full page must report has_more even after filtering"
        );
        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);

        // 23 raw entries: short page, has_more false.
        let short = MockServer::start().await;
        let raw: Vec<Value> = (1..=23).map(|id| post(7100 + id, "landscape")).collect();
        mount_posts(&short, &raw).await;
        let provider = YandereProvider::with_base_url(short.uri());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 23);
        assert!(!page.has_more);

        // All 24 raw entries dropped by the blocklist: still a full raw page.
        let filtered = MockServer::start().await;
        let raw: Vec<Value> = (1..=24).map(|id| post(7200 + id, "loli_tag")).collect();
        mount_posts(&filtered, &raw).await;
        let provider = YandereProvider::with_base_url(filtered.uri());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert!(page.items.is_empty());
        assert!(page.has_more);
    }

    #[tokio::test]
    async fn maps_http_errors_and_network_failures() {
        for status in [429u16, 503] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/post.json"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let provider = YandereProvider::with_base_url(server.uri());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(
                err, "yande.re is rate-limiting requests. Wait a minute and try again.",
                "status {status}"
            );
        }

        for status in [400u16, 422] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/post.json"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let provider = YandereProvider::with_base_url(server.uri());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(
                err, "yande.re rejected the search query. Try fewer or simpler tags.",
                "status {status}"
            );
        }

        for status in [404u16, 500, 502] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/post.json"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let provider = YandereProvider::with_base_url(server.uri());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(
                err, "yande.re is temporarily unavailable. Try again later.",
                "status {status}"
            );
        }

        // Slow response with a short client timeout.
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("[]")
                    .set_delay(Duration::from_millis(700)),
            )
            .mount(&server)
            .await;
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_millis(120))
            .build()
            .expect("test client");
        let provider = YandereProvider::with_client_and_base_url(client, server.uri());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert!(err.starts_with("Could not reach yande.re:"), "got: {err}");
    }

    #[tokio::test]
    async fn rejects_malformed_json_and_non_array_bodies() {
        for body in [
            "not json at all",
            "",
            r#"{"success":false,"message":"nope"}"#,
            r#"[{"id":1}"#,
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/post.json"))
                .respond_with(ResponseTemplate::new(200).set_body_string(body))
                .mount(&server)
                .await;
            let provider = YandereProvider::with_base_url(server.uri());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert!(
                err.starts_with("yande.re returned invalid data:"),
                "body {body:?} gave: {err}"
            );
        }
    }

    #[tokio::test]
    async fn timeout_and_invalid_body_errors_do_not_leak_credentials() {
        let credentials = Credentials::in_memory();
        credentials.set("yandere", "alice", "secret-key").unwrap();

        let slow = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string("[]")
                    .set_delay(Duration::from_millis(700)),
            )
            .mount(&slow)
            .await;
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .timeout(Duration::from_millis(120))
            .build()
            .expect("test client");
        let provider = YandereProvider::with_client_and_base_url(client, slow.uri())
            .with_credentials(credentials.clone());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert!(err.starts_with("Could not reach yande.re:"), "got: {err}");
        assert!(
            !err.contains("alice") && !err.contains("secret-key"),
            "timeout error leaked credentials: {err}"
        );

        let bad = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/post.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&bad)
            .await;
        let provider = YandereProvider::with_base_url(bad.uri()).with_credentials(credentials);
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert!(err.starts_with("yande.re returned invalid data:"), "got: {err}");
        assert!(
            !err.contains("alice") && !err.contains("secret-key"),
            "decode error leaked credentials: {err}"
        );
    }
}
