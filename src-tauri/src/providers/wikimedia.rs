//! Wikimedia Commons static search provider.

use crate::models::{ProviderInfo, SearchPage, SearchQuery};
use crate::providers::{SearchFuture, USER_AGENT};

/// Default MediaWiki API base for Wikimedia Commons.
pub const DEFAULT_BASE_URL: &str = "https://commons.wikimedia.org";

/// Wikimedia Commons search adapter.
pub struct WikimediaProvider {
    client: reqwest::Client,
    base_url: String,
}

impl WikimediaProvider {
    pub fn new(client: reqwest::Client) -> Self {
        Self::with_client_and_base_url(client, DEFAULT_BASE_URL)
    }

    /// Test constructor: allows a local `wiremock` server and plain HTTP.
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .https_only(false)
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("could not build Wikimedia test client");
        Self::with_client_and_base_url(client, base_url)
    }

    /// Constructor with an explicit client (used for timeout/error tests and production).
    pub fn with_client_and_base_url(client: reqwest::Client, base_url: impl Into<String>) -> Self {
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

impl crate::providers::Provider for WikimediaProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "wikimedia".to_string(),
            name: "Wikimedia Commons".to_string(),
            static_only: true,
            filters: vec!["minWidth".into()],
            requires_credentials: false,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

fn strip_html(value: &str) -> String {
    let mut result = String::new();
    let mut inside = false;
    for ch in value.chars() {
        if ch == '<' {
            inside = true;
        } else if ch == '>' {
            inside = false;
        } else if !inside {
            result.push(ch);
        }
    }
    result.trim().to_string()
}

impl WikimediaProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        let text = query.text.trim();
        if text.is_empty() {
            return Ok(SearchPage { items: Vec::new(), page: query.page, has_more: false, total: None });
        }
        let params: Vec<(String, String)> = vec![
            ("action".into(), "query".into()),
            ("format".into(), "json".into()),
            ("formatversion".into(), "2".into()),
            ("generator".into(), "search".into()),
            ("gsrnamespace".into(), "6".into()),
            ("gsrlimit".into(), "24".into()),
            ("gsrsearch".into(), format!("{text} filetype:bitmap")),
            ("gsroffset".into(), ((query.page.max(1) - 1) * 24).to_string()),
            ("prop".into(), "imageinfo".into()),
            ("iiprop".into(), "url|size|extmetadata".into()),
            ("iiurlwidth".into(), "640".into()),
        ];

        let response = self
            .client
            .get(format!("{}/w/api.php", self.base_url))
            .query(&params)
            .send()
            .await
            .map_err(|e| format!("Could not reach Wikimedia Commons: {e}"))?;
        if response.status().as_u16() == 429 {
            return Err("Wikimedia Commons is rate-limiting requests. Wait a minute and try again.".to_string());
        }
        if !response.status().is_success() {
            return Err("Wikimedia Commons is temporarily unavailable. Try again later.".to_string());
        }
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("Wikimedia Commons returned invalid data: {e}"))?;

        let mut items = Vec::new();
        if let Some(pages) = body["query"]["pages"].as_array() {
            for page in pages {
                if page["ns"].as_i64() != Some(6) {
                    continue;
                }
                let info = match page["imageinfo"].as_array().and_then(|a| a.first()) {
                    Some(info) => info,
                    None => continue,
                };
                let mime = info["mime"].as_str().unwrap_or("");
                let format = match mime {
                    "image/jpeg" => "jpg",
                    "image/png" => "png",
                    "image/webp" => "webp",
                    "image/bmp" => "bmp",
                    _ => continue,
                };
                let full_url = info["url"].as_str().unwrap_or("");
                let thumb_url = info["thumburl"].as_str().unwrap_or("");
                let source_url = info["descriptionurl"].as_str().unwrap_or("");
                if ![full_url, thumb_url, source_url].iter().all(|url| url.starts_with("https://")) {
                    continue;
                }
                let width = info["width"].as_u64().map(|v| v as u32);
                if let Some(min) = query.min_width {
                    if width.unwrap_or(0) < min {
                        continue;
                    }
                }
                let metadata = &info["extmetadata"];
                let author = strip_html(metadata["Artist"]["value"].as_str().unwrap_or(""));
                let author = if author.is_empty() { "Unknown author".to_string() } else { author };
                let license = strip_html(metadata["LicenseShortName"]["value"].as_str().unwrap_or(""));
                let license = if license.is_empty() { "See source for license".to_string() } else { license };
                let license_url = metadata["LicenseUrl"]["value"].as_str().map(str::to_string);
                let raw_title = page["title"].as_str().unwrap_or("");
                let title = raw_title
                    .strip_prefix("File:")
                    .unwrap_or(raw_title)
                    .rsplit_once('.')
                    .map(|(name, _)| name.to_string())
                    .unwrap_or_else(|| raw_title.to_string());
                let credit = format!("{author} · {license} · Wikimedia Commons");
                items.push(crate::models::RemoteWallpaper {
                    provider: "wikimedia".to_string(),
                    remote_id: page["pageid"].as_u64().unwrap_or(0).to_string(),
                    title,
                    thumb_url: thumb_url.to_string(),
                    full_url: full_url.to_string(),
                    width,
                    height: info["height"].as_u64().map(|v| v as u32),
                    file_size: info["size"].as_u64(),
                    format: format.to_string(),
                    source_url: source_url.to_string(),
                    author: Some(author),
                    license: Some(license),
                    license_url,
                    credit_text: Some(credit),
                });
            }
        }

        Ok(SearchPage {
            items,
            page: query.page,
            has_more: body["continue"].is_object(),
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
    use wiremock::matchers::{any, method, path, query_param, query_param_contains};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const FIXTURE: &str = include_str!("../../tests/fixtures/wikimedia_search.json");

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_string(),
            page: 1,
            min_width: None,
            aspect: AspectFilter::Any,
            sort: SortOrder::Relevance,
        }
    }

    fn fixture_body() -> Value {
        serde_json::from_str(FIXTURE).expect("fixture must be valid JSON")
    }

    #[tokio::test]
    async fn empty_text_returns_empty_page_without_request() {
        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        let provider = WikimediaProvider::with_base_url(server.uri());
        let page = provider.search(&query("   ")).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        assert!(page.total.is_none());
        server.verify().await;
    }

    #[tokio::test]
    async fn request_includes_required_params() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .and(query_param("action", "query"))
            .and(query_param("format", "json"))
            .and(query_param("formatversion", "2"))
            .and(query_param("generator", "search"))
            .and(query_param("gsrnamespace", "6"))
            .and(query_param("prop", "imageinfo"))
            .and(query_param_contains("iiprop", "extmetadata"))
            .and(query_param("iiurlwidth", "640"))
            .and(query_param("gsrlimit", "24"))
            .and(query_param("gsrsearch", "nature filetype:bitmap"))
            .and(query_param("gsroffset", "24"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .expect(1)
            .mount(&server)
            .await;
        let provider = WikimediaProvider::with_base_url(server.uri());
        let q = SearchQuery {
            page: 2,
            ..query("nature")
        };
        provider.search(&q).await.expect("search should succeed");
        server.verify().await;

        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);
        let ua = requests[0]
            .headers
            .get("user-agent")
            .expect("user-agent header")
            .to_str()
            .expect("valid UA");
        assert!(ua.starts_with("WallpaperStudio/"), "got UA: {ua}");
    }

    #[tokio::test]
    async fn maps_credits_and_strips_html() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .mount(&server)
            .await;
        let provider = WikimediaProvider::with_base_url(server.uri());
        let page = provider.search(&query("nature")).await.expect("search should succeed");
        assert_eq!(page.items.len(), 2);

        let item = &page.items[0];
        assert_eq!(item.provider, "wikimedia");
        assert_eq!(item.remote_id, "123456");
        assert_eq!(item.title, "Mountain lake at sunrise");
        assert_eq!(item.author.as_deref(), Some("Jane Doe"));
        assert_eq!(item.license.as_deref(), Some("CC BY-SA 4.0"));
        assert_eq!(
            item.license_url.as_deref(),
            Some("https://creativecommons.org/licenses/by-sa/4.0/")
        );
        assert_eq!(
            item.credit_text.as_deref(),
            Some("Jane Doe · CC BY-SA 4.0 · Wikimedia Commons")
        );
        assert_eq!(item.format, "jpg");
        assert_eq!(item.width, Some(3840));
        assert_eq!(item.height, Some(2160));
        assert_eq!(item.file_size, Some(1234567));
        assert_eq!(
            item.thumb_url,
            "https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Mountain_lake_at_sunrise.jpg/640px-Mountain_lake_at_sunrise.jpg"
        );
        assert_eq!(
            item.full_url,
            "https://upload.wikimedia.org/wikipedia/commons/a/ab/Mountain_lake_at_sunrise.jpg"
        );
        assert_eq!(
            item.source_url,
            "https://commons.wikimedia.org/wiki/File:Mountain_lake_at_sunrise.jpg"
        );
    }

    #[tokio::test]
    async fn skips_non_image_or_disallowed_mime_and_items_below_min_width() {
        let server = MockServer::start().await;
        let mut body = fixture_body();
        let pages = body["query"]["pages"].as_array_mut().expect("pages array");
        pages[1]["imageinfo"][0]["width"] = json!(100);
        pages[1]["pageid"] = json!(999001);
        for (pageid, mime) in [
            (999002, "image/svg+xml"),
            (999003, "image/tiff"),
            (999004, "image/gif"),
        ] {
            let mut item = pages[0].clone();
            item["pageid"] = json!(pageid);
            item["imageinfo"][0]["mime"] = json!(mime);
            pages.push(item);
        }

        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        let provider = WikimediaProvider::with_base_url(server.uri());
        let q = SearchQuery {
            min_width: Some(2560),
            ..query("nature")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].remote_id, "123456");
    }

    #[tokio::test]
    async fn maps_continue_to_has_more() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .mount(&server)
            .await;
        let provider = WikimediaProvider::with_base_url(server.uri());
        let page = provider.search(&query("nature")).await.expect("search should succeed");
        assert!(page.has_more);

        let last = MockServer::start().await;
        let mut body = fixture_body();
        body.as_object_mut().expect("root").remove("continue");
        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&last)
            .await;
        let provider = WikimediaProvider::with_base_url(last.uri());
        let page = provider.search(&query("nature")).await.expect("search should succeed");
        assert!(!page.has_more);
    }

    #[tokio::test]
    async fn maps_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let provider = WikimediaProvider::with_base_url(server.uri());
        let err = provider.search(&query("nature")).await.unwrap_err();
        assert!(err.to_lowercase().contains("rate-limiting"), "got: {err}");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let provider = WikimediaProvider::with_base_url(server.uri());
        let err = provider.search(&query("nature")).await.unwrap_err();
        assert!(err.to_lowercase().contains("unavailable"), "got: {err}");

        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(std::time::Duration::from_millis(200))
            .build()
            .expect("test client");
        let provider = WikimediaProvider::with_client_and_base_url(client, "http://127.0.0.1:1");
        let err = provider.search(&query("nature")).await.unwrap_err();
        assert!(err.to_lowercase().contains("could not reach"), "got: {err}");
    }
}
