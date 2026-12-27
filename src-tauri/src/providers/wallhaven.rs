//! Wallhaven static search provider (SFW only).

use crate::credentials::Credentials;
use crate::models::{ProviderInfo, SearchPage, SearchQuery};
use crate::providers::{SearchFuture, USER_AGENT};

/// Default Wallhaven API base (v1).
pub const DEFAULT_BASE_URL: &str = "https://wallhaven.cc/api/v1";

/// Wallhaven search adapter.
pub struct WallhavenProvider {
    client: reqwest::Client,
    base_url: String,
    credentials: Credentials,
}

impl WallhavenProvider {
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
            .expect("could not build Wallhaven test client");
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

impl crate::providers::Provider for WallhavenProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "wallhaven".to_string(),
            name: "Wallhaven".to_string(),
            static_only: true,
            filters: vec!["minWidth".into(), "aspect".into(), "sort".into()],
            requires_credentials: false,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

impl WallhavenProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
        let mut params: Vec<(String, String)> = vec![
            ("purity".into(), "100".into()),
            ("categories".into(), "111".into()),
            ("page".into(), query.page.max(1).to_string()),
        ];
        let text = query.text.trim();
        if !text.is_empty() {
            params.push(("q".into(), text.to_string()));
            let sorting = match query.sort {
                crate::models::SortOrder::Popular => "views",
                crate::models::SortOrder::Latest => "date_added",
                crate::models::SortOrder::Relevance => "relevance",
            };
            params.push(("sorting".into(), sorting.to_string()));
        } else {
            params.push(("sorting".into(), "date_added".into()));
        }
        if let Some(width) = query.min_width {
            // Wallhaven requires WxH; height 1 keeps it a width-only minimum.
            params.push(("atleast".into(), format!("{width}x1")));
        }
        let ratio = match query.aspect {
            crate::models::AspectFilter::Ratio16x9 => Some("16x9"),
            crate::models::AspectFilter::Ratio16x10 => Some("16x10"),
            crate::models::AspectFilter::Ratio21x9 => Some("21x9"),
            crate::models::AspectFilter::Any => None,
        };
        if let Some(ratio) = ratio {
            params.push(("ratios".into(), ratio.to_string()));
        }

        let mut request = self
            .client
            .get(format!("{}/search", self.base_url))
            .query(&params);
        if let Some(credential) = self.credentials.get("wallhaven") {
            request = request.header("X-API-Key", credential.secret);
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("Could not reach Wallhaven: {e}"))?;
        let status = response.status().as_u16();
        if matches!(status, 401 | 403) {
            return Err("Wallhaven rejected the API key. Check it in Settings.".to_string());
        }
        if status == 429 {
            return Err("Wallhaven is rate-limiting requests. Wait a minute and try again.".to_string());
        }
        if !response.status().is_success() {
            return Err("Wallhaven is temporarily unavailable. Try again later.".to_string());
        }
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("Wallhaven returned invalid data: {e}"))?;

        let mut items = Vec::new();
        if let Some(data) = body["data"].as_array() {
            for entry in data {
                let path = entry["path"].as_str().unwrap_or("");
                let thumb = entry["thumbs"]["large"].as_str().unwrap_or("");
                let source = entry["url"].as_str().unwrap_or("");
                if ![path, thumb, source].iter().all(|url| url.starts_with("https://")) {
                    continue;
                }
                let id = entry["id"].as_str().unwrap_or("").to_string();
                if id.is_empty() {
                    continue;
                }
                let format = match entry["file_type"].as_str().unwrap_or("") {
                    "image/jpeg" => "jpg",
                    "image/png" => "png",
                    "image/webp" => "webp",
                    _ => continue,
                };
                let slug = entry["slug"].as_str().unwrap_or("");
                let title = if slug.is_empty() {
                    format!("Wallhaven {id}")
                } else {
                    slug.split('-')
                        .map(|word| {
                            let mut chars = word.chars();
                            match chars.next() {
                                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                                None => String::new(),
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                items.push(crate::models::RemoteWallpaper {
                    provider: "wallhaven".to_string(),
                    remote_id: id,
                    title,
                    thumb_url: thumb.to_string(),
                    full_url: path.to_string(),
                    width: entry["dimension_x"].as_u64().map(|v| v as u32),
                    height: entry["dimension_y"].as_u64().map(|v| v as u32),
                    file_size: entry["file_size"].as_u64(),
                    format: format.to_string(),
                    source_url: source.to_string(),
                    author: None,
                    license: None,
                    license_url: None,
                    credit_text: None,
                });
            }
        }

        let page = body["meta"]["current_page"].as_u64().unwrap_or(1) as u32;
        let last = body["meta"]["last_page"].as_u64().unwrap_or(page as u64) as u32;
        Ok(SearchPage {
            items,
            page,
            has_more: page < last,
            total: body["meta"]["total"].as_u64().map(|v| v as u32),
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
    use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const FIXTURE: &str = include_str!("../../tests/fixtures/wallhaven_search.json");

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
    async fn sends_sfw_only_filters() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .and(query_param("purity", "100"))
            .and(query_param("categories", "111"))
            .and(query_param("page", "1"))
            .and(query_param("atleast", "2560x1"))
            .and(query_param("ratios", "16x9"))
            .and(query_param("sorting", "relevance"))
            .and(query_param("q", "nature"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .expect(1)
            .mount(&server)
            .await;

        let provider = WallhavenProvider::with_base_url(server.uri());
        let q = SearchQuery {
            min_width: Some(2560),
            aspect: AspectFilter::Ratio16x9,
            ..query("nature")
        };
        let page = provider.search(&q).await.expect("search should succeed");
        assert_eq!(page.items.len(), 2);
        server.verify().await;

        // Without text: relevance becomes date_added and optional params are omitted.
        let empty = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .and(query_param("purity", "100"))
            .and(query_param("categories", "111"))
            .and(query_param("sorting", "date_added"))
            .and(query_param_is_missing("q"))
            .and(query_param_is_missing("atleast"))
            .and(query_param_is_missing("ratios"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .expect(1)
            .mount(&empty)
            .await;
        let provider = WallhavenProvider::with_base_url(empty.uri());
        let q = SearchQuery {
            sort: SortOrder::Popular,
            ..query("   ")
        };
        provider.search(&q).await.expect("search should succeed");
        empty.verify().await;
    }

    #[tokio::test]
    async fn maps_results() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .mount(&server)
            .await;
        let provider = WallhavenProvider::with_base_url(server.uri());
        let page = provider.search(&query("nature")).await.expect("search should succeed");

        assert_eq!(page.page, 1);
        assert_eq!(page.total, Some(100));
        let item = &page.items[0];
        assert_eq!(item.provider, "wallhaven");
        assert_eq!(item.remote_id, "abc123");
        assert_eq!(item.title, "Mountain Lake Sunrise");
        assert_eq!(item.full_url, "https://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg");
        assert_eq!(item.thumb_url, "https://th.wallhaven.cc/lg/ab/abc123.jpg");
        assert_eq!(item.source_url, "https://wallhaven.cc/w/abc123");
        assert_eq!(item.width, Some(3840));
        assert_eq!(item.height, Some(2160));
        assert_eq!(item.file_size, Some(1234567));
        assert_eq!(item.format, "jpg");
        assert!(item.author.is_none());
        assert!(item.license.is_none());
        assert!(item.license_url.is_none());
        assert!(item.credit_text.is_none());

        assert_eq!(page.items[1].format, "png");
        assert_eq!(page.items[1].title, "Neon City Night");
    }

    #[tokio::test]
    async fn skips_malformed_items_without_failing() {
        let server = MockServer::start().await;
        let mut body = fixture_body();
        let data = body["data"].as_array_mut().expect("data array");
        let mut no_path = data[0].clone();
        no_path.as_object_mut().expect("object").remove("path");
        let mut http_item = data[0].clone();
        http_item["id"] = json!("http123");
        http_item["path"] = json!("http://w.wallhaven.cc/full/ab/wallhaven-http.jpg");
        data.push(no_path);
        data.push(http_item);

        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        let provider = WallhavenProvider::with_base_url(server.uri());
        let page = provider.search(&query("nature")).await.expect("search should still succeed");
        assert_eq!(page.items.len(), 2);
        assert!(page.items.iter().all(|i| i.remote_id != "http123"));
    }

    #[tokio::test]
    async fn maps_last_page_to_has_more() {
        let server = MockServer::start().await;
        let body = fixture_body(); // last_page 5, current_page 1
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        let provider = WallhavenProvider::with_base_url(server.uri());
        let page = provider.search(&query("nature")).await.expect("search should succeed");
        assert!(page.has_more);

        let last = MockServer::start().await;
        let mut body = fixture_body();
        body["meta"]["last_page"] = json!(1);
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&last)
            .await;
        let provider = WallhavenProvider::with_base_url(last.uri());
        let page = provider.search(&query("nature")).await.expect("search should succeed");
        assert!(!page.has_more);
    }

    #[tokio::test]
    async fn maps_429_and_500_and_timeout_to_friendly_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;
        let provider = WallhavenProvider::with_base_url(server.uri());
        let err = provider.search(&query("nature")).await.unwrap_err();
        assert!(err.to_lowercase().contains("rate-limiting"), "got: {err}");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let provider = WallhavenProvider::with_base_url(server.uri());
        let err = provider.search(&query("nature")).await.unwrap_err();
        assert!(err.to_lowercase().contains("unavailable"), "got: {err}");

        // A slow response with a short client timeout maps to the offline message.
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(FIXTURE)
                    .set_delay(Duration::from_millis(700)),
            )
            .mount(&server)
            .await;
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_millis(120))
            .build()
            .expect("test client");
        let provider = WallhavenProvider::with_client_and_base_url(client, server.uri());
        let err = provider.search(&query("nature")).await.unwrap_err();
        assert!(err.to_lowercase().contains("could not reach"), "got: {err}");
    }

    #[tokio::test]
    async fn rejects_non_https_urls_in_results() {
        for field in ["path", "thumb", "source"] {
            let server = MockServer::start().await;
            let mut body = fixture_body();
            let item = body["data"][0].as_object_mut().expect("object");
            match field {
                "path" => {
                    item["path"] = json!("http://w.wallhaven.cc/full/ab/wallhaven-abc123.jpg");
                }
                "thumb" => {
                    item["thumbs"]["large"] = json!("http://th.wallhaven.cc/lg/ab/abc123.jpg");
                }
                _ => {
                    item["url"] = json!("http://wallhaven.cc/w/abc123");
                }
            }
            Mock::given(method("GET"))
                .and(path("/search"))
                .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
                .mount(&server)
                .await;
            let provider = WallhavenProvider::with_base_url(server.uri());
            let page = provider.search(&query("nature")).await.expect("search should succeed");
            assert_eq!(page.items.len(), 1, "field {field} should be dropped");
        }
    }

    #[tokio::test]
    async fn configured_key_is_sent_as_header_not_query_param() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .and(header("x-api-key", "wh-secret-key"))
            .and(query_param_is_missing("apikey"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .expect(1)
            .mount(&server)
            .await;

        let credentials = Credentials::in_memory();
        credentials.set("wallhaven", "", "wh-secret-key").unwrap();
        let provider =
            WallhavenProvider::with_base_url(server.uri()).with_credentials(credentials);
        provider.search(&query("nature")).await.expect("search should succeed");
        server.verify().await;

        let requests = server.received_requests().await.expect("requests");
        assert_eq!(requests.len(), 1);
        let request_query = requests[0].url.query().unwrap_or("");
        assert!(!request_query.contains("wh-secret-key"), "key leaked into URL");
        assert!(!request_query.contains("apikey") && !request_query.contains("api_key"));
    }

    #[tokio::test]
    async fn unconfigured_request_has_no_api_key_header() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(FIXTURE))
            .expect(1)
            .mount(&server)
            .await;
        let provider = WallhavenProvider::with_base_url(server.uri());
        provider.search(&query("nature")).await.expect("search should succeed");
        server.verify().await;

        let requests = server.received_requests().await.expect("requests");
        assert!(requests[0].headers.get("x-api-key").is_none());
        let request_query = requests[0].url.query().unwrap_or("");
        assert!(!request_query.contains("apikey") && !request_query.contains("api_key"));
    }

    #[tokio::test]
    async fn rejected_key_maps_to_friendly_error_without_echoing_it() {
        for status in [401u16, 403] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/search"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let credentials = Credentials::in_memory();
            credentials.set("wallhaven", "", "wh-secret-key").unwrap();
            let provider =
                WallhavenProvider::with_base_url(server.uri()).with_credentials(credentials);
            let err = provider.search(&query("nature")).await.unwrap_err();
            assert_eq!(err, "Wallhaven rejected the API key. Check it in Settings.");
            assert!(!err.contains("wh-secret-key"));
        }
    }
}
