//! e621 static search provider (explicit/NSFW only; optional API credentials).

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, SearchPage, SearchQuery, SortOrder};
use crate::providers::{SearchFuture, USER_AGENT};
use serde_json::Value;

/// Default e621 API base.
pub const DEFAULT_BASE_URL: &str = "https://e621.net";

const PAGE_LIMIT: u32 = 24;
const MAX_PAGE: u32 = 750;
const MAX_TAGS: usize = 40;
/// Upper bound for user-supplied tokens so rating/width/order/negatives always survive.
const MAX_USER_TAGS: usize = 18;

/// Negative tags sent on every request (same set as yande.re).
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

/// Local defense-in-depth blocklist: any tag or segment starting with one of these drops the post.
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

/// e621 search adapter.
pub struct E621Provider {
    client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

impl E621Provider {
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
            .expect("could not build e621 test client");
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

impl crate::providers::Provider for E621Provider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "e621".to_string(),
            name: "e621".to_string(),
            static_only: true,
            // "aspect" is omitted: e621's ratio metatag is not a reliable match for 16x9/16x10/21x9.
            filters: vec!["nsfw".into(), "minWidth".into(), "sort".into()],
            requires_credentials: true,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

fn order_metatag(sort: SortOrder) -> &'static str {
    match sort {
        SortOrder::Popular => "order:score",
        SortOrder::Latest => "order:created_at",
        SortOrder::Relevance => "order:score",
    }
}

fn build_tags(query: &SearchQuery) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    tags.push("rating:e".to_string());
    if let Some(width) = query.min_width.filter(|w| *w > 0) {
        tags.push(format!("width:>={width}"));
    }
    tags.push(order_metatag(query.sort).to_string());
    tags.extend(SAFETY_NEGATIVE_TAGS.iter().map(|tag| (*tag).to_string()));
    let budget = MAX_USER_TAGS.min(MAX_TAGS.saturating_sub(tags.len()));
    for word in query.text.trim().split_whitespace().take(budget) {
        if !word.is_empty() {
            tags.push(word.to_string());
        }
    }
    tags
}

/// Validates an HTTPS static image URL on an allowlisted e621 host and returns its normalized format.
fn validate_image_url(raw: &str) -> Option<&'static str> {
    if raw.chars().any(char::is_whitespace) {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?;
    let allowed = crate::providers::allowed_download_hosts("e621")?;
    if !allowed.iter().any(|h| h.eq_ignore_ascii_case(host)) {
        return None;
    }
    let file = url.path().rsplit('/').next()?;
    let (stem, ext) = file.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Some("jpg"),
        "png" => Some("png"),
        "webp" => Some("webp"),
        _ => None,
    }
}

/// Thumb fields are URL strings in the live API; legacy `{ "url": "..." }` objects are also accepted.
fn url_field(value: &Value) -> Option<&str> {
    match value {
        Value::String(url) => Some(url.as_str()),
        Value::Object(_) => value.get("url").and_then(Value::as_str),
        _ => None,
    }
}

fn is_blocked_tag(tag: &str) -> bool {
    let lower = tag.to_lowercase();
    if BLOCKED_TAG_PREFIXES.iter().any(|blocked| lower.starts_with(blocked)) {
        return true;
    }
    let normalized = lower.replace(['-', ':', '/'], "_");
    if BLOCKED_TAG_PREFIXES
        .iter()
        .any(|blocked| normalized.starts_with(blocked))
    {
        return true;
    }
    let segments: Vec<&str> = normalized.split('_').filter(|s| !s.is_empty()).collect();
    if segments
        .iter()
        .any(|seg| BLOCKED_TAG_PREFIXES.iter().any(|blocked| seg.starts_with(blocked)))
    {
        return true;
    }
    // Catch compound entries spanning separators, e.g. `very_little_girl` / `blonde_little_girl`.
    segments.windows(2).any(|pair| {
        let joined = format!("{}_{}", pair[0], pair[1]);
        BLOCKED_TAG_PREFIXES
            .iter()
            .any(|blocked| blocked.contains('_') && joined.starts_with(blocked))
    })
}

fn has_blocked_tag(tags: &[String]) -> bool {
    tags.iter().any(|tag| is_blocked_tag(tag))
}

impl E621Provider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        let page = query.page.max(1);
        if query.page > MAX_PAGE {
            return Ok(SearchPage {
                items: Vec::new(),
                page: query.page,
                has_more: false,
                total: None,
            });
        }
        let tags = build_tags(query);
        let params: Vec<(String, String)> = vec![
            ("tags".into(), tags.join(" ")),
            ("limit".into(), PAGE_LIMIT.to_string()),
            ("page".into(), page.to_string()),
        ];

        let mut request = self
            .client
            .get(format!("{}/posts.json", self.base_url))
            .query(&params);
        if let Some(credential) = self.credentials.get("e621") {
            request = request.basic_auth(credential.identifier, Some(credential.secret));
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("Could not reach e621: {e}"))?;
        let status = response.status().as_u16();
        if matches!(status, 401 | 403) {
            return Err("e621 rejected the API credentials. Check them in Settings.".to_string());
        }
        if status == 429 || status == 503 {
            return Err("e621 is rate-limiting requests. Wait a minute and try again.".to_string());
        }
        if status == 400 || status == 422 {
            return Err("e621 rejected the search query. Try fewer or simpler tags.".to_string());
        }
        if !response.status().is_success() {
            return Err("e621 is temporarily unavailable. Try again later.".to_string());
        }
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("e621 returned invalid data: {e}"))?;
        let posts = body
            .as_array()
            .ok_or_else(|| "e621 returned invalid data: expected a list of posts".to_string())?;

        let raw_len = posts.len();
        let mut items = Vec::new();
        for entry in posts {
            if entry["rating"].as_str() != Some("e") {
                continue;
            }
            let flags = &entry["flags"];
            if flags["deleted"].as_bool() == Some(true)
                || flags["pending"].as_bool() == Some(true)
                || flags["flagged"].as_bool() == Some(true)
            {
                continue;
            }
            let raw_tags = match entry["tags"].as_array() {
                Some(tags) if !tags.is_empty() => tags,
                _ => continue,
            };
            let mut tags: Vec<String> = Vec::with_capacity(raw_tags.len());
            let mut unparseable = false;
            for tag in raw_tags {
                match tag.as_str() {
                    Some(tag) => tags.push(tag.to_string()),
                    None => {
                        unparseable = true;
                        break;
                    }
                }
            }
            if unparseable || tags.is_empty() || has_blocked_tag(&tags) {
                continue;
            }

            let id = match entry["id"].as_u64() {
                Some(id) if id > 0 => id.to_string(),
                _ => continue,
            };
            let files = &entry["files"];
            let original = &files["original"];
            let full_url = match original["url"].as_str() {
                Some(url) => url,
                None => continue,
            };
            let format = match validate_image_url(full_url) {
                Some(format) => format,
                None => continue,
            };
            let width = match original["width"].as_u64().and_then(|v| u32::try_from(v).ok()) {
                Some(w) if w > 0 => w,
                _ => continue,
            };
            let height = match original["height"].as_u64().and_then(|v| u32::try_from(v).ok()) {
                Some(h) if h > 0 => h,
                _ => continue,
            };
            let thumb_url = [
                &files["preview"]["jpg"],
                &files["preview"]["webp"],
                &files["sample"]["jpg"],
                &files["sample"]["webp"],
            ]
            .iter()
            .filter_map(|value| url_field(value))
            .find(|url| validate_image_url(url).is_some())
            .map(str::to_string);
            let thumb_url = match thumb_url {
                Some(url) => url,
                None => continue,
            };

            let author = entry["uploader_name"]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string);
            let credit_text = match &author {
                Some(author) => format!("{author} · e621"),
                None => "e621".to_string(),
            };
            items.push(crate::models::RemoteWallpaper {
                provider: "e621".to_string(),
                remote_id: id.clone(),
                title: format!("e621 {id}"),
                thumb_url,
                full_url: full_url.to_string(),
                width: Some(width),
                height: Some(height),
                file_size: files["meta"]["size"].as_u64(),
                format: format.to_string(),
                source_url: format!("https://e621.net/posts/{id}"),
                author,
                license: None,
                license_url: None,
                credit_text: Some(credit_text),
            });
        }

        Ok(SearchPage {
            items,
            page,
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
    use wiremock::matchers::{header, method, path, query_param};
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

    fn post(id: u64, rating: &str, tags: &[&str]) -> Value {
        json!({
            "id": id,
            "rating": rating,
            "tags": tags,
            "files": {
                "original": {
                    "width": 1920,
                    "height": 1080,
                    "url": format!("https://static1.e621.net/data/ab/cd/{id}.jpg"),
                    "ext": "jpg"
                },
                "preview": {
                    "width": 256,
                    "height": 144,
                    "jpg": format!("https://static1.e621.net/data/preview/ab/cd/{id}.jpg"),
                    "webp": format!("https://static1.e621.net/data/preview/ab/cd/{id}.webp")
                },
                "sample": {
                    "width": 850,
                    "height": 478,
                    "jpg": format!("https://static1.e621.net/data/sample/ab/cd/{id}.jpg"),
                    "webp": format!("https://static1.e621.net/data/sample/ab/cd/{id}.webp")
                },
                "meta": { "size": 123456 }
            },
            "uploader_name": "artist_name",
            "flags": { "deleted": false, "pending": false, "flagged": false },
            "sources": [format!("https://static1.e621.net/source/{id}")]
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
    fn info_contract() {
        let provider = E621Provider::with_base_url("http://127.0.0.1:1");
        let info = provider.info();
        assert_eq!(info.id, "e621");
        assert_eq!(info.name, "e621");
        assert!(info.static_only);
        assert!(info.filters.contains(&"nsfw".to_string()));
        assert!(info.filters.contains(&"minWidth".to_string()));
        assert!(info.filters.contains(&"sort".to_string()));
        assert!(!info.filters.contains(&"aspect".to_string()));
    }

    #[test]
    fn tags_keep_fixed_tags_and_cap_total_at_40() {
        let mut q = query("");
        q.min_width = Some(2560);
        q.sort = SortOrder::Latest;
        let tags = build_tags(&q);
        assert_eq!(tags[0], "rating:e");
        assert_eq!(tags[1], "width:>=2560");
        assert_eq!(tags[2], "order:created_at");
        for neg in SAFETY_NEGATIVE_TAGS {
            assert!(tags.contains(&(*neg).to_string()), "missing {neg}");
        }
        assert_eq!(tags.len(), 1 + 1 + 1 + SAFETY_NEGATIVE_TAGS.len());

        let many = (0..100).map(|i| format!("tag{i}")).collect::<Vec<_>>().join(" ");
        let q = SearchQuery {
            page: 1,
            min_width: Some(3840),
            aspect: AspectFilter::Any,
            sort: SortOrder::Popular,
            text: many,
        };
        let tags = build_tags(&q);
        assert_eq!(tags.len(), 40);
        assert!(tags.join(" ").split_whitespace().count() <= 40);
        assert!(tags.contains(&"rating:e".to_string()));
        assert!(tags.contains(&"width:>=3840".to_string()));
        assert!(tags.contains(&"order:score".to_string()));
        for neg in SAFETY_NEGATIVE_TAGS {
            assert!(tags.contains(&(*neg).to_string()), "missing {neg}");
        }
        assert!(tags.contains(&"tag0".to_string()));
        assert!(tags.contains(&"tag17".to_string()));
        assert!(!tags.contains(&"tag18".to_string()));

        // Without min_width the cap is still bounded and fixed tags survive.
        let many = (0..100).map(|i| format!("tag{i}")).collect::<Vec<_>>().join(" ");
        let q = SearchQuery {
            page: 1,
            min_width: None,
            aspect: AspectFilter::Any,
            sort: SortOrder::Relevance,
            text: many,
        };
        let tags = build_tags(&q);
        assert_eq!(tags.len(), 1 + 1 + 19 + MAX_USER_TAGS);
        assert!(tags.len() <= 40);
        assert!(tags.contains(&"rating:e".to_string()));
        assert!(tags.contains(&"order:score".to_string()));
        for neg in SAFETY_NEGATIVE_TAGS {
            assert!(tags.contains(&(*neg).to_string()), "missing {neg}");
        }
    }

    #[tokio::test]
    async fn sends_explicit_and_safety_tags_and_filters() {
        let server = MockServer::start().await;
        let expected_tags = format!(
            "rating:e width:>=2560 order:score {SAFETY_SUFFIX} nature 2560x1440"
        );
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .and(query_param("tags", expected_tags.as_str()))
            .and(query_param("limit", "24"))
            .and(query_param("page", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let q = SearchQuery {
            min_width: Some(2560),
            ..query("  nature 2560x1440  ")
        };
        let page = provider.search(&q).await.expect("search should succeed");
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
    async fn sends_sort_and_page_without_optional_filters() {
        let server = MockServer::start().await;
        let expected_tags = format!("rating:e order:created_at {SAFETY_SUFFIX}");
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .and(query_param("tags", expected_tags.as_str()))
            .and(query_param("limit", "24"))
            .and(query_param("page", "2"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let q = SearchQuery {
            page: 2,
            sort: SortOrder::Latest,
            ..query("   ")
        };
        provider.search(&q).await.expect("search should succeed");
        server.verify().await;
    }

    #[tokio::test]
    async fn maps_valid_explicit_post() {
        let mut body = post(123456, "e", &["landscape", "sunset", "artist:someone"]);
        body["uploader_name"] = json!("JaneDoe");
        let server = serve(json!([body])).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("sunset")).await.expect("search should succeed");
        assert_eq!(page.page, 1);
        assert!(!page.has_more);
        assert!(page.total.is_none());
        assert_eq!(page.items.len(), 1);
        let item = &page.items[0];
        assert_eq!(item.provider, "e621");
        assert_eq!(item.remote_id, "123456");
        assert_eq!(item.full_url, "https://static1.e621.net/data/ab/cd/123456.jpg");
        assert_eq!(item.thumb_url, "https://static1.e621.net/data/preview/ab/cd/123456.jpg");
        assert_eq!(item.source_url, "https://e621.net/posts/123456");
        assert_eq!(item.width, Some(1920));
        assert_eq!(item.height, Some(1080));
        assert_eq!(item.file_size, Some(123456));
        assert_eq!(item.format, "jpg");
        assert_eq!(item.author.as_deref(), Some("JaneDoe"));
        assert_eq!(item.credit_text.as_deref(), Some("JaneDoe · e621"));
        assert!(item.license.is_none());
        assert!(item.license_url.is_none());
    }

    #[tokio::test]
    async fn thumb_falls_back_from_preview_jpg_to_webp_then_sample() {
        let mut webp = post(2, "e", &["landscape"]);
        webp["files"]["preview"]["jpg"] = json!(null);
        webp["uploader_name"] = json!("");
        let mut sample = post(3, "e", &["landscape", "png"]);
        sample["files"]["preview"] = json!({});
        sample["files"]["original"]["url"] = json!("https://static1.e621.net/data/ab/cd/3.PNG");
        sample["files"]["meta"] = json!({});
        let mut legacy = post(4, "e", &["landscape"]);
        legacy["files"]["preview"]["jpg"] = json!({
            "url": "https://static.e621.net/data/preview/ab/cd/4.jpg"
        });
        legacy["files"]["preview"]["webp"] = json!(null);
        let server = serve(json!([webp, sample, legacy])).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 3);
        assert_eq!(page.items[0].thumb_url, "https://static1.e621.net/data/preview/ab/cd/2.webp");
        assert!(page.items[0].author.is_none());
        assert_eq!(page.items[0].credit_text.as_deref(), Some("e621"));
        assert_eq!(page.items[1].thumb_url, "https://static1.e621.net/data/sample/ab/cd/3.jpg");
        assert_eq!(page.items[1].format, "png");
        assert!(page.items[1].file_size.is_none());
        assert_eq!(page.items[2].thumb_url, "https://static.e621.net/data/preview/ab/cd/4.jpg");
    }

    #[tokio::test]
    async fn safety_blocklist_drops_unsafe_tags() {
        let posts = vec![
            post(1, "e", &["young"]),
            post(2, "e", &["cub"]),
            post(3, "e", &["loli"]),
            post(4, "e", &["Landscape", "Young_girl"]),
            post(5, "e", &["little_girl"]),
            post(6, "e", &["little-girl"]),
            post(7, "e", &["schoolgirl"]),
            post(8, "e", &["aged_down"]),
            post(9, "e", &["character:lolicon"]),
            post(10, "e", &["very_little_girl"]),
            post(11, "e", &["blonde_little_girl"]),
            post(12, "e", &["very_little_boy"]),
            post(20, "e", &["safe", "landscape"]),
        ];
        let server = serve(Value::Array(posts)).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "20");
    }

    #[test]
    fn blocklist_catches_compound_phrases_across_segments() {
        for tag in [
            "very_little_girl",
            "blonde_little_girl",
            "foo_little_boy_bar",
            "some_aged_down_thing",
            "little_girl",
            "LOLI",
            "tag:young_girl",
        ] {
            assert!(is_blocked_tag(tag), "{tag} should be blocked");
        }
        for tag in ["landscape", "mountain_lake", "1girl", "safe_tag"] {
            assert!(!is_blocked_tag(tag), "{tag} should be allowed");
        }
    }

    #[tokio::test]
    async fn drops_non_explicit_flagged_and_malformed_posts() {
        let mut deleted = post(2, "e", &["landscape"]);
        deleted["flags"]["deleted"] = json!(true);
        let mut pending = post(3, "e", &["landscape"]);
        pending["flags"]["pending"] = json!(true);
        let mut flagged = post(4, "e", &["landscape"]);
        flagged["flags"]["flagged"] = json!(true);
        let mut no_tags = post(5, "e", &["landscape"]);
        no_tags.as_object_mut().expect("object").remove("tags");
        let mut empty_tags = post(6, "e", &["landscape"]);
        empty_tags["tags"] = json!([]);
        let mut bad_tags = post(7, "e", &["landscape"]);
        bad_tags["tags"] = json!({"general": ["landscape"]});
        let mut non_string_tag = post(8, "e", &["landscape"]);
        non_string_tag["tags"] = json!(["landscape", 42]);
        let mut no_files = post(9, "e", &["landscape"]);
        no_files.as_object_mut().expect("object").remove("files");
        let mut zero_width = post(10, "e", &["landscape"]);
        zero_width["files"]["original"]["width"] = json!(0);
        let mut missing_height = post(11, "e", &["landscape"]);
        missing_height["files"]["original"]
            .as_object_mut()
            .expect("object")
            .remove("height");
        let mut gif = post(12, "e", &["landscape"]);
        gif["files"]["original"]["url"] = json!("https://static1.e621.net/data/ab/cd/12.gif");
        let mut no_thumb = post(13, "e", &["landscape"]);
        no_thumb["files"]["preview"] = json!({});
        no_thumb["files"]["sample"] = json!({});
        let missing_id = json!({ "rating": "e", "tags": ["landscape"] });
        let zero_id = json!({ "id": 0, "rating": "e", "tags": ["landscape"] });

        let mut ok = post(100, "e", &["landscape"]);
        ok["uploader_name"] = json!("artist");
        let body = json!([
            post(1, "s", &["landscape"]),
            post(14, "q", &["landscape"]),
            deleted,
            pending,
            flagged,
            no_tags,
            empty_tags,
            bad_tags,
            non_string_tag,
            no_files,
            zero_width,
            missing_height,
            gif,
            no_thumb,
            missing_id,
            zero_id,
            ok
        ]);
        let server = serve(body).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should not fail");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "100");
    }

    #[tokio::test]
    async fn rejects_non_https_urls() {
        for target in ["original", "thumb"] {
            let mut bad = post(1, "e", &["landscape"]);
            if target == "original" {
                bad["files"]["original"]["url"] =
                    json!("http://static1.e621.net/data/ab/cd/1.jpg");
            } else {
                bad["files"]["preview"]["jpg"] =
                    json!("http://static1.e621.net/data/preview/ab/cd/1.jpg");
                bad["files"]["preview"]["webp"] = json!(null);
                bad["files"]["sample"] = json!({});
            }
            let server = serve(json!([bad])).await;
            let provider = E621Provider::with_base_url(server.uri());
            let page = provider.search(&query("landscape")).await.expect("search should succeed");
            assert!(page.items.is_empty(), "target {target} should be dropped");
        }

        let mut fallback = post(2, "e", &["landscape"]);
        fallback["files"]["preview"]["jpg"] =
            json!("http://static1.e621.net/data/preview/ab/cd/2.jpg");
        let server = serve(json!([fallback])).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].thumb_url, "https://static1.e621.net/data/preview/ab/cd/2.webp");
    }

    #[tokio::test]
    async fn rejects_untrusted_hosts_and_whitespace() {
        let bad_urls = [
            "https://evil.example/data/ab/cd/1.jpg",
            "https://static1.e621.net.evil.example/data/ab/cd/1.jpg",
            "https://evil-static1.e621.net/data/ab/cd/1.jpg",
            "https://static1.e621.net@evil.example/data/ab/cd/1.jpg",
            "https://e621.net/data/ab/cd/1.jpg",
            " https://static1.e621.net/data/ab/cd/1.jpg",
            "https://static1.e621.net/data/ab/cd/1.jpg ",
            "https://static1.e621.net/data/ab/cd/1 .jpg",
        ];
        for bad_url in bad_urls {
            let mut bad_full = post(1, "e", &["landscape"]);
            bad_full["files"]["original"]["url"] = json!(bad_url);
            let mut bad_thumb = post(2, "e", &["landscape"]);
            bad_thumb["files"]["preview"]["jpg"] = json!(bad_url);
            bad_thumb["files"]["preview"]["webp"] = json!(null);
            bad_thumb["files"]["sample"] = json!({});
            let server = serve(json!([bad_full, bad_thumb])).await;
            let provider = E621Provider::with_base_url(server.uri());
            let page = provider.search(&query("landscape")).await.expect("search should succeed");
            assert!(page.items.is_empty(), "URL should be rejected: {bad_url}");
        }

        // Untrusted preview falls through to a trusted sample.
        let mut fallback = post(3, "e", &["landscape"]);
        fallback["files"]["preview"]["jpg"] = json!("https://evil.example/preview/3.jpg");
        fallback["files"]["preview"]["webp"] = json!("https://static1.e621.net.evil.example/3.webp");
        let server = serve(json!([fallback])).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].thumb_url, "https://static1.e621.net/data/sample/ab/cd/3.jpg");
    }

    #[tokio::test]
    async fn has_more_uses_raw_length_not_post_filter_count() {
        let mut posts: Vec<Value> = (1..=23).map(|id| post(id, "e", &["landscape"])).collect();
        posts.push(post(24, "s", &["landscape"]));
        let server = serve(Value::Array(posts.clone())).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 23);
        assert!(page.has_more);

        posts.pop();
        let server = serve(Value::Array(posts)).await;
        let provider = E621Provider::with_base_url(server.uri());
        let page = provider.search(&query("landscape")).await.expect("search should succeed");
        assert!(!page.has_more);
    }

    #[tokio::test]
    async fn page_beyond_max_returns_empty_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let q = SearchQuery {
            page: 751,
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert_eq!(page.page, 751);
        assert!(!page.has_more);
        assert!(page.total.is_none());
        server.verify().await;
    }

    #[tokio::test]
    async fn maps_errors_and_malformed_json() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let err = provider.search(&query("x")).await.unwrap_err();
        assert_eq!(err, "e621 is rate-limiting requests. Wait a minute and try again.");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let err = provider.search(&query("x")).await.unwrap_err();
        assert_eq!(err, "e621 is rate-limiting requests. Wait a minute and try again.");

        for status in [400u16, 422] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/posts.json"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let provider = E621Provider::with_base_url(server.uri());
            let err = provider.search(&query("x")).await.unwrap_err();
            assert_eq!(
                err, "e621 rejected the search query. Try fewer or simpler tags.",
                "status {status}"
            );
        }

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let err = provider.search(&query("x")).await.unwrap_err();
        assert_eq!(err, "e621 is temporarily unavailable. Try again later.");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{not json"))
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let err = provider.search(&query("x")).await.unwrap_err();
        assert!(err.contains("invalid data"), "got: {err}");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/posts.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{\"posts\":[]}"))
            .mount(&server)
            .await;
        let provider = E621Provider::with_base_url(server.uri());
        let err = provider.search(&query("x")).await.unwrap_err();
        assert!(err.contains("invalid data"), "got: {err}");

        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(std::time::Duration::from_millis(200))
            .build()
            .expect("test client");
        let provider = E621Provider::with_client_and_base_url(client, "http://127.0.0.1:1");
        let err = provider.search(&query("x")).await.unwrap_err();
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
        credentials.set("e621", "alice", "secret").unwrap();
        let provider = E621Provider::with_base_url(server.uri()).with_credentials(credentials);
        provider.search(&query("x")).await.expect("search should succeed");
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
        let provider = E621Provider::with_base_url(server.uri());
        provider.search(&query("x")).await.expect("search should succeed");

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
            credentials.set("e621", "alice", "secret").unwrap();
            let provider = E621Provider::with_base_url(server.uri()).with_credentials(credentials);
            let err = provider.search(&query("x")).await.unwrap_err();
            assert_eq!(err, "e621 rejected the API credentials. Check them in Settings.");
            assert!(!err.contains("secret") && !err.contains("alice"));
        }
    }
}
