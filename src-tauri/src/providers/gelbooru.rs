//! Gelbooru static search provider (explicit/NSFW only; credentials required).

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery, SortOrder};
use crate::providers::{SearchFuture, USER_AGENT};
use serde_json::Value;

/// Default Gelbooru API base.
pub const DEFAULT_BASE_URL: &str = "https://gelbooru.com";

const PAGE_LIMIT: u32 = 24;
const MAX_PAGE: u32 = 800;
const MAX_USER_TAGS: usize = 16;

const ERR_MISSING_CREDENTIALS: &str =
    "Gelbooru needs a User ID and API key. Add them in Settings.";
const ERR_UNREACHABLE: &str =
    "Could not reach Gelbooru. Check your connection and try again.";
const ERR_BAD_CREDENTIALS: &str =
    "Gelbooru rejected the API credentials. Check your User ID and API key in Settings.";
const ERR_RATE_LIMIT: &str =
    "Gelbooru is rate-limiting requests. Wait a minute and try again.";
const ERR_BAD_QUERY: &str =
    "Gelbooru rejected the search query. Try fewer or simpler tags.";
const ERR_UNAVAILABLE: &str = "Gelbooru is temporarily unavailable. Try again later.";
const ERR_INVALID_DATA: &str = "Gelbooru returned invalid data.";

/// Gelbooru search adapter.
pub struct GelbooruProvider {
    client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

impl GelbooruProvider {
    pub fn new(credentials: Credentials) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("could not build Gelbooru client");
        Self::with_client_and_base_url(client, DEFAULT_BASE_URL, credentials)
    }

    /// Test constructor: allows a local `wiremock` server and plain HTTP.
    pub fn with_base_url(base_url: impl Into<String>, credentials: Credentials) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("could not build Gelbooru test client");
        Self::with_client_and_base_url(client, base_url, credentials)
    }

    /// Constructor with an explicit client (used for timeout/error tests and production).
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
}

impl crate::providers::Provider for GelbooruProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "gelbooru".to_string(),
            name: "Gelbooru".to_string(),
            static_only: true,
            filters: vec!["nsfw".into(), "minWidth".into(), "sort".into()],
            requires_credentials: true,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

fn build_tags(query: &SearchQuery) -> String {
    let mut tags: Vec<String> = vec!["rating:explicit".to_string()];
    match query.sort {
        SortOrder::Latest => tags.push("sort:id:desc".to_string()),
        SortOrder::Popular | SortOrder::Relevance => tags.push("sort:score:desc".to_string()),
    }
    tags.extend(
        crate::providers::safety::SAFETY_NEGATIVE_TAGS
            .iter()
            .map(|tag| (*tag).to_string()),
    );
    let mut user_tags = 0usize;
    for token in query.text.split_whitespace() {
        // Ignore user-supplied metatags so rating and sort stay under our control.
        if token.contains(':') {
            continue;
        }
        if user_tags >= MAX_USER_TAGS {
            break;
        }
        tags.push(token.to_string());
        user_tags += 1;
    }
    tags.join(" ")
}

/// Validate an HTTPS image URL on an allowlisted host and return the trimmed
/// raw URL plus its normalized format (taken from the filename extension).
fn validate_image_url(value: &Value) -> Option<(&str, &'static str)> {
    let trimmed = value.as_str()?.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    // Reject any userinfo, including an empty `@` that URL normalization drops.
    let raw_authority = trimmed
        .split_once("://")
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next());
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || raw_authority.is_some_and(|authority| authority.contains('@'))
    {
        return None;
    }
    let host = parsed.host_str()?;
    let allowed = crate::providers::allowed_download_hosts("gelbooru")?;
    if !allowed
        .iter()
        .any(|allowed_host| allowed_host.eq_ignore_ascii_case(host))
    {
        return None;
    }
    let file = parsed.path().rsplit('/').next()?;
    let (stem, ext) = file.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    let format = match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        "png" => "png",
        "webp" => "webp",
        _ => return None,
    };
    Some((trimmed, format))
}

fn parse_positive_u64(value: &Value) -> Option<u64> {
    let parsed = match value {
        Value::Number(number) => number.as_u64()?,
        Value::String(text) => text.trim().parse::<u64>().ok()?,
        _ => return None,
    };
    if parsed == 0 {
        None
    } else {
        Some(parsed)
    }
}

fn parse_positive_u32(value: &Value) -> Option<u32> {
    let parsed = match value {
        Value::Number(number) => number.as_u64().and_then(|v| u32::try_from(v).ok())?,
        Value::String(text) => text.trim().parse::<u32>().ok()?,
        _ => return None,
    };
    if parsed == 0 {
        None
    } else {
        Some(parsed)
    }
}

fn parse_optional_u64(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn map_post(post: &Value, min_width: Option<u32>) -> Option<RemoteWallpaper> {
    let rating = post.get("rating")?.as_str()?;
    if rating != "explicit" {
        return None;
    }
    let id = parse_positive_u64(post.get("id")?)?;
    let tags = post.get("tags")?.as_str()?;
    if !crate::providers::safety::tag_string_is_safe(tags) {
        return None;
    }
    let width = parse_positive_u32(post.get("width")?)?;
    let height = parse_positive_u32(post.get("height")?)?;
    if let Some(min) = min_width {
        if width < min {
            return None;
        }
    }
    let (full_url, format) = validate_image_url(post.get("file_url")?)?;
    let (thumb_url, _) = validate_image_url(post.get("preview_url")?)?;
    let file_size = parse_optional_u64(post.get("file_size"));
    let author = post
        .get("owner")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    Some(RemoteWallpaper {
        provider: "gelbooru".to_string(),
        remote_id: id.to_string(),
        title: format!("Gelbooru {id}"),
        thumb_url: thumb_url.to_string(),
        full_url: full_url.to_string(),
        width: Some(width),
        height: Some(height),
        file_size,
        format: format.to_string(),
        source_url: format!("https://gelbooru.com/index.php?page=post&s=view&id={id}"),
        author,
        license: None,
        license_url: None,
        credit_text: None,
    })
}

impl GelbooruProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        if query.page > MAX_PAGE {
            return Ok(SearchPage {
                items: Vec::new(),
                page: query.page,
                has_more: false,
                total: None,
            });
        }
        let credential = self
            .credentials
            .get("gelbooru")
            .ok_or_else(|| ERR_MISSING_CREDENTIALS.to_string())?;
        let api_page = query.page.max(1);
        let params: Vec<(&str, String)> = vec![
            ("page", "dapi".to_string()),
            ("s", "post".to_string()),
            ("q", "index".to_string()),
            ("json", "1".to_string()),
            ("tags", build_tags(query)),
            ("limit", PAGE_LIMIT.to_string()),
            ("pid", (api_page - 1).to_string()),
            ("api_key", credential.secret),
            ("user_id", credential.identifier),
        ];

        let response = self
            .client
            .get(format!("{}/index.php", self.base_url))
            .query(&params)
            .send()
            .await
            .map_err(|_| ERR_UNREACHABLE.to_string())?;
        let status = response.status().as_u16();
        if matches!(status, 401 | 403) {
            return Err(ERR_BAD_CREDENTIALS.to_string());
        }
        if status == 429 {
            return Err(ERR_RATE_LIMIT.to_string());
        }
        if matches!(status, 400 | 422) {
            return Err(ERR_BAD_QUERY.to_string());
        }
        if !response.status().is_success() {
            return Err(ERR_UNAVAILABLE.to_string());
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|_| ERR_UNREACHABLE.to_string())?;
        let body: Value =
            serde_json::from_slice(&bytes).map_err(|_| ERR_INVALID_DATA.to_string())?;

        let object = body
            .as_object()
            .ok_or_else(|| ERR_INVALID_DATA.to_string())?;
        let count_value = object
            .get("@attributes")
            .and_then(|attributes| attributes.get("count"));
        let total = count_value
            .and_then(Value::as_u64)
            .and_then(|count| u32::try_from(count).ok());
        let raw_posts: &[Value] = match object.get("post") {
            Some(Value::Array(posts)) => posts.as_slice(),
            Some(Value::Null) | None => {
                if count_value.and_then(Value::as_u64) == Some(0) {
                    &[]
                } else {
                    return Err(ERR_INVALID_DATA.to_string());
                }
            }
            Some(_) => return Err(ERR_INVALID_DATA.to_string()),
        };

        let raw_len = raw_posts.len();
        let items: Vec<RemoteWallpaper> = raw_posts
            .iter()
            .filter_map(|entry| map_post(entry, query.min_width))
            .collect();
        let has_more = match total {
            Some(total) => {
                u64::from(api_page - 1) * u64::from(PAGE_LIMIT) + (raw_len as u64)
                    < u64::from(total)
            }
            None => raw_len == PAGE_LIMIT as usize,
        };
        Ok(SearchPage {
            items,
            page: query.page,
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
    use crate::providers::safety::SAFETY_NEGATIVE_TAGS;
    use serde_json::{Value, json};
    use std::time::Duration;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const USER_ID: &str = "12345";
    const SECRET: &str = "secret-key";
    const SAFETY_SUFFIX: &str = concat!(
        "-loli -shota -child -young -cub -underage -toddler -infant ",
        "-lolicon -shotacon -minor -kid -baby -schoolgirl -schoolboy ",
        "-little_girl -little_boy -aged_down -age_regression"
    );

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_string(),
            page: 1,
            min_width: None,
            aspect: AspectFilter::Any,
            sort: SortOrder::Relevance,
        }
    }

    fn creds() -> Credentials {
        let credentials = Credentials::in_memory();
        credentials.set("gelbooru", USER_ID, SECRET).unwrap();
        credentials
    }

    fn post(id: u64) -> Value {
        json!({
            "id": id,
            "rating": "explicit",
            "tags": "landscape scenic sky",
            "width": 3840,
            "height": 2160,
            "file_url": format!("https://img.gelbooru.com/images/ab/cd/abcd{id}.jpg"),
            "preview_url": format!("https://img.gelbooru.com/thumbnails/ab/cd/thumbnail_abcd{id}.jpg"),
            "file_size": 1_234_567,
            "owner": "some_artist",
            "source": "https://example.invalid/ignored-source"
        })
    }

    fn without(mut post: Value, key: &str) -> Value {
        post.as_object_mut().expect("object").remove(key);
        post
    }

    fn gelbooru_body(posts: Vec<Value>) -> Value {
        let count = posts.len();
        json!({
            "@attributes": { "count": count },
            "post": posts
        })
    }

    async fn serve(body: Value) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/index.php"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        server
    }

    fn provider_for(server: &MockServer) -> GelbooruProvider {
        GelbooruProvider::with_base_url(server.uri(), creds())
    }

    async fn search_counted(posts: Vec<Value>, count: Value, page: u32) -> SearchPage {
        let body = json!({
            "@attributes": { "count": count },
            "post": posts
        });
        let server = serve(body).await;
        let provider = provider_for(&server);
        let q = SearchQuery {
            page,
            ..query("landscape")
        };
        provider.search(&q).await.expect("search should succeed")
    }

    #[test]
    fn info_matches_contract() {
        let provider = GelbooruProvider::with_base_url("http://127.0.0.1:1", creds());
        let info = provider.info();
        assert_eq!(info.id, "gelbooru");
        assert_eq!(info.name, "Gelbooru");
        assert!(info.static_only);
        assert_eq!(info.filters, vec!["nsfw", "minWidth", "sort"]);
        assert!(!info.filters.contains(&"aspect".to_string()));
    }

    #[tokio::test]
    async fn missing_credentials_returns_settings_error_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = GelbooruProvider::with_base_url(server.uri(), Credentials::in_memory());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(err, ERR_MISSING_CREDENTIALS);
        assert!(err.contains("Settings"));
        server.verify().await;
        assert!(server.received_requests().await.expect("requests").is_empty());
    }

    #[tokio::test]
    async fn sends_expected_query_parameters_on_page_two() {
        let server = MockServer::start().await;
        let expected_tags = format!(
            "rating:explicit sort:score:desc {SAFETY_SUFFIX} landscape nature sky"
        );
        Mock::given(method("GET"))
            .and(path("/index.php"))
            .and(query_param("page", "dapi"))
            .and(query_param("s", "post"))
            .and(query_param("q", "index"))
            .and(query_param("json", "1"))
            .and(query_param("tags", expected_tags.as_str()))
            .and(query_param("limit", "24"))
            .and(query_param("pid", "1"))
            .and(query_param("api_key", SECRET))
            .and(query_param("user_id", USER_ID))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(r#"{"@attributes":{"count":0},"post":[]}"#),
            )
            .expect(1)
            .mount(&server)
            .await;
        let provider = provider_for(&server);
        let q = SearchQuery {
            page: 2,
            sort: SortOrder::Popular,
            ..query("  landscape   rating:s   nature   sort:id:asc   width:>100   sky  ")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.page, 2);
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        assert_eq!(page.total, Some(0));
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

        let query_pairs: std::collections::HashMap<String, String> = requests[0]
            .url
            .query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        assert_eq!(query_pairs.len(), 9);
        assert_eq!(
            query_pairs.get("tags").map(|value| value.as_str()),
            Some(expected_tags.as_str())
        );
        assert_eq!(
            query_pairs.get("pid").map(|value| value.as_str()),
            Some("1")
        );
        assert_eq!(
            query_pairs.get("api_key").map(|value| value.as_str()),
            Some(SECRET)
        );
        assert_eq!(
            query_pairs.get("user_id").map(|value| value.as_str()),
            Some(USER_ID)
        );
    }

    #[test]
    fn build_tags_maps_sort_and_caps_user_tags() {
        assert_eq!(SAFETY_NEGATIVE_TAGS.len(), 19);
        for (sort, sort_tag) in [
            (SortOrder::Latest, "sort:id:desc"),
            (SortOrder::Popular, "sort:score:desc"),
            (SortOrder::Relevance, "sort:score:desc"),
        ] {
            let q = SearchQuery {
                sort,
                ..query("  nature  rating:s  ")
            };
            assert_eq!(
                build_tags(&q),
                format!("rating:explicit {sort_tag} {SAFETY_SUFFIX} nature")
            );
        }

        let many = (0..100)
            .map(|i| format!("tag{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let q = SearchQuery {
            text: format!("rating:s sort:id:asc width:>100 {many}"),
            sort: SortOrder::Popular,
            ..query("")
        };
        let tags = build_tags(&q);
        let tokens: Vec<&str> = tags.split_whitespace().collect();
        assert_eq!(tokens.len(), 2 + 19 + MAX_USER_TAGS);
        assert_eq!(tokens[0], "rating:explicit");
        assert_eq!(tokens[1], "sort:score:desc");
        for negative in SAFETY_NEGATIVE_TAGS {
            assert!(tokens.contains(negative), "missing {negative}");
        }
        assert_eq!(tokens[2 + 19], "tag0");
        assert_eq!(tokens[2 + 19 + MAX_USER_TAGS - 1], "tag15");
        assert!(!tokens.contains(&"tag16"));
        assert!(!tokens.contains(&"rating:s"));
        assert!(!tokens.contains(&"sort:id:asc"));
        assert!(!tokens.contains(&"width:>100"));
    }

    #[tokio::test]
    async fn request_uses_latest_sort_and_empty_text_adds_no_user_tags() {
        let server = MockServer::start().await;
        let expected_tags = format!("rating:explicit sort:id:desc {SAFETY_SUFFIX}");
        Mock::given(method("GET"))
            .and(path("/index.php"))
            .and(query_param("tags", expected_tags.as_str()))
            .and(query_param("pid", "0"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(r#"{"@attributes":{"count":0}}"#),
            )
            .expect(1)
            .mount(&server)
            .await;
        let provider = provider_for(&server);
        let q = SearchQuery {
            sort: SortOrder::Latest,
            ..query("   ")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert_eq!(page.total, Some(0));
        assert!(!page.has_more);
        server.verify().await;
    }

    #[tokio::test]
    async fn maps_valid_post_fields() {
        let server = serve(gelbooru_body(vec![post(123)])).await;
        let provider = provider_for(&server);
        let q = SearchQuery {
            min_width: Some(1920),
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.page, 1);
        assert!(!page.has_more);
        assert_eq!(page.total, Some(1));
        assert_eq!(page.items.len(), 1);

        let item = &page.items[0];
        assert_eq!(item.provider, "gelbooru");
        assert_eq!(item.remote_id, "123");
        assert_eq!(item.title, "Gelbooru 123");
        assert_eq!(
            item.thumb_url,
            "https://img.gelbooru.com/thumbnails/ab/cd/thumbnail_abcd123.jpg"
        );
        assert_eq!(
            item.full_url,
            "https://img.gelbooru.com/images/ab/cd/abcd123.jpg"
        );
        assert_eq!(item.width, Some(3840));
        assert_eq!(item.height, Some(2160));
        assert_eq!(item.file_size, Some(1_234_567));
        assert_eq!(item.format, "jpg");
        assert_eq!(
            item.source_url,
            "https://gelbooru.com/index.php?page=post&s=view&id=123"
        );
        assert_eq!(item.author.as_deref(), Some("some_artist"));
        assert!(item.license.is_none());
        assert!(item.license_url.is_none());
        assert!(item.credit_text.is_none());
    }

    #[tokio::test]
    async fn accepts_numeric_string_fields_trimmed_urls_and_optional_values() {
        let mut stringly = post(0);
        stringly["id"] = json!(" 777 ");
        stringly["width"] = json!(" 1920 ");
        stringly["height"] = json!(" 1080 ");
        stringly["file_size"] = json!(" 987654 ");
        stringly["owner"] = json!("  some artist  ");
        stringly["file_url"] = json!("  https://img1.gelbooru.com/images/77/full.PNG?token=1  ");
        stringly["preview_url"] =
            json!("  https://img2.gelbooru.com/thumbnails/77/thumb.JPEG?x=2  ");

        let minimal = without(without(post(888), "file_size"), "owner");

        let mut blank = post(889);
        blank["file_size"] = json!("not-a-number");
        blank["owner"] = json!("   ");

        let server = serve(gelbooru_body(vec![stringly, minimal, blank])).await;
        let provider = provider_for(&server);
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 3);
        assert_eq!(page.total, Some(3));

        let first = &page.items[0];
        assert_eq!(first.remote_id, "777");
        assert_eq!(first.title, "Gelbooru 777");
        assert_eq!(first.width, Some(1920));
        assert_eq!(first.height, Some(1080));
        assert_eq!(first.file_size, Some(987654));
        assert_eq!(first.author.as_deref(), Some("some artist"));
        assert_eq!(
            first.full_url,
            "https://img1.gelbooru.com/images/77/full.PNG?token=1"
        );
        assert_eq!(
            first.thumb_url,
            "https://img2.gelbooru.com/thumbnails/77/thumb.JPEG?x=2"
        );
        assert_eq!(first.format, "png");
        assert_eq!(
            first.source_url,
            "https://gelbooru.com/index.php?page=post&s=view&id=777"
        );

        assert_eq!(page.items[1].remote_id, "888");
        assert!(page.items[1].file_size.is_none());
        assert!(page.items[1].author.is_none());

        assert_eq!(page.items[2].remote_id, "889");
        assert!(page.items[2].file_size.is_none());
        assert!(page.items[2].author.is_none());
    }

    #[tokio::test]
    async fn accepts_allowed_hosts_and_image_formats() {
        let hosts = [
            "img.gelbooru.com",
            "img1.gelbooru.com",
            "img2.gelbooru.com",
            "img3.gelbooru.com",
            "img4.gelbooru.com",
            "IMG2.GELBOORU.COM",
        ];
        let extensions = [
            ("jpg", "jpg"),
            ("jpeg", "jpg"),
            ("JPG", "jpg"),
            ("JPEG", "jpg"),
            ("png", "png"),
            ("PNG", "png"),
            ("webp", "webp"),
            ("WEBP", "webp"),
        ];
        let mut posts = Vec::new();
        let mut expected_formats = Vec::new();
        let mut next_id = 1u64;
        for host in hosts {
            for (ext, expected_format) in extensions {
                let mut candidate = post(next_id);
                candidate["file_url"] =
                    json!(format!("https://{host}/images/ab/cd/{next_id}.{ext}"));
                candidate["preview_url"] =
                    json!(format!("https://{host}/thumbnails/ab/cd/{next_id}.{ext}"));
                posts.push(candidate);
                expected_formats.push(expected_format);
                next_id += 1;
            }
        }
        let total = posts.len();
        let server = serve(gelbooru_body(posts)).await;
        let provider = provider_for(&server);
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), total);
        assert_eq!(page.total, Some(total as u32));

        let mut index = 0usize;
        for host in hosts {
            for (ext, _) in extensions {
                let id = index as u64 + 1;
                let item = &page.items[index];
                assert_eq!(item.remote_id, id.to_string());
                assert_eq!(
                    item.full_url,
                    format!("https://{host}/images/ab/cd/{id}.{ext}")
                );
                assert_eq!(
                    item.thumb_url,
                    format!("https://{host}/thumbnails/ab/cd/{id}.{ext}")
                );
                assert_eq!(item.format, expected_formats[index], "host {host} ext {ext}");
                index += 1;
            }
        }
    }

    #[tokio::test]
    async fn drops_non_explicit_or_missing_ratings() {
        let mut items = Vec::new();
        for (offset, rating) in [
            "safe",
            "questionable",
            "general",
            "s",
            "e",
            "Explicit",
            "EXPLICIT",
            "explicit ",
            "",
        ]
        .into_iter()
        .enumerate()
        {
            let mut candidate = post(10 + offset as u64);
            candidate["rating"] = json!(rating);
            items.push(candidate);
        }
        for (offset, rating) in [json!(null), json!(1), json!(true), json!(["explicit"])]
            .into_iter()
            .enumerate()
        {
            let mut candidate = post(30 + offset as u64);
            candidate["rating"] = rating;
            items.push(candidate);
        }
        items.push(without(post(40), "rating"));
        items.push(post(1));

        let server = serve(gelbooru_body(items)).await;
        let provider = provider_for(&server);
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1");
    }

    #[tokio::test]
    async fn drops_missing_non_string_empty_and_unsafe_tags() {
        let mut items = vec![without(post(2), "tags")];
        for (offset, bad_tags) in [
            json!(null),
            json!(""),
            json!("   \t\n"),
            json!(123),
            json!(["landscape"]),
            json!({"general": "landscape"}),
            json!(true),
        ]
        .into_iter()
        .enumerate()
        {
            let mut candidate = post(10 + offset as u64);
            candidate["tags"] = bad_tags;
            items.push(candidate);
        }
        for (offset, tags) in [
            "landscape loli",
            "young_girl",
            "little_girl",
            "blonde_little_girl",
            "schoolgirl",
            "1girl little_boy",
            "underage",
            "landscape lolicon",
            "LOLI",
            "some_aged_down_thing",
            "character:loli",
            "foo:loli_porn",
            "little-girl",
            "child",
            "shota",
            "cub",
            "toddler",
            "infant",
            "shotacon",
            "minor",
            "kid",
            "baby",
            "schoolboy",
            "aged_down",
            "age_regression",
            "very_little_girl",
        ]
        .into_iter()
        .enumerate()
        {
            let mut candidate = post(30 + offset as u64);
            candidate["tags"] = json!(tags);
            items.push(candidate);
        }
        items.push(post(1));

        let server = serve(gelbooru_body(items)).await;
        let provider = provider_for(&server);
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1");
    }

    #[tokio::test]
    async fn drops_invalid_ids() {
        let mut items = Vec::new();
        for (offset, bad_id) in [
            json!(0),
            json!(-7),
            json!(1.5),
            json!("0"),
            json!("-7"),
            json!("-7.0"),
            json!("1.5"),
            json!("abc"),
            json!("12abc"),
            json!(""),
            json!("   "),
            json!(null),
            json!(true),
            json!([]),
            json!({}),
        ]
        .into_iter()
        .enumerate()
        {
            let mut candidate = post(10 + offset as u64);
            candidate["id"] = bad_id;
            items.push(candidate);
        }
        items.push(without(post(40), "id"));
        items.push(post(1));

        let server = serve(gelbooru_body(items)).await;
        let provider = provider_for(&server);
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1");
    }

    #[tokio::test]
    async fn drops_invalid_image_urls_and_non_image_files() {
        let mut items: Vec<Value> = vec![
            without(post(2), "file_url"),
            without(post(3), "preview_url"),
        ];
        let bad_file_urls = [
            "",
            "   ",
            "not a url",
            "not-a-url",
            "https://img.gelbooru.com/images/1/a b.jpg",
            "https://img.gelbooru.com/images/1/a.jpg extra",
            "http://img.gelbooru.com/images/1/a.jpg",
            "https://img.gelbooru.com/images/1/a.gif",
            "https://img.gelbooru.com/images/1/a.mp4",
            "https://img.gelbooru.com/images/1/a.webm",
            "https://img.gelbooru.com/images/1/a.bmp",
            "https://img.gelbooru.com/images/1/a",
            "https://img.gelbooru.com/images/1/a.jpg/",
            "https://img.gelbooru.com/images/1/.jpg",
            "https://img.gelbooru.com/images/1/file.gif?name=a.jpg",
            "https://evil.example/images/1/a.jpg",
            "https://img.gelbooru.com.evil.example/images/1/a.jpg",
            "https://img5.gelbooru.com/images/1/a.jpg",
            "https://img.gelbooru.com@evil.example/images/1/a.jpg",
            "https://user:pass@img.gelbooru.com/images/1/a.jpg",
            "https://@img.gelbooru.com/images/1/a.jpg",
            "https://img.gelbooru.com:bad/images/1/a.jpg",
            "ftp://img.gelbooru.com/images/1/a.jpg",
            "//img.gelbooru.com/images/1/a.jpg",
        ];
        let mut next_id = 10u64;
        for bad_url in bad_file_urls {
            let mut candidate = post(next_id);
            candidate["file_url"] = json!(bad_url);
            items.push(candidate);
            next_id += 1;
        }
        for bad_url in [
            "",
            "   ",
            "http://img.gelbooru.com/thumbnails/1/t.jpg",
            "https://evil.example/thumbnails/1/t.jpg",
            "https://img.gelbooru.com.evil.example/thumbnails/1/t.jpg",
            "https://img5.gelbooru.com/thumbnails/1/t.jpg",
            "https://img.gelbooru.com@evil.example/thumbnails/1/t.jpg",
            "https://@img.gelbooru.com/thumbnails/1/t.jpg",
            "https://img.gelbooru.com/thumbnails/1/t.gif",
            "https://img.gelbooru.com/thumbnails/1/t.mp4",
            "https://img.gelbooru.com/thumbnails/1/t",
            "https://img.gelbooru.com/thumbnails/1/t.jpg data",
        ] {
            let mut candidate = post(next_id);
            candidate["preview_url"] = json!(bad_url);
            items.push(candidate);
            next_id += 1;
        }
        for (offset, bad_value) in [
            json!(null),
            json!(123),
            json!(true),
            json!(["https://img.gelbooru.com/images/1/a.jpg"]),
        ]
        .into_iter()
        .enumerate()
        {
            let mut full = post(100 + offset as u64);
            full["file_url"] = bad_value.clone();
            items.push(full);

            let mut preview = post(120 + offset as u64);
            preview["preview_url"] = bad_value;
            items.push(preview);
        }
        items.push(post(1));

        let server = serve(gelbooru_body(items)).await;
        let provider = provider_for(&server);
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1");
    }

    #[tokio::test]
    async fn drops_invalid_dimensions_and_widths_below_min_width() {
        let mut items = Vec::new();
        for (offset, (field, bad_value)) in [
            ("width", json!(0)),
            ("width", json!("0")),
            ("width", json!(-10)),
            ("width", json!(-10.5)),
            ("width", json!(1.5)),
            ("width", json!("abc")),
            ("width", json!("")),
            ("width", json!(null)),
            ("width", json!(true)),
            ("width", json!(4_294_967_296u64)),
            ("width", json!("4294967296")),
            ("width", json!(1280)),
            ("width", json!("1919")),
            ("height", json!(0)),
            ("height", json!("0")),
            ("height", json!(-1)),
            ("height", json!(1.5)),
            ("height", json!("abc")),
            ("height", json!(null)),
            ("height", json!(true)),
            ("height", json!(4_294_967_296u64)),
            ("height", json!("4294967296")),
        ]
        .into_iter()
        .enumerate()
        {
            let mut candidate = post(10 + offset as u64);
            candidate[field] = bad_value;
            items.push(candidate);
        }
        items.push(without(post(60), "width"));
        items.push(without(post(61), "height"));
        let mut valid = post(1);
        valid["width"] = json!(1920);
        items.push(valid);

        let server = serve(gelbooru_body(items)).await;
        let provider = provider_for(&server);
        let q = SearchQuery {
            min_width: Some(1920),
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1");
        assert_eq!(page.items[0].width, Some(1920));
        assert_eq!(page.items[0].height, Some(2160));
    }

    #[tokio::test]
    async fn pagination_uses_total_count_and_raw_length() {
        let page = search_counted((1u64..=24).map(post).collect(), json!(100), 1).await;
        assert_eq!(page.items.len(), 24);
        assert_eq!(page.page, 1);
        assert_eq!(page.total, Some(100));
        assert!(page.has_more);

        let page = search_counted((1u64..=23).map(post).collect(), json!(100), 1).await;
        assert_eq!(page.items.len(), 23);
        assert!(page.has_more, "total says more even with fewer than 24 raw posts");

        let page = search_counted((1u64..=24).map(post).collect(), json!(48), 2).await;
        assert_eq!(page.page, 2);
        assert_eq!(page.total, Some(48));
        assert!(!page.has_more);

        let page = search_counted((1u64..=24).map(post).collect(), json!(72), 2).await;
        assert_eq!(page.total, Some(72));
        assert!(page.has_more);

        let page = search_counted((1u64..=24).map(post).collect(), json!(24), 1).await;
        assert_eq!(page.total, Some(24));
        assert!(!page.has_more);

        let page = search_counted((1u64..=23).map(post).collect(), json!(24), 1).await;
        assert!(
            page.has_more,
            "total says one more post exists beyond the 23 raw posts"
        );

        let page = search_counted((1u64..=23).map(post).collect(), json!(23), 1).await;
        assert_eq!(page.total, Some(23));
        assert!(!page.has_more);

        // Counts beyond u32 are omitted, so pagination falls back to the raw length.
        let page = search_counted((1u64..=24).map(post).collect(), json!(u64::MAX), 1).await;
        assert_eq!(page.total, None);
        assert!(page.has_more);

        let page = search_counted((1u64..=23).map(post).collect(), json!(u64::MAX), 1).await;
        assert_eq!(page.total, None);
        assert!(!page.has_more);

        // Non-numeric counts are treated as missing totals.
        let page = search_counted((1u64..=24).map(post).collect(), json!("100"), 1).await;
        assert_eq!(page.total, None);
        assert!(page.has_more);

        let posts: Vec<Value> = (1u64..=24).map(post).collect();
        let server = serve(json!({ "post": posts })).await;
        let provider = provider_for(&server);
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 24);
        assert_eq!(page.total, None);
        assert!(page.has_more);

        // Filtered posts lower items but not has_more; raw length drives the fallback.
        let mut raw: Vec<Value> = (1u64..=24).map(post).collect();
        raw[3]["rating"] = json!("safe");
        let page = search_counted(raw, json!(24), 1).await;
        assert_eq!(page.items.len(), 23);
        assert_eq!(page.total, Some(24));
        assert!(!page.has_more);
    }

    #[tokio::test]
    async fn page_above_max_returns_empty_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = provider_for(&server);
        let q = SearchQuery {
            page: 801,
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert_eq!(page.page, 801);
        assert!(!page.has_more);
        assert!(page.total.is_none());
        server.verify().await;
        assert!(server.received_requests().await.expect("requests").is_empty());
    }

    #[tokio::test]
    async fn accepts_empty_result_forms() {
        let cases: [(&str, Option<u32>, bool); 4] = [
            (r#"{"@attributes":{"count":0}}"#, Some(0), false),
            (r#"{"@attributes":{"count":0},"post":[]}"#, Some(0), false),
            (r#"{"@attributes":{"count":0},"post":null}"#, Some(0), false),
            (r#"{"post":[]}"#, None, false),
        ];
        for (body, total, has_more) in cases {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/index.php"))
                .respond_with(ResponseTemplate::new(200).set_body_string(body))
                .expect(1)
                .mount(&server)
                .await;
            let provider = provider_for(&server);
            let page = provider
                .search(&query("landscape"))
                .await
                .expect("empty result should succeed");
            assert!(page.items.is_empty(), "body {body}");
            assert_eq!(page.page, 1, "body {body}");
            assert_eq!(page.total, total, "body {body}");
            assert_eq!(page.has_more, has_more, "body {body}");
            server.verify().await;
        }
    }

    #[tokio::test]
    async fn rejects_malformed_or_unexpected_payloads() {
        let cases = [
            // Malformed JSON.
            "not json",
            "{not json",
            "",
            // Non-object JSON.
            "[]",
            "null",
            "123",
            "\"ok\"",
            "true",
            // Objects without a valid post array or zero-count empty form.
            r#"{"error":"x"}"#,
            r#"{}"#,
            r#"{"@attributes":{}}"#,
            r#"{"@attributes":{"count":5}}"#,
            r#"{"@attributes":{"count":5},"post":null}"#,
            r#"{"@attributes":{"count":"0"}}"#,
            r#"{"@attributes":{"count":-1}}"#,
            r#"{"@attributes":{"count":4294967296}}"#,
            r#"{"@attributes":{"count":0},"post":{}}"#,
            r#"{"@attributes":{"count":0},"post":"none"}"#,
            r#"{"@attributes":{"count":0},"post":1}"#,
            r#"{"@attributes":{"count":0},"post":false}"#,
            r#"{"@attributes":{"count":5},"post":{}}"#,
        ];
        for body in cases {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/index.php"))
                .respond_with(ResponseTemplate::new(200).set_body_string(body))
                .expect(1)
                .mount(&server)
                .await;
            let provider = provider_for(&server);
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(err, ERR_INVALID_DATA, "body {body}");
            assert!(
                !err.contains(SECRET) && !err.contains(USER_ID),
                "body {body} leaked credentials: {err}"
            );
            server.verify().await;
        }
    }

    #[tokio::test]
    async fn maps_statuses_to_friendly_errors_without_leaking_credentials() {
        let cases = [
            (401u16, ERR_BAD_CREDENTIALS),
            (403, ERR_BAD_CREDENTIALS),
            (429, ERR_RATE_LIMIT),
            (400, ERR_BAD_QUERY),
            (422, ERR_BAD_QUERY),
            (500, ERR_UNAVAILABLE),
            (503, ERR_UNAVAILABLE),
            (404, ERR_UNAVAILABLE),
        ];
        for (status, expected) in cases {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/index.php"))
                .respond_with(
                    ResponseTemplate::new(status).set_body_string(format!(
                        "echo user {USER_ID} key {SECRET}"
                    )),
                )
                .expect(1)
                .mount(&server)
                .await;
            let provider = provider_for(&server);
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(err, expected, "status {status}");
            assert!(
                !err.contains(SECRET) && !err.contains(USER_ID),
                "error leaked credentials for status {status}: {err}"
            );
            if matches!(status, 401 | 403) {
                assert!(err.contains("Settings"));
                assert!(err.contains("User ID and API key"));
            }
            server.verify().await;
        }
    }

    #[tokio::test]
    async fn redirect_is_not_followed_and_error_does_not_leak_credentials() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/index.php"))
            .respond_with(ResponseTemplate::new(302).insert_header("location", "/redirected"))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/redirected"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(r#"{"@attributes":{"count":0}}"#),
            )
            .expect(0)
            .mount(&server)
            .await;
        let provider = provider_for(&server);
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(err, ERR_UNAVAILABLE);
        assert!(!err.contains(SECRET) && !err.contains(USER_ID));
        server.verify().await;

        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url.path(), "/index.php");
    }

    #[tokio::test]
    async fn timeout_maps_to_friendly_network_error_without_leaking_credentials() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/index.php"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(r#"{"@attributes":{"count":0}}"#)
                    .set_delay(Duration::from_millis(700)),
            )
            .mount(&server)
            .await;
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_millis(120))
            .build()
            .expect("test client");
        let provider = GelbooruProvider::with_client_and_base_url(client, server.uri(), creds());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(err, ERR_UNREACHABLE);
        assert!(!err.contains(SECRET) && !err.contains(USER_ID));
    }
}
