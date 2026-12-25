//! NASA Image and Video Library static search provider (keyless, SFW).

use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery};
use crate::providers::{SearchFuture, USER_AGENT};
use serde_json::Value;

pub const DEFAULT_BASE_URL: &str = "https://images-api.nasa.gov";
const PAGE_SIZE: u32 = 24;
const DEFAULT_LICENSE_URL: &str = "https://www.nasa.gov/nasa-brand-center/images-and-media/";

pub struct NasaProvider {
    client: reqwest::Client,
    base_url: String,
}

impl NasaProvider {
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
            .expect("could not build NASA test client");
        Self::with_client_and_base_url(client, base_url)
    }

    pub fn with_client_and_base_url(client: reqwest::Client, base_url: impl Into<String>) -> Self {
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

impl crate::providers::Provider for NasaProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "nasa".to_string(),
            name: "NASA Image Library".to_string(),
            static_only: true,
            filters: vec!["minWidth".into()],
            requires_credentials: false,
        }
    }

    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a> {
        Box::pin(self.search_impl(query))
    }
}

fn parse_positive_u32(value: Option<&Value>) -> Option<u32> {
    let value = value?;
    let n = match value {
        Value::Number(number) => number.as_u64()?,
        Value::String(text) => text.trim().parse::<u64>().ok()?,
        _ => return None,
    };
    if n > 0 && n <= u32::MAX as u64 {
        Some(n as u32)
    } else {
        None
    }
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
    let Some(allowed) = crate::providers::allowed_download_hosts("nasa") else {
        return false;
    };
    image_format(url).is_some()
        && allowed.iter().any(|name| name.eq_ignore_ascii_case(host))
}

fn safe_nasa_id(raw: &str) -> Option<&str> {
    let id = raw.trim();
    let safe = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    safe.then_some(id)
}

fn map_item(entry: &Value, min_width: Option<u32>) -> Option<RemoteWallpaper> {
    let data = entry.get("data")?.as_array()?.first()?;
    if data.get("media_type").and_then(Value::as_str) != Some("image") {
        return None;
    }
    let nasa_id = safe_nasa_id(data.get("nasa_id")?.as_str()?)?;
    let links = entry.get("links")?.as_array()?;

    let mut full: Option<(&str, Option<u32>, Option<u32>, Option<u64>)> = None;
    let mut canonical: Option<(&str, Option<u32>, Option<u32>, Option<u64>)> = None;
    let mut preview: Option<(&str, Option<u32>)> = None;
    let mut smallest_alt: Option<(&str, Option<u32>)> = None;

    for link in links {
        if link.get("render").and_then(Value::as_str) != Some("image") {
            continue;
        }
        let Some(href) = link.get("href").and_then(Value::as_str) else {
            continue;
        };
        if !valid_image_url(href) {
            continue;
        }
        let width = parse_positive_u32(link.get("width"));
        let height = parse_positive_u32(link.get("height"));
        let size = link.get("size").and_then(Value::as_u64);
        match link.get("rel").and_then(Value::as_str) {
            Some("canonical") => {
                canonical = Some((href, width, height, size));
            }
            Some("preview") => {
                if preview.is_none() {
                    preview = Some((href, width));
                }
            }
            Some("alternate") => {
                let better = full.is_none_or(|(_, best, _, _)| width.unwrap_or(0) > best.unwrap_or(0));
                if better {
                    full = Some((href, width, height, size));
                }
                let smaller = smallest_alt.is_none_or(|(_, best)| width.unwrap_or(u32::MAX) < best.unwrap_or(u32::MAX));
                if smaller {
                    smallest_alt = Some((href, width));
                }
            }
            _ => {}
        }
    }

    let (full_url, width, height, file_size) = canonical.or(full)?;
    if let Some(min) = min_width {
        if width.unwrap_or(0) < min {
            return None;
        }
    }
    let thumb_url = preview
        .or(smallest_alt)
        .map(|(url, _)| url)
        .unwrap_or(full_url);
    let format = image_format(full_url)?;

    let title = data
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("NASA {nasa_id}"));
    let author = ["secondary_creator", "photographer", "center"]
        .iter()
        .find_map(|key| {
            data.get(*key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .unwrap_or("NASA")
        .to_string();

    Some(RemoteWallpaper {
        provider: "nasa".to_string(),
        remote_id: nasa_id.to_string(),
        title,
        thumb_url: thumb_url.to_string(),
        full_url: full_url.to_string(),
        width,
        height,
        file_size,
        format: format.to_string(),
        source_url: format!("https://images.nasa.gov/details/{nasa_id}"),
        author: Some(author.clone()),
        license: Some("Public Domain (NASA)".to_string()),
        license_url: Some(DEFAULT_LICENSE_URL.to_string()),
        credit_text: Some(format!("{author} · NASA")),
    })
}

impl NasaProvider {
    async fn search_impl(&self, query: &SearchQuery) -> Result<SearchPage, String> {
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
        let params: Vec<(&str, String)> = vec![
            ("q", text.to_string()),
            ("media_type", "image".to_string()),
            ("page", page.to_string()),
            ("page_size", PAGE_SIZE.to_string()),
        ];
        let response = self
            .client
            .get(format!("{}/search", self.base_url))
            .query(&params)
            .send()
            .await
            .map_err(|e| format!("Could not reach NASA Image Library: {e}"))?;
        let status = response.status().as_u16();
        if status == 429 || status == 503 {
            return Err("NASA Image Library is rate-limiting requests. Wait a minute and try again.".to_string());
        }
        if status == 400 || status == 422 {
            return Err("NASA Image Library rejected the search query. Try fewer or simpler terms.".to_string());
        }
        if !response.status().is_success() {
            return Err("NASA Image Library is temporarily unavailable. Try again later.".to_string());
        }
        let body: Value = response
            .json()
            .await
            .map_err(|e| format!("NASA Image Library returned invalid data: {e}"))?;
        let collection = &body["collection"];
        let entries = collection["items"].as_array().cloned().unwrap_or_default();
        let items = entries
            .iter()
            .filter_map(|entry| map_item(entry, query.min_width))
            .collect();
        let has_more = collection["links"]
            .as_array()
            .is_some_and(|links| links.iter().any(|link| link["rel"].as_str() == Some("next")))
            || entries.len() >= PAGE_SIZE as usize;
        let total = collection["metadata"]["total_hits"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok());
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

    fn entry() -> Value {
        json!({
            "href": "https://images-assets.nasa.gov/image/PIA14417/collection.json",
            "data": [{
                "center": "JPL",
                "media_type": "image",
                "nasa_id": "PIA14417",
                "secondary_creator": "NASA/JPL-Caltech",
                "title": "Weighing in on the Dumbbell Nebula"
            }],
            "links": [
                {"href": "https://images-assets.nasa.gov/image/PIA14417/PIA14417~medium.jpg", "rel": "alternate", "render": "image", "width": 1280, "height": 640, "size": 161000},
                {"href": "https://images-assets.nasa.gov/image/PIA14417/PIA14417~thumb.jpg", "rel": "preview", "render": "image", "width": 640, "height": 320, "size": 54000},
                {"href": "https://images-assets.nasa.gov/image/PIA14417/PIA14417~orig.jpg", "rel": "canonical", "render": "image", "width": 2800, "height": 1400, "size": 490000}
            ]
        })
    }

    #[test]
    fn info_matches_contract() {
        let info = NasaProvider::new(reqwest::Client::new()).info();
        assert_eq!(info.id, "nasa");
        assert_eq!(info.name, "NASA Image Library");
        assert!(info.static_only);
        assert_eq!(info.filters, vec!["minWidth"]);
        assert!(!info.requires_credentials);
    }

    #[tokio::test]
    async fn search_maps_canonical_image_and_metadata() {
        let server = MockServer::start().await;
        let body = json!({
            "collection": {
                "items": [entry()],
                "metadata": {"total_hits": 318},
                "links": [{"rel": "next", "href": "http://example.test/page/2"}]
            }
        });
        Mock::given(method("GET"))
            .and(path("/search"))
            .and(query_param("q", "nebula"))
            .and(query_param("media_type", "image"))
            .and(query_param("page", "2"))
            .and(query_param("page_size", "24"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .expect(1)
            .mount(&server)
            .await;

        let provider = NasaProvider::with_base_url(server.uri());
        let page = provider
            .search(&SearchQuery { page: 2, ..query(" nebula ") })
            .await
            .expect("search should succeed");
        assert_eq!(page.page, 2);
        assert!(page.has_more);
        assert_eq!(page.total, Some(318));
        let item = &page.items[0];
        assert_eq!(item.provider, "nasa");
        assert_eq!(item.remote_id, "PIA14417");
        assert_eq!(item.title, "Weighing in on the Dumbbell Nebula");
        assert_eq!(item.full_url, "https://images-assets.nasa.gov/image/PIA14417/PIA14417~orig.jpg");
        assert_eq!(item.thumb_url, "https://images-assets.nasa.gov/image/PIA14417/PIA14417~thumb.jpg");
        assert_eq!(item.width, Some(2800));
        assert_eq!(item.height, Some(1400));
        assert_eq!(item.file_size, Some(490000));
        assert_eq!(item.format, "jpg");
        assert_eq!(item.source_url, "https://images.nasa.gov/details/PIA14417");
        assert_eq!(item.author.as_deref(), Some("NASA/JPL-Caltech"));
        assert_eq!(item.license.as_deref(), Some("Public Domain (NASA)"));
        server.verify().await;
    }

    #[tokio::test]
    async fn search_filters_narrow_and_untrusted_images() {
        let mut narrow = entry();
        narrow["links"][2]["width"] = json!(1000);
        narrow["links"][2]["height"] = json!(500);
        narrow["data"][0]["nasa_id"] = json!("NARROW");
        let mut foreign = entry();
        foreign["data"][0]["nasa_id"] = json!("FOREIGN");
        foreign["links"][2]["href"] = json!("https://evil.example/image.jpg");
        let mut tiff = entry();
        tiff["data"][0]["nasa_id"] = json!("TIFF");
        tiff["links"][2]["href"] = json!("https://images-assets.nasa.gov/image/TIFF/TIFF~orig.tif");
        let body = json!({"collection": {"items": [narrow, foreign, tiff], "metadata": {"total_hits": 3}}});
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        let provider = NasaProvider::with_base_url(server.uri());
        let page = provider
            .search(&SearchQuery { min_width: Some(1920), ..query("space") })
            .await
            .expect("search should succeed");
        assert!(page.items.is_empty());
    }

    #[tokio::test]
    async fn empty_query_returns_empty_page_without_request() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&server)
            .await;
        let provider = NasaProvider::with_base_url(server.uri());
        let page = provider.search(&query("  ")).await.expect("search should succeed");
        assert!(page.items.is_empty());
        server.verify().await;
    }

    #[tokio::test]
    async fn search_skips_malformed_entries_and_maps_errors() {
        let server = MockServer::start().await;
        let body = json!({"collection": {"items": [
            {},
            {"data": [{"media_type": "video", "nasa_id": "VID1"}], "links": []},
            {"data": [{"media_type": "image", "nasa_id": "../bad"}], "links": []},
            {"data": [{"media_type": "image", "nasa_id": "NOEXT"}], "links": [
                {"href": "https://images-assets.nasa.gov/image/NOEXT/NOEXT~orig", "rel": "canonical", "render": "image"}
            ]},
            "garbage"
        ]}});
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .expect(1)
            .mount(&server)
            .await;
        let provider = NasaProvider::with_base_url(server.uri());
        let page = provider.search(&query("space")).await.expect("search should succeed");
        assert!(page.items.is_empty());
        assert!(!page.has_more);
        assert_eq!(page.total, None);
        server.verify().await;

        for (status, expected) in [
            (429u16, "NASA Image Library is rate-limiting requests. Wait a minute and try again."),
            (503, "NASA Image Library is rate-limiting requests. Wait a minute and try again."),
            (400, "NASA Image Library rejected the search query. Try fewer or simpler terms."),
            (500, "NASA Image Library is temporarily unavailable. Try again later."),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/search"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let provider = NasaProvider::with_base_url(server.uri());
            let err = provider.search(&query("space")).await.unwrap_err();
            assert_eq!(err, expected, "status {status}");
        }
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let provider = NasaProvider::with_base_url(server.uri());
        let err = provider.search(&query("space")).await.unwrap_err();
        assert!(err.starts_with("NASA Image Library returned invalid data:"), "got: {err}");
    }
}
