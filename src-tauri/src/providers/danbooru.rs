//! Danbooru static search provider (explicit/NSFW only; optional API credentials).

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery, SortOrder};
use crate::providers::{SearchFuture, USER_AGENT};

/// Default Danbooru API base.
pub const DEFAULT_BASE_URL: &str = "https://danbooru.donmai.us";

const PAGE_LIMIT: u32 = 24;
const MAX_PAGE: u32 = 1000;
const MAX_PLAIN_TAGS: usize = 2;

/// Danbooru search adapter.
pub struct DanbooruProvider {
    client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

impl DanbooruProvider {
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
            .expect("could not build Danbooru test client");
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

impl crate::providers::Provider for DanbooruProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "danbooru".to_string(),
            name: "Danbooru".to_string(),
            static_only: true,
            filters: vec!["nsfw".into(), "minWidth".into(), "sort".into()],
            requires_credentials: true,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

/// Safety/legal blocklist: never surface posts carrying terms associated with minors.
const SAFETY_BLOCKLIST: &[&str] = &[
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

fn is_blocked_tag(tag: &str) -> bool {
    if SAFETY_BLOCKLIST.iter().any(|blocked| tag.starts_with(blocked)) {
        return true;
    }
    let segments: Vec<&str> = tag
        .split(|c| matches!(c, '_' | ':' | '/' | '-'))
        .filter(|s| !s.is_empty())
        .collect();
    if segments
        .iter()
        .any(|seg| SAFETY_BLOCKLIST.iter().any(|blocked| seg.starts_with(blocked)))
    {
        return true;
    }
    // Catch compound entries spanning separators, e.g. `very_little_girl`.
    segments.windows(2).any(|pair| {
        let joined = format!("{}_{}", pair[0], pair[1]);
        SAFETY_BLOCKLIST
            .iter()
            .any(|blocked| blocked.contains('_') && joined.starts_with(blocked))
    })
}

fn tags_are_safe(tag_data: &str) -> bool {
    tag_data
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|tag| !tag.is_empty())
        .all(|tag| !is_blocked_tag(&tag.to_lowercase()))
}

fn collect_tag_strings(entry: &serde_json::Value) -> Option<String> {
    let object = entry.as_object()?;
    let primary = object.get("tag_string")?.as_str()?.trim();
    if primary.is_empty() {
        return None;
    }
    let mut combined: Vec<&str> = vec![primary];
    for (key, value) in object {
        if key != "tag_string" && key.starts_with("tag_string_") {
            if let Some(text) = value.as_str().map(str::trim) {
                if !text.is_empty() {
                    combined.push(text);
                }
            }
        }
    }
    Some(combined.join(" "))
}

/// Validate an HTTPS static image URL on an allowed host and return its normalized format.
fn validate_image_url(url: &str) -> Option<String> {
    if url.chars().any(char::is_whitespace) {
        return None;
    }
    let parsed = reqwest::Url::parse(url).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?;
    let allowed = crate::providers::allowed_download_hosts("danbooru")?;
    if !allowed.contains(&host) {
        return None;
    }
    let file = parsed.path().rsplit('/').next()?;
    let ext = file.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some("jpg".to_string()),
        "png" => Some("png".to_string()),
        "webp" => Some("webp".to_string()),
        _ => None,
    }
}

fn parse_positive_id(value: &serde_json::Value) -> Option<String> {
    let id = match value {
        serde_json::Value::Number(number) => number.as_u64()?,
        serde_json::Value::String(text) => text.trim().parse::<u64>().ok()?,
        _ => return None,
    };
    if id == 0 {
        None
    } else {
        Some(id.to_string())
    }
}

fn map_post(entry: &serde_json::Value, min_width: Option<u32>) -> Option<RemoteWallpaper> {
    if entry["rating"].as_str() != Some("e") {
        return None;
    }
    for flag in ["is_deleted", "is_banned", "is_flagged", "is_pending"] {
        if entry[flag].as_bool() == Some(true) {
            return None;
        }
    }
    let id = parse_positive_id(entry.get("id")?)?;
    let tag_data = collect_tag_strings(entry)?;
    // Safety/legal blocklist: drop tagged results even if the API ignores query negatives.
    if !tags_are_safe(&tag_data) {
        return None;
    }
    let width = entry["image_width"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v > 0)?;
    let height = entry["image_height"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v > 0)?;
    if let Some(min) = min_width {
        if width < min {
            return None;
        }
    }
    let non_empty = |value: &serde_json::Value| {
        value
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let large = non_empty(&entry["large_file_url"]);
    let full_url = non_empty(&entry["file_url"]).or_else(|| large.clone())?;
    let thumb_url = non_empty(&entry["preview_file_url"]).or(large)?;
    let format = validate_image_url(&full_url)?;
    validate_image_url(&thumb_url)?;
    let author = non_empty(&entry["tag_string_artist"]).map(|s| s.replace('_', " "));
    Some(RemoteWallpaper {
        provider: "danbooru".to_string(),
        title: format!("Danbooru {id}"),
        source_url: format!("https://danbooru.donmai.us/posts/{id}"),
        remote_id: id,
        thumb_url,
        full_url,
        width: Some(width),
        height: Some(height),
        file_size: entry["file_size"].as_u64(),
        format,
        author,
        license: None,
        license_url: None,
        credit_text: None,
    })
}

fn build_tags(query: &SearchQuery) -> String {
    let text = query.text.trim();
    let mut tags: Vec<String> = vec!["rating:e".to_string()];
    let mut plain_tags = 0usize;
    for token in text.split_whitespace() {
        if plain_tags >= MAX_PLAIN_TAGS {
            break;
        }
        // Ignore user-supplied metatags so rating/width/order stay under our control.
        if token.contains(':') {
            continue;
        }
        tags.push(token.to_string());
        plain_tags += 1;
    }
    if let Some(width) = query.min_width {
        tags.push(format!("width:>={width}"));
    }
    // Danbooru counts `order:` toward the 2-tag anonymous limit; only add it if budget remains.
    if plain_tags < MAX_PLAIN_TAGS {
        match query.sort {
            SortOrder::Popular | SortOrder::Relevance => tags.push("order:score".to_string()),
            SortOrder::Latest => {}
        }
    }
    tags.join(" ")
}

impl DanbooruProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        if query.page > MAX_PAGE {
            return Ok(SearchPage {
                items: Vec::new(),
                page: query.page,
                has_more: false,
                total: None,
            });
        }
        let api_page = query.page.max(1);
        let params: Vec<(String, String)> = vec![
            ("tags".into(), build_tags(query)),
            ("limit".into(), PAGE_LIMIT.to_string()),
            ("page".into(), api_page.to_string()),
        ];

        let mut request = self
            .client
            .get(format!("{}/posts.json", self.base_url))
            .query(&params);
        if let Some(credential) = self.credentials.get("danbooru") {
            request = request.basic_auth(credential.identifier, Some(credential.secret));
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("Could not reach Danbooru: {e}"))?;
        let status = response.status().as_u16();
        if matches!(status, 401 | 403) {
            return Err("Danbooru rejected the API credentials. Check them in Settings.".to_string());
        }
        if status == 429 {
            return Err("Danbooru is rate-limiting requests. Wait a minute and try again.".to_string());
        }
        if status == 400 || status == 422 {
            return Err("Danbooru rejected the search query. Try fewer or simpler tags.".to_string());
        }
        if !response.status().is_success() {
            return Err("Danbooru is temporarily unavailable. Try again later.".to_string());
        }
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("Could not reach Danbooru or it returned invalid data: {e}"))?;
        let raw = body.as_array().ok_or_else(|| {
            "Could not reach Danbooru or it returned invalid data: expected a JSON array".to_string()
        })?;
        let raw_len = raw.len();
        let items: Vec<RemoteWallpaper> = raw
            .iter()
            .filter_map(|entry| map_post(entry, query.min_width))
            .collect();
        Ok(SearchPage {
            items,
            page: query.page,
            has_more: raw_len == PAGE_LIMIT as usize,
            total: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AspectFilter, SortOrder};
    use crate::providers::Provider;
    use serde_json::{Value, json};
    use std::time::Duration;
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

    fn valid_post(id: u64) -> Value {
        json!({
            "id": id,
            "rating": "e",
            "file_url": "https://cdn.donmai.us/original/ab/cd/abcd.jpg",
            "large_file_url": "https://cdn.donmai.us/sample/ab/cd/sample-abcd.jpg",
            "preview_file_url": "https://cdn.donmai.us/preview/ab/cd/abcd.jpg",
            "image_width": 3840,
            "image_height": 2160,
            "file_size": 1234567,
            "tag_string": "landscape scenic sky",
            "tag_string_general": "landscape scenic sky",
            "tag_string_artist": "some_artist",
            "tag_string_character": "",
            "tag_string_copyright": "",
            "tag_string_meta": ""
        })
    }

    async fn serve(body: Value) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        server
    }

    #[test]
    fn info_matches_contract() {
        let provider = DanbooruProvider::with_base_url("http://127.0.0.1:1");
        let info = provider.info();
        assert_eq!(info.id, "danbooru");
        assert_eq!(info.name, "Danbooru");
        assert!(info.static_only);
        assert!(info.filters.contains(&"nsfw".to_string()));
        assert!(info.filters.contains(&"minWidth".to_string()));
        assert!(info.filters.contains(&"sort".to_string()));
        assert!(!info.filters.contains(&"aspect".to_string()));
    }

    #[tokio::test]
    async fn request_includes_rating_e_and_caps_plain_tags() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .and(query_param("limit", "24"))
            .and(query_param("page", "2"))
            .and(query_param(
                "tags",
                "rating:e landscape nature width:>=2560",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;

        let provider = DanbooruProvider::with_base_url(server.uri());
        let q = SearchQuery {
            page: 2,
            min_width: Some(2560),
            sort: SortOrder::Popular,
            ..query("  landscape   nature   extra   rating:s ")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.page, 2);
        assert!(page.items.is_empty());
        assert!(!page.has_more);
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
    async fn maps_sort_and_empty_text() {
        for (text, sort, expected) in [
            ("nature", SortOrder::Popular, "rating:e nature order:score"),
            ("nature", SortOrder::Relevance, "rating:e nature order:score"),
            ("nature", SortOrder::Latest, "rating:e nature"),
            ("   ", SortOrder::Popular, "rating:e order:score"),
            ("   ", SortOrder::Relevance, "rating:e order:score"),
            ("   ", SortOrder::Latest, "rating:e"),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/posts.json"))
                .and(query_param("tags", expected))
                .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
                .expect(1)
                .mount(&server)
                .await;
            let provider = DanbooruProvider::with_base_url(server.uri());
            let q = SearchQuery {
                sort,
                ..query(text)
            };
            provider.search(&q).await.expect("search should succeed");
            server.verify().await;
        }
    }

    fn count_counted_plain_tags(tags: &str) -> usize {
        tags.split_whitespace()
            .filter(|token| !token.contains(':') || token.starts_with("order:"))
            .count()
    }

    #[test]
    fn tag_budget_never_exceeds_two_plain_tags() {
        for text in ["", "   ", "a", "a b", "a b c", "a b c d", "a rating:s b", "x order:rank"] {
            for sort in [SortOrder::Relevance, SortOrder::Popular, SortOrder::Latest] {
                for min_width in [None, Some(2560)] {
                    let q = SearchQuery {
                        text: text.to_string(),
                        page: 1,
                        min_width,
                        aspect: AspectFilter::Any,
                        sort,
                    };
                    let tags = build_tags(&q);
                    assert!(
                        tags == "rating:e" || tags.starts_with("rating:e "),
                        "got: {tags}"
                    );
                    assert!(
                        count_counted_plain_tags(&tags) <= 2,
                        "too many tags for text={text:?} sort={sort:?}: {tags}"
                    );
                    assert!(!tags.contains("order:rank"), "got: {tags}");
                    let user_tokens = text
                        .split_whitespace()
                        .filter(|token| !token.contains(':'))
                        .count()
                        .min(2);
                    if user_tokens >= 2 {
                        assert!(
                            !tags.contains("order:"),
                            "order must be omitted with 2 plain tags: {tags}"
                        );
                    }
                }
            }
        }

        let one = SearchQuery {
            text: "a".into(),
            page: 1,
            min_width: Some(1080),
            aspect: AspectFilter::Any,
            sort: SortOrder::Popular,
        };
        assert_eq!(build_tags(&one), "rating:e a width:>=1080 order:score");
        let two = SearchQuery {
            text: "a b".into(),
            page: 1,
            min_width: Some(1080),
            aspect: AspectFilter::Any,
            sort: SortOrder::Popular,
        };
        assert_eq!(build_tags(&two), "rating:e a b width:>=1080");
    }

    #[tokio::test]
    async fn maps_valid_explicit_post() {
        let server = serve(json!([valid_post(123)])).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.page, 1);
        assert!(!page.has_more);
        assert!(page.total.is_none());
        let item = &page.items[0];
        assert_eq!(item.provider, "danbooru");
        assert_eq!(item.remote_id, "123");
        assert_eq!(item.title, "Danbooru 123");
        assert_eq!(item.full_url, "https://cdn.donmai.us/original/ab/cd/abcd.jpg");
        assert_eq!(item.thumb_url, "https://cdn.donmai.us/preview/ab/cd/abcd.jpg");
        assert_eq!(item.source_url, "https://danbooru.donmai.us/posts/123");
        assert_eq!(item.width, Some(3840));
        assert_eq!(item.height, Some(2160));
        assert_eq!(item.file_size, Some(1234567));
        assert_eq!(item.format, "jpg");
        assert_eq!(item.author.as_deref(), Some("some artist"));
        assert!(item.license.is_none());
        assert!(item.license_url.is_none());
        assert!(item.credit_text.is_none());
    }

    #[tokio::test]
    async fn maps_fallbacks_and_formats() {
        let mut no_file = valid_post(1);
        no_file.as_object_mut().expect("object").remove("file_url");
        no_file["large_file_url"] = json!("https://cdn.donmai.us/original/ab/cd/abcd.png?foo=1");
        no_file.as_object_mut().expect("object").remove("preview_file_url");

        let mut no_author = valid_post(2);
        no_author["tag_string_artist"] = json!("");
        no_author["file_url"] = json!("https://cdn.donmai.us/original/ab/cd/abcd.webp");
        no_author["preview_file_url"] = json!("https://cdn.donmai.us/preview/ab/cd/abcd.jpeg");

        let server = serve(json!([no_file, no_author])).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 2);

        assert_eq!(page.items[0].remote_id, "1");
        assert_eq!(page.items[0].full_url, "https://cdn.donmai.us/original/ab/cd/abcd.png?foo=1");
        assert_eq!(page.items[0].thumb_url, "https://cdn.donmai.us/original/ab/cd/abcd.png?foo=1");
        assert_eq!(page.items[0].format, "png");

        assert_eq!(page.items[1].remote_id, "2");
        assert_eq!(page.items[1].format, "webp");
        assert!(page.items[1].author.is_none());
    }

    #[test]
    fn safety_blocklist_catches_terms_and_segments() {
        assert!(tags_are_safe("rating:explicit landscape_1girl solo"));
        for tag in [
            "loli",
            "LOLI",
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
            "young_girl",
            "aged_down",
            "age_regression",
            "little_girl",
            "little_boy",
            "schoolgirl",
            "schoolboy",
            "foo:loli_porn",
            "artist/lolicon",
            "young-adult",
            "very_little_girl",
        ] {
            assert!(!tags_are_safe(tag), "tag should be blocked: {tag}");
        }
    }

    #[tokio::test]
    async fn rejects_loli_shota_and_missing_tags() {
        let mut loli = valid_post(2);
        loli["tag_string"] = json!("1girl solo loli");
        loli["tag_string_general"] = json!("1girl solo loli");

        let mut shota = valid_post(3);
        shota["tag_string_general"] = json!("1boy shota short_shorts");

        let mut young = valid_post(4);
        young["tag_string_character"] = json!("young_girl");

        let mut no_tags = valid_post(5);
        let object = no_tags.as_object_mut().expect("object");
        object.retain(|key, _| !(key == "tag_string" || key.starts_with("tag_string_")));

        let mut empty_tags = valid_post(6);
        for key in [
            "tag_string",
            "tag_string_general",
            "tag_string_artist",
            "tag_string_character",
            "tag_string_copyright",
            "tag_string_meta",
        ] {
            empty_tags[key] = json!("");
        }

        let mut missing_primary = valid_post(8);
        // Other tag_string_* fields remain populated, but the primary tag_string is gone.
        missing_primary.as_object_mut().expect("object").remove("tag_string");

        let mut whitespace_primary = valid_post(9);
        whitespace_primary["tag_string"] = json!("   ");

        let safe = valid_post(7);
        let server = serve(json!([
            loli,
            shota,
            young,
            safe,
            no_tags,
            empty_tags,
            missing_primary,
            whitespace_primary
        ]))
        .await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "7");
    }

    #[tokio::test]
    async fn requires_positive_numeric_id() {
        let mut numeric_string = valid_post(5);
        numeric_string["id"] = json!("456");

        let mut items = vec![numeric_string];
        for (offset, bad) in [
            json!(0),
            json!("0"),
            json!(-7),
            json!("abc"),
            json!("12abc"),
            json!(""),
            json!(null),
            json!(1.5),
        ]
        .into_iter()
        .enumerate()
        {
            let mut item = valid_post(100 + offset as u64);
            item["id"] = bad;
            items.push(item);
        }
        items.push(valid_post(1));

        let server = serve(Value::Array(items)).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        let ids: Vec<&str> = page.items.iter().map(|item| item.remote_id.as_str()).collect();
        assert_eq!(ids, vec!["456", "1"]);
        assert_eq!(page.items[0].source_url, "https://danbooru.donmai.us/posts/456");
        assert_eq!(page.items[0].title, "Danbooru 456");
    }

    #[tokio::test]
    async fn rejects_untrusted_image_hosts() {
        let mut items: Vec<Value> = Vec::new();

        let mut evil_full = valid_post(2);
        evil_full["file_url"] = json!("https://evil.example/original/ab/cd/abcd.jpg");
        items.push(evil_full);

        let mut spoof_full = valid_post(3);
        spoof_full["file_url"] =
            json!("https://cdn.donmai.us.evil.example/original/ab/cd/abcd.jpg");
        items.push(spoof_full);

        let mut evil_thumb = valid_post(4);
        evil_thumb["preview_file_url"] = json!("https://evil.example/preview/ab/cd/abcd.jpg");
        items.push(evil_thumb);

        let mut spoof_thumb = valid_post(5);
        spoof_thumb["preview_file_url"] =
            json!("https://cdn.donmai.us.evil.example/preview/ab/cd/abcd.jpg");
        items.push(spoof_thumb);

        let mut evil_fallback_thumb = valid_post(6);
        evil_fallback_thumb.as_object_mut().expect("object").remove("preview_file_url");
        evil_fallback_thumb["large_file_url"] =
            json!("https://evil.example/sample/ab/cd/sample-abcd.jpg");
        items.push(evil_fallback_thumb);

        let mut spoof_fallback_full = valid_post(7);
        let object = spoof_fallback_full.as_object_mut().expect("object");
        object.remove("file_url");
        object.remove("preview_file_url");
        spoof_fallback_full["large_file_url"] =
            json!("https://cdn.donmai.us.evil.example/sample/ab/cd/sample-abcd.jpg");
        items.push(spoof_fallback_full);

        items.push(valid_post(1));

        let server = serve(Value::Array(items)).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1");
    }

    #[tokio::test]
    async fn enforces_explicit_rating_and_skips_moderation_flags() {
        let mut general = valid_post(2);
        general["rating"] = json!("s");
        let mut questionable = valid_post(3);
        questionable["rating"] = json!("q");
        let mut no_rating = valid_post(4);
        no_rating.as_object_mut().expect("object").remove("rating");

        let mut items = vec![general, questionable, no_rating];
        for (offset, flag) in ["is_deleted", "is_banned", "is_flagged", "is_pending"]
            .iter()
            .enumerate()
        {
            let mut flagged = valid_post(10 + offset as u64);
            flagged[*flag] = json!(true);
            items.push(flagged);
        }
        items.push(valid_post(1));

        let server = serve(Value::Array(items)).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1");
    }

    #[tokio::test]
    async fn drops_malformed_non_https_and_non_image_items() {
        let mut items: Vec<Value> = Vec::new();

        let mut http_full = valid_post(1);
        http_full["file_url"] = json!("http://cdn.donmai.us/original/ab/cd/abcd.jpg");
        items.push(http_full);

        let mut http_thumb = valid_post(2);
        http_thumb["preview_file_url"] = json!("http://cdn.donmai.us/preview/ab/cd/abcd.jpg");
        items.push(http_thumb);

        let mut no_full = valid_post(3);
        let object = no_full.as_object_mut().expect("object");
        object.remove("file_url");
        object.remove("large_file_url");
        items.push(no_full);

        let mut gif = valid_post(4);
        gif["file_url"] = json!("https://cdn.donmai.us/original/ab/cd/abcd.gif");
        items.push(gif);

        let mut no_thumb = valid_post(5);
        let object = no_thumb.as_object_mut().expect("object");
        object.remove("preview_file_url");
        object.remove("large_file_url");
        items.push(no_thumb);

        let mut zero_width = valid_post(6);
        zero_width["image_width"] = json!(0);
        items.push(zero_width);

        let mut missing_height = valid_post(7);
        missing_height.as_object_mut().expect("object").remove("image_height");
        items.push(missing_height);

        let mut missing_id = valid_post(8);
        missing_id.as_object_mut().expect("object").remove("id");
        items.push(missing_id);

        let mut empty_id = valid_post(9);
        empty_id["id"] = json!("");
        items.push(empty_id);

        items.push(valid_post(10));

        let server = serve(Value::Array(items)).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "10");
    }

    #[tokio::test]
    async fn pagination_uses_raw_result_count() {
        let mut raw: Vec<Value> = (1..=24).map(valid_post).collect();
        raw[5]["tag_string_general"] = json!("loli");
        let server = serve(Value::Array(raw)).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let q = SearchQuery {
            page: 3,
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.items.len(), 23);
        assert_eq!(page.page, 3);
        assert!(page.has_more);
        assert!(page.total.is_none());

        let short: Vec<Value> = (1..=23).map(valid_post).collect();
        let server = serve(Value::Array(short)).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 23);
        assert!(!page.has_more);
    }

    #[tokio::test]
    async fn page_above_1000_returns_empty_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let q = SearchQuery {
            page: 1001,
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert_eq!(page.page, 1001);
        assert!(!page.has_more);
        assert!(page.total.is_none());
        server.verify().await;
    }

    #[tokio::test]
    async fn maps_errors_and_bad_payloads_to_friendly_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(
            err,
            "Danbooru is rate-limiting requests. Wait a minute and try again."
        );

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(
            err,
            "Danbooru is temporarily unavailable. Try again later."
        );

        for status in [400, 422] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/posts.json"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let provider = DanbooruProvider::with_base_url(server.uri());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(
                err,
                "Danbooru rejected the search query. Try fewer or simpler tags.",
                "status {status}"
            );
        }

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert!(
            err.to_lowercase().contains("could not reach danbooru")
                || err.to_lowercase().contains("invalid data"),
            "got: {err}"
        );

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{\"error\":\"nope\"}"))
            .mount(&server)
            .await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert!(err.to_lowercase().contains("invalid data"), "got: {err}");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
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
        let provider = DanbooruProvider::with_client_and_base_url(client, server.uri());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert!(err.to_lowercase().contains("could not reach"), "got: {err}");
    }

    #[tokio::test]
    async fn configured_credentials_send_basic_auth_without_url_params() {
        // base64("alice:secret")
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .and(header("authorization", "Basic YWxpY2U6c2VjcmV0"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;

        let credentials = Credentials::in_memory();
        credentials.set("danbooru", "alice", "secret").unwrap();
        let provider = DanbooruProvider::with_base_url(server.uri()).with_credentials(credentials);
        provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        server.verify().await;

        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);
        let request_query = requests[0].url.query().unwrap_or("");
        assert!(!request_query.contains("secret") && !request_query.contains("alice"));
        assert!(!request_query.contains("api_key") && !request_query.contains("login"));
    }

    #[tokio::test]
    async fn unconfigured_credentials_send_no_authorization_header() {
        let server = serve(json!([])).await;
        let provider = DanbooruProvider::with_base_url(server.uri());
        provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");

        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].headers.get("authorization").is_none());
        let request_query = requests[0].url.query().unwrap_or("");
        assert!(!request_query.contains("api_key") && !request_query.contains("login"));
    }

    #[tokio::test]
    async fn rejected_credentials_map_to_friendly_error_without_echoing_them() {
        for status in [401u16, 403] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/posts.json"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let credentials = Credentials::in_memory();
            credentials.set("danbooru", "alice", "secret").unwrap();
            let provider =
                DanbooruProvider::with_base_url(server.uri()).with_credentials(credentials);
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(
                err,
                "Danbooru rejected the API credentials. Check them in Settings."
            );
            assert!(!err.contains("secret") && !err.contains("alice"));
        }
    }
}
