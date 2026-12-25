//! Rule34 static search provider (explicit/NSFW only; credentials required).

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery, SortOrder};
use crate::providers::{SearchFuture, USER_AGENT};
use serde_json::Value;

/// Default Rule34 API base.
pub const DEFAULT_BASE_URL: &str = "https://api.rule34.xxx";

const PAGE_LIMIT: u32 = 24;
const MAX_PAGE: u32 = 1000;
const MAX_USER_TAGS: usize = 16;

/// Rule34 search adapter.
pub struct Rule34Provider {
    client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

impl Rule34Provider {
    pub fn new(credentials: Credentials) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("could not build Rule34 client");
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
            .expect("could not build Rule34 test client");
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

impl crate::providers::Provider for Rule34Provider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "rule34".to_string(),
            name: "Rule34".to_string(),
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
        // Ignore user-supplied metatags so rating/sort stay under our control.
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

/// Validate an HTTPS static image URL on an allowed host, rewrite the CDN alias
/// to the canonical host, and return the normalized URL and format.
fn normalize_image_url(raw: &str) -> Option<(String, &'static str)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let mut url = url::Url::parse(trimmed).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    if host == "api-cdn.rule34.xxx" {
        url.set_host(Some("wimg.rule34.xxx")).ok()?;
    }
    let normalized_host = url.host_str()?.to_ascii_lowercase();
    let allowed = crate::providers::allowed_download_hosts("rule34")?;
    if !allowed
        .iter()
        .any(|host| host.eq_ignore_ascii_case(&normalized_host))
    {
        return None;
    }
    let file = url.path().rsplit('/').next()?;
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
    Some((url.to_string(), format))
}

fn parse_positive_u64(value: &Value) -> Option<u64> {
    let id = match value {
        Value::Number(number) => number.as_u64()?,
        Value::String(text) => text.trim().parse::<u64>().ok()?,
        _ => return None,
    };
    if id == 0 {
        None
    } else {
        Some(id)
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
    if rating != "e" && rating != "explicit" {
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
    let (full_url, format) = normalize_image_url(post.get("file_url")?.as_str()?)?;
    let (thumb_url, _) = normalize_image_url(post.get("preview_url")?.as_str()?)?;
    let file_size = parse_optional_u64(post.get("file_size"));
    let author = post
        .get("owner")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    Some(RemoteWallpaper {
        provider: "rule34".to_string(),
        remote_id: id.to_string(),
        title: format!("Rule34 {id}"),
        thumb_url,
        full_url,
        width: Some(width),
        height: Some(height),
        file_size,
        format: format.to_string(),
        source_url: format!("https://rule34.xxx/index.php?page=post&s=view&id={id}"),
        author,
        license: None,
        license_url: None,
        credit_text: None,
    })
}

impl Rule34Provider {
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
            .get("rule34")
            .ok_or_else(|| "Rule34 needs a User ID and API key. Add them in Settings.".to_string())?;
        let api_page = query.page.max(1);
        let params: Vec<(String, String)> = vec![
            ("page".into(), "dapi".into()),
            ("s".into(), "post".into()),
            ("q".into(), "index".into()),
            ("json".into(), "1".into()),
            ("tags".into(), build_tags(query)),
            ("limit".into(), PAGE_LIMIT.to_string()),
            ("pid".into(), (api_page - 1).to_string()),
            ("api_key".into(), credential.secret),
            ("user_id".into(), credential.identifier),
        ];
        let response = self
            .client
            .get(format!("{}/index.php", self.base_url))
            .query(&params)
            .send()
            .await
            .map_err(|_| {
                "Could not reach Rule34. Check your connection and try again.".to_string()
            })?;
        let status = response.status().as_u16();
        if matches!(status, 401 | 403) {
            return Err(
                "Rule34 rejected the API credentials. Check your User ID and API key in Settings."
                    .to_string(),
            );
        }
        if status == 429 {
            return Err("Rule34 is rate-limiting requests. Wait a minute and try again.".to_string());
        }
        if matches!(status, 400 | 422) {
            return Err("Rule34 rejected the search query. Try fewer or simpler tags.".to_string());
        }
        if !response.status().is_success() {
            return Err("Rule34 is temporarily unavailable. Try again later.".to_string());
        }
        let body: Value = response
            .json()
            .await
            .map_err(|_| "Rule34 returned invalid data.".to_string())?;
        let raw = body.as_array().ok_or_else(|| {
            "Rule34 returned invalid data: expected a list of posts.".to_string()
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

    fn creds() -> Credentials {
        let credentials = Credentials::in_memory();
        credentials.set("rule34", "67890", "r34-secret").unwrap();
        credentials
    }

    fn safety_suffix() -> String {
        let tags = crate::providers::safety::SAFETY_NEGATIVE_TAGS;
        assert_eq!(tags.len(), 19);
        tags.join(" ")
    }

    fn valid_post(id: u64, rating: &str) -> Value {
        json!({
            "id": id,
            "rating": rating,
            "tags": "landscape scenic sky",
            "width": 3840,
            "height": 2160,
            "file_url": "https://wimg.rule34.xxx/images/123/abcdef.jpg",
            "preview_url": "https://wimg.rule34.xxx/thumbnails/123/thumbnail.jpg",
            "file_size": 1234567,
            "owner": "artist_name",
            "source": "https://evil.example/ignored"
        })
    }

    fn without(mut post: Value, key: &str) -> Value {
        post.as_object_mut().expect("object").remove(key);
        post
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

    #[test]
    fn info_matches_contract() {
        let provider = Rule34Provider::with_base_url("http://127.0.0.1:1", creds());
        let info = provider.info();
        assert_eq!(info.id, "rule34");
        assert_eq!(info.name, "Rule34");
        assert!(info.static_only);
        assert_eq!(info.filters, vec!["nsfw", "minWidth", "sort"]);
        assert!(!info.filters.contains(&"aspect".to_string()));
    }

    #[tokio::test]
    async fn missing_credentials_returns_settings_error_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = Rule34Provider::with_base_url(server.uri(), Credentials::in_memory());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(
            err,
            "Rule34 needs a User ID and API key. Add them in Settings."
        );
        server.verify().await;
        assert!(server.received_requests().await.expect("requests").is_empty());
    }

    #[tokio::test]
    async fn sends_expected_query_parameters_on_page_two() {
        let server = MockServer::start().await;
        let expected_tags = format!(
            "rating:explicit sort:score:desc {} nature mountain_lake",
            safety_suffix()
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
            .and(query_param("api_key", "r34-secret"))
            .and(query_param("user_id", "67890"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(1)
            .mount(&server)
            .await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let q = SearchQuery {
            page: 2,
            ..query("  nature   rating:s   mountain_lake   sort:id:asc  ")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.page, 2);
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        assert!(page.total.is_none());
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

    #[test]
    fn build_tags_maps_sort_and_caps_user_tags() {
        let suffix = safety_suffix();
        for (sort, sort_tag) in [
            (SortOrder::Latest, "sort:id:desc"),
            (SortOrder::Popular, "sort:score:desc"),
            (SortOrder::Relevance, "sort:score:desc"),
        ] {
            let q = SearchQuery {
                sort,
                ..query("nature")
            };
            assert_eq!(
                build_tags(&q),
                format!("rating:explicit {sort_tag} {suffix} nature")
            );
        }

        let many = (0..100)
            .map(|i| format!("tag{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let q = SearchQuery {
            text: format!("rating:s sort:id:asc {many}"),
            sort: SortOrder::Popular,
            ..query("")
        };
        let tags = build_tags(&q);
        let tokens: Vec<&str> = tags.split_whitespace().collect();
        assert_eq!(tokens.len(), 2 + 19 + MAX_USER_TAGS);
        assert_eq!(tokens[0], "rating:explicit");
        assert_eq!(tokens[1], "sort:score:desc");
        for negative in crate::providers::safety::SAFETY_NEGATIVE_TAGS {
            assert!(tokens.contains(negative), "missing {negative}");
        }
        assert!(tokens.contains(&"tag0"));
        assert!(tokens.contains(&"tag15"));
        assert!(!tokens.contains(&"tag16"));
        assert!(!tokens.contains(&"rating:s"));
        assert!(!tokens.contains(&"sort:id:asc"));
    }

    #[tokio::test]
    async fn maps_valid_posts_for_e_and_explicit_ratings() {
        for (rating, stringly) in [("e", false), ("explicit", true)] {
            let mut post = valid_post(123, rating);
            if stringly {
                post["id"] = json!("123");
                post["width"] = json!("3840");
                post["height"] = json!("2160");
                post["file_size"] = json!("1234567");
            }
            let server = serve(json!([post])).await;
            let provider = Rule34Provider::with_base_url(server.uri(), creds());
            let page = provider
                .search(&query("landscape"))
                .await
                .expect("search should succeed");
            assert_eq!(page.items.len(), 1, "rating {rating}");
            assert_eq!(page.page, 1);
            assert!(!page.has_more);
            assert!(page.total.is_none());
            let item = &page.items[0];
            assert_eq!(item.provider, "rule34");
            assert_eq!(item.remote_id, "123");
            assert_eq!(item.title, "Rule34 123");
            assert_eq!(
                item.thumb_url,
                "https://wimg.rule34.xxx/thumbnails/123/thumbnail.jpg"
            );
            assert_eq!(
                item.full_url,
                "https://wimg.rule34.xxx/images/123/abcdef.jpg"
            );
            assert_eq!(
                item.source_url,
                "https://rule34.xxx/index.php?page=post&s=view&id=123"
            );
            assert_eq!(item.width, Some(3840));
            assert_eq!(item.height, Some(2160));
            assert_eq!(item.file_size, Some(1234567));
            assert_eq!(item.format, "jpg");
            assert_eq!(item.author.as_deref(), Some("artist_name"));
            assert!(item.license.is_none());
            assert!(item.license_url.is_none());
            assert!(item.credit_text.is_none());
        }
    }

    #[tokio::test]
    async fn maps_optional_file_size_and_owner() {
        let mut string_fields = valid_post(201, "explicit");
        string_fields["file_size"] = json!("987654");
        string_fields["owner"] = json!("  some artist  ");
        let minimal = without(without(valid_post(202, "e"), "file_size"), "owner");
        let mut blank = valid_post(203, "e");
        blank["file_size"] = json!("not-a-number");
        blank["owner"] = json!("   ");

        let server = serve(json!([string_fields, minimal, blank])).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 3);
        assert_eq!(page.items[0].file_size, Some(987654));
        assert_eq!(page.items[0].author.as_deref(), Some("some artist"));
        assert!(page.items[1].file_size.is_none());
        assert!(page.items[1].author.is_none());
        assert!(page.items[2].file_size.is_none());
        assert!(page.items[2].author.is_none());
    }

    #[tokio::test]
    async fn accepts_allowed_hosts_and_image_formats() {
        let hosts = [
            "wimg.rule34.xxx",
            "himg.rule34.xxx",
            "us.rule34.xxx",
            "img.rule34.xxx",
            "rule34.xxx",
            "WIMG.RULE34.XXX",
        ];
        let extensions = [("jpg", "jpg"), ("jpeg", "jpg"), ("png", "png"), ("webp", "webp")];
        let mut items = Vec::new();
        let mut next_id = 1u64;
        for host in hosts {
            for (ext, _) in extensions {
                let mut post = valid_post(next_id, "explicit");
                post["file_url"] = json!(format!("https://{host}/images/{next_id}/full.{ext}"));
                post["preview_url"] =
                    json!(format!("https://{host}/thumbnails/{next_id}/thumb.{ext}"));
                items.push(post);
                next_id += 1;
            }
        }
        let server = serve(Value::Array(items)).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), hosts.len() * extensions.len());
        let mut index = 0usize;
        for host in hosts {
            let normalized_host = host.to_ascii_lowercase();
            for (ext, expected_format) in extensions {
                let id = index as u64 + 1;
                let item = &page.items[index];
                assert_eq!(item.remote_id, id.to_string());
                assert_eq!(
                    item.full_url,
                    format!("https://{normalized_host}/images/{id}/full.{ext}")
                );
                assert_eq!(
                    item.thumb_url,
                    format!("https://{normalized_host}/thumbnails/{id}/thumb.{ext}")
                );
                assert_eq!(item.format, expected_format, "host {host} ext {ext}");
                index += 1;
            }
        }
    }

    #[tokio::test]
    async fn rewrites_api_cdn_host_to_wimg() {
        let mut post = valid_post(55, "explicit");
        post["file_url"] = json!("https://api-cdn.rule34.xxx/images/55/a.jpg?token=1&x=2");
        post["preview_url"] = json!("https://api-cdn.rule34.xxx/thumbnails/55/t.png?q=1");
        let server = serve(json!([post])).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let page = provider
            .search(&query("landscape"))
            .await
            .expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        let item = &page.items[0];
        assert_eq!(
            item.full_url,
            "https://wimg.rule34.xxx/images/55/a.jpg?token=1&x=2"
        );
        assert_eq!(
            item.thumb_url,
            "https://wimg.rule34.xxx/thumbnails/55/t.png?q=1"
        );
        assert_eq!(item.format, "jpg");
    }

    #[tokio::test]
    async fn drops_malformed_unsafe_and_untrusted_posts() {
        let mut items: Vec<Value> = vec![
            valid_post(2, "s"),
            valid_post(3, "q"),
            valid_post(4, "Explicit"),
            without(valid_post(5, "explicit"), "rating"),
        ];
        let mut null_rating = valid_post(6, "explicit");
        null_rating["rating"] = json!(null);
        items.push(null_rating);

        items.push(without(valid_post(7, "explicit"), "tags"));
        let mut tags_array = valid_post(8, "explicit");
        tags_array["tags"] = json!(["landscape"]);
        items.push(tags_array);
        let mut tags_number = valid_post(9, "explicit");
        tags_number["tags"] = json!(123);
        items.push(tags_number);
        for (id, tags) in [
            (10, ""),
            (11, "   "),
            (12, "landscape loli"),
            (13, "young_girl"),
            (14, "little_girl"),
            (15, "blonde_little_girl"),
            (16, "schoolgirl"),
            (17, "landscape lolicon"),
        ] {
            let mut post = valid_post(id, "explicit");
            post["tags"] = json!(tags);
            items.push(post);
        }

        for (id, bad_id) in [
            (18, json!(0)),
            (19, json!(-7)),
            (20, json!(1.5)),
            (21, json!("abc")),
            (22, json!("")),
            (23, json!("0")),
            (24, json!("-7")),
            (25, json!("1.5")),
            (26, json!(null)),
        ] {
            let mut post = valid_post(id, "explicit");
            post["id"] = bad_id;
            items.push(post);
        }
        items.push(without(valid_post(27, "explicit"), "id"));

        items.push(without(valid_post(30, "explicit"), "file_url"));
        items.push(without(valid_post(31, "explicit"), "preview_url"));
        for (id, bad_url) in [
            (32, ""),
            (33, "   "),
            (34, "not a url"),
            (35, "https://wimg.rule34.xxx/images/1/a .jpg"),
            (36, "http://wimg.rule34.xxx/images/1/a.jpg"),
            (38, "https://evil.example/images/1/a.jpg"),
            (40, "https://wimg.rule34.xxx.evil.example/images/1/a.jpg"),
            (42, "https://wimg.rule34.xxx@evil.example/images/1/a.jpg"),
            (45, "https://wimg.rule34.xxx/images/1/a.gif"),
            (46, "https://wimg.rule34.xxx/images/1/a.mp4"),
            (48, "https://wimg.rule34.xxx/images/1/noext"),
        ] {
            let mut post = valid_post(id, "explicit");
            post["file_url"] = json!(bad_url);
            items.push(post);
        }
        for (id, bad_url) in [
            (37, "http://wimg.rule34.xxx/thumbnails/1/t.jpg"),
            (39, "https://evil.example/thumbnails/1/t.jpg"),
            (41, "https://wimg.rule34.xxx.evil.example/thumbnails/1/t.jpg"),
            (43, "https://wimg.rule34.xxx@evil.example/thumbnails/1/t.jpg"),
            (47, "https://wimg.rule34.xxx/thumbnails/1/noext"),
            (49, "https://wimg.rule34.xxx/thumbnails/1/t.gif"),
        ] {
            let mut post = valid_post(id, "explicit");
            post["preview_url"] = json!(bad_url);
            items.push(post);
        }

        for (id, field, value) in [
            (50u64, "width", json!(0)),
            (51, "height", json!(0)),
            (54, "width", json!("abc")),
            (55, "width", json!(-10)),
            (56, "height", json!(null)),
            (57, "width", json!(1280)),
        ] {
            let mut post = valid_post(id, "explicit");
            post[field] = value;
            items.push(post);
        }
        items.push(without(valid_post(52, "explicit"), "width"));
        items.push(without(valid_post(53, "explicit"), "height"));

        items.push(valid_post(1000, "explicit"));

        let server = serve(Value::Array(items)).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let q = SearchQuery {
            min_width: Some(1920),
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "1000");
    }

    #[tokio::test]
    async fn non_array_and_invalid_json_are_errors() {
        for body in [
            r#"{"error":"auth"}"#,
            r#""error message""#,
            "null",
            "123",
            "true",
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/index.php"))
                .respond_with(ResponseTemplate::new(200).set_body_string(body))
                .expect(1)
                .mount(&server)
                .await;
            let provider = Rule34Provider::with_base_url(server.uri(), creds());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(
                err, "Rule34 returned invalid data: expected a list of posts.",
                "body {body}"
            );
            server.verify().await;
        }

        for body in ["not json", "{not json", ""] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/index.php"))
                .respond_with(ResponseTemplate::new(200).set_body_string(body))
                .expect(1)
                .mount(&server)
                .await;
            let provider = Rule34Provider::with_base_url(server.uri(), creds());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(err, "Rule34 returned invalid data.", "body {body}");
            assert!(!err.contains("r34-secret") && !err.contains("67890"));
            server.verify().await;
        }

        let server = serve(json!([])).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let page = provider.search(&query("landscape")).await.expect("empty list");
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        assert!(page.total.is_none());

        let server = serve(json!([valid_post(321, "explicit")])).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let page = provider.search(&query("landscape")).await.expect("one post");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "321");
    }

    #[tokio::test]
    async fn page_above_max_returns_empty_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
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
    async fn pagination_uses_raw_result_count() {
        let mut raw: Vec<Value> = (1..=24).map(|id| valid_post(id, "explicit")).collect();
        raw[5]["rating"] = json!("s");
        let server = serve(Value::Array(raw)).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let q = SearchQuery {
            page: 3,
            ..query("landscape")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.items.len(), 23);
        assert_eq!(page.page, 3);
        assert!(page.has_more);
        assert!(page.total.is_none());

        let short: Vec<Value> = (1..=23).map(|id| valid_post(id, "explicit")).collect();
        let server = serve(Value::Array(short)).await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.items.len(), 23);
        assert!(!page.has_more);
        assert!(page.total.is_none());
    }

    #[tokio::test]
    async fn maps_statuses_to_friendly_errors_without_leaking_credentials() {
        let cases = [
            (
                401u16,
                "Rule34 rejected the API credentials. Check your User ID and API key in Settings.",
            ),
            (
                403,
                "Rule34 rejected the API credentials. Check your User ID and API key in Settings.",
            ),
            (
                429,
                "Rule34 is rate-limiting requests. Wait a minute and try again.",
            ),
            (
                400,
                "Rule34 rejected the search query. Try fewer or simpler tags.",
            ),
            (
                422,
                "Rule34 rejected the search query. Try fewer or simpler tags.",
            ),
            (500, "Rule34 is temporarily unavailable. Try again later."),
        ];
        for (status, expected) in cases {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/index.php"))
                .respond_with(ResponseTemplate::new(status))
                .expect(1)
                .mount(&server)
                .await;
            let provider = Rule34Provider::with_base_url(server.uri(), creds());
            let err = provider.search(&query("landscape")).await.unwrap_err();
            assert_eq!(err, expected, "status {status}");
            assert!(
                !err.contains("r34-secret") && !err.contains("67890"),
                "error leaked credentials for status {status}: {err}"
            );
            if matches!(status, 401 | 403) {
                assert!(err.contains("Settings"));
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
            .respond_with(ResponseTemplate::new(200).set_body_string("[]"))
            .expect(0)
            .mount(&server)
            .await;
        let provider = Rule34Provider::with_base_url(server.uri(), creds());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(err, "Rule34 is temporarily unavailable. Try again later.");
        assert!(!err.contains("r34-secret") && !err.contains("67890"));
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
                    .set_body_string("[]")
                    .set_delay(Duration::from_millis(700)),
            )
            .expect(1)
            .mount(&server)
            .await;
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .timeout(Duration::from_millis(120))
            .build()
            .expect("test client");
        let provider = Rule34Provider::with_client_and_base_url(client, server.uri(), creds());
        let err = provider.search(&query("landscape")).await.unwrap_err();
        assert_eq!(
            err,
            "Could not reach Rule34. Check your connection and try again."
        );
        assert!(!err.contains("r34-secret") && !err.contains("67890"));
    }
}
