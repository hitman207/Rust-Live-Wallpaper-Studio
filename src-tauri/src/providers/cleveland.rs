//! Cleveland Museum of Art Open Access static search provider (keyless, SFW, CC0 only).

use crate::models::{ProviderInfo, RemoteWallpaper, SearchPage, SearchQuery};
use crate::providers::{SearchFuture, USER_AGENT};
use serde_json::Value;

pub const DEFAULT_BASE_URL: &str = "https://openaccess-api.clevelandart.org";
const PAGE_SIZE: u32 = 24;
const FIELDS: &str = "id,accession_number,title,share_license_status,creators,images,url,creation_date";
const CC0_URL: &str = "https://creativecommons.org/publicdomain/zero/1.0/";

pub struct ClevelandProvider {
    client: reqwest::Client,
    base_url: String,
}

impl ClevelandProvider {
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
            .expect("could not build Cleveland test client");
        Self::with_client_and_base_url(client, base_url)
    }

    pub fn with_client_and_base_url(client: reqwest::Client, base_url: impl Into<String>) -> Self {
        Self {
            client,
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

impl crate::providers::Provider for ClevelandProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "cleveland".to_string(),
            name: "Cleveland Museum of Art".to_string(),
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
    (n > 0 && n <= u32::MAX as u64).then_some(n as u32)
}

fn parse_u64(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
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
    let Some(allowed) = crate::providers::allowed_download_hosts("cleveland") else {
        return false;
    };
    image_format(url).is_some()
        && allowed.iter().any(|name| name.eq_ignore_ascii_case(host))
}

fn image_url<'a>(item: &'a Value, key: &str) -> Option<&'a str> {
    let url = item.get("images")?.get(key)?.get("url")?.as_str()?.trim();
    valid_image_url(url).then_some(url)
}

fn artist_names(item: &Value) -> Option<String> {
    let creators = item.get("creators")?.as_array()?;
    let names: Vec<&str> = creators
        .iter()
        .filter_map(|creator| creator.get("name").and_then(Value::as_str))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn map_item(item: &Value, min_width: Option<u32>) -> Option<RemoteWallpaper> {
    if item.get("share_license_status").and_then(Value::as_str) != Some("CC0") {
        return None;
    }
    let id = item.get("id")?.as_u64().filter(|id| *id > 0)?;
    let print = item.get("images")?.get("print");
    let web = item.get("images")?.get("web");
    let print_url = image_url(item, "print");
    let web_url = image_url(item, "web");
    let full_url = print_url.or(web_url)?;
    let thumb_url = web_url.or(print_url)?;
    let full_meta = if print_url == Some(full_url) { print } else { web };
    let width = parse_positive_u32(full_meta.and_then(|meta| meta.get("width")));
    let height = parse_positive_u32(full_meta.and_then(|meta| meta.get("height")));
    if let Some(min) = min_width {
        if width.unwrap_or(0) < min {
            return None;
        }
    }
    let format = image_format(full_url)?;
    let file_size = parse_u64(full_meta.and_then(|meta| meta.get("filesize")));
    let title = item
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Cleveland artwork {id}"));
    let author = artist_names(item);
    let source_url = item
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
        .map(str::to_string)
        .or_else(|| {
            item.get("accession_number")
                .and_then(Value::as_str)
                .map(|accession| format!("https://clevelandart.org/art/{accession}"))
        })?;
    let credit_author = author.as_deref().unwrap_or("Cleveland Museum of Art");
    let credit_text = format!("{credit_author} · CC0 · Cleveland Museum of Art");
    Some(RemoteWallpaper {
        provider: "cleveland".to_string(),
        remote_id: id.to_string(),
        title,
        thumb_url: thumb_url.to_string(),
        full_url: full_url.to_string(),
        width,
        height,
        file_size,
        format: format.to_string(),
        source_url,
        author,
        license: Some("CC0".to_string()),
        license_url: Some(CC0_URL.to_string()),
        credit_text: Some(credit_text),
    })
}

impl ClevelandProvider {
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
        let skip = (page - 1).saturating_mul(PAGE_SIZE);
        let params: Vec<(&str, String)> = vec![
            ("q", text.to_string()),
            ("limit", PAGE_SIZE.to_string()),
            ("skip", skip.to_string()),
            ("cc0", "1".to_string()),
            ("has_image", "1".to_string()),
            ("fields", FIELDS.to_string()),
        ];
        let response = self
            .client
            .get(format!("{}/api/artworks/", self.base_url))
            .query(&params)
            .send()
            .await
            .map_err(|e| format!("Could not reach Cleveland Museum of Art: {e}"))?;
        let status = response.status().as_u16();
        if status == 429 || status == 503 {
            return Err("Cleveland Museum of Art is rate-limiting requests. Wait a minute and try again.".to_string());
        }
        if status == 400 || status == 422 {
            return Err("Cleveland Museum of Art rejected the search query. Try fewer or simpler terms.".to_string());
        }
        if !response.status().is_success() {
            return Err("Cleveland Museum of Art is temporarily unavailable. Try again later.".to_string());
        }
        let body: Value = response
            .json()
            .await
            .map_err(|e| format!("Cleveland Museum of Art returned invalid data: {e}"))?;
        let entries = body["data"].as_array().cloned().unwrap_or_default();
        let items = entries
            .iter()
            .filter_map(|entry| map_item(entry, query.min_width))
            .collect();
        let total = parse_u64(Some(&body["info"]["total"]))
            .and_then(|n| u32::try_from(n).ok());
        let has_more = match total {
            Some(total) => skip.saturating_add(entries.len() as u32) < total,
            None => entries.len() >= PAGE_SIZE as usize,
        };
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

    fn artwork() -> Value {
        json!({
            "id": 147016,
            "accession_number": "1972.47",
            "title": "Virgin and Child in a Landscape",
            "share_license_status": "CC0",
            "url": "https://clevelandart.org/art/1972.47",
            "creators": [{"name": "Jan Gossaert"}, {"name": "Anonymous Landscape Painter"}],
            "images": {
                "web": {
                    "url": "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_web.jpg",
                    "width": "778", "height": "893", "filesize": "564008"
                },
                "print": {
                    "url": "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_print.jpg",
                    "width": "1536", "height": "1931", "filesize": "2639784"
                },
                "full": {
                    "url": "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_full.tif",
                    "width": "1536", "height": "1931", "filesize": "8901324"
                }
            }
        })
    }

    #[test]
    fn info_matches_contract() {
        let info = ClevelandProvider::new(reqwest::Client::new()).info();
        assert_eq!(info.id, "cleveland");
        assert_eq!(info.name, "Cleveland Museum of Art");
        assert!(info.static_only);
        assert_eq!(info.filters, vec!["minWidth"]);
        assert!(!info.requires_credentials);
    }

    #[tokio::test]
    async fn search_maps_print_and_web_images() {
        let server = MockServer::start().await;
        let body = json!({"info": {"total": 1594}, "data": [artwork()]});
        Mock::given(method("GET"))
            .and(path("/api/artworks/"))
            .and(query_param("q", "landscape"))
            .and(query_param("limit", "24"))
            .and(query_param("skip", "24"))
            .and(query_param("cc0", "1"))
            .and(query_param("has_image", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .expect(1)
            .mount(&server)
            .await;

        let provider = ClevelandProvider::with_base_url(server.uri());
        let page = provider
            .search(&SearchQuery { page: 2, ..query(" landscape ") })
            .await
            .expect("search should succeed");
        assert_eq!(page.page, 2);
        assert!(page.has_more);
        assert_eq!(page.total, Some(1594));
        let item = &page.items[0];
        assert_eq!(item.provider, "cleveland");
        assert_eq!(item.remote_id, "147016");
        assert_eq!(item.full_url, "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_print.jpg");
        assert_eq!(item.thumb_url, "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_web.jpg");
        assert_eq!(item.width, Some(1536));
        assert_eq!(item.height, Some(1931));
        assert_eq!(item.file_size, Some(2639784));
        assert_eq!(item.format, "jpg");
        assert_eq!(item.author.as_deref(), Some("Jan Gossaert, Anonymous Landscape Painter"));
        assert_eq!(item.license.as_deref(), Some("CC0"));
        assert_eq!(item.source_url, "https://clevelandart.org/art/1972.47");
        server.verify().await;
    }

    #[tokio::test]
    async fn search_drops_non_cc0_and_bad_hosts() {
        let mut non_cc0 = artwork();
        non_cc0["id"] = json!(2);
        non_cc0["share_license_status"] = json!("Copyrighted");
        let mut foreign = artwork();
        foreign["id"] = json!(3);
        foreign["images"]["print"]["url"] = json!("https://evil.example/a.jpg");
        foreign["images"]["web"]["url"] = json!("https://evil.example/b.jpg");
        let mut narrow = artwork();
        narrow["id"] = json!(4);
        narrow["images"]["print"]["width"] = json!("800");
        let body = json!({"info": {"total": 3}, "data": [non_cc0, foreign, narrow]});
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/artworks/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&server)
            .await;
        let provider = ClevelandProvider::with_base_url(server.uri());
        let page = provider
            .search(&SearchQuery { min_width: Some(1920), ..query("art") })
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
        let provider = ClevelandProvider::with_base_url(server.uri());
        let page = provider.search(&query(" ")).await.expect("search should succeed");
        assert!(page.items.is_empty());
        server.verify().await;
    }

    #[tokio::test]
    async fn search_skips_tiff_print_and_handles_pagination_edges() {
        let server = MockServer::start().await;
        let mut tiff_print = artwork();
        tiff_print["id"] = json!(11);
        tiff_print["images"]["print"]["url"] =
            json!("https://openaccess-cdn.clevelandart.org/1972.47/1972.47_print.tif");
        let body = json!({"info": {"total": "1594"}, "data": [tiff_print]});
        Mock::given(method("GET"))
            .and(path("/api/artworks/"))
            .and(query_param("skip", "0"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .expect(1)
            .mount(&server)
            .await;
        let provider = ClevelandProvider::with_base_url(server.uri());
        let page = provider.search(&query("art")).await.expect("search should succeed");
        assert_eq!(page.total, Some(1594));
        assert!(page.has_more);
        let item = &page.items[0];
        assert_eq!(item.full_url, "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_web.jpg");
        assert_eq!(item.thumb_url, "https://openaccess-cdn.clevelandart.org/1972.47/1972.47_web.jpg");
        assert_eq!(item.format, "jpg");
        assert_eq!(item.width, Some(778));
        assert_eq!(item.height, Some(893));
        assert_eq!(item.file_size, Some(564008));
        server.verify().await;

        let short = MockServer::start().await;
        let body = json!({"data": [artwork()]});
        Mock::given(method("GET"))
            .and(path("/api/artworks/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.to_string()))
            .mount(&short)
            .await;
        let provider = ClevelandProvider::with_base_url(short.uri());
        let page = provider.search(&query("art")).await.expect("search should succeed");
        assert_eq!(page.total, None);
        assert!(!page.has_more);
        let page = provider
            .search(&SearchQuery { page: u32::MAX, ..query("art") })
            .await
            .expect("huge page must not overflow");
        assert_eq!(page.page, u32::MAX);
        assert!(!page.has_more);
    }

    #[tokio::test]
    async fn search_maps_http_errors_and_malformed_json() {
        for (status, expected) in [
            (429u16, "Cleveland Museum of Art is rate-limiting requests. Wait a minute and try again."),
            (503, "Cleveland Museum of Art is rate-limiting requests. Wait a minute and try again."),
            (400, "Cleveland Museum of Art rejected the search query. Try fewer or simpler terms."),
            (500, "Cleveland Museum of Art is temporarily unavailable. Try again later."),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/api/artworks/"))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
            let provider = ClevelandProvider::with_base_url(server.uri());
            let err = provider.search(&query("art")).await.unwrap_err();
            assert_eq!(err, expected, "status {status}");
        }
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/artworks/"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        let provider = ClevelandProvider::with_base_url(server.uri());
        let err = provider.search(&query("art")).await.unwrap_err();
        assert!(err.starts_with("Cleveland Museum of Art returned invalid data:"), "got: {err}");
    }
}
