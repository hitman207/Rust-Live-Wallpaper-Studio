//! Static remote wallpaper providers.
//!
//! Providers are stateless search adapters over a shared `reqwest::Client`.
//! They deliberately expose a boxed-future `search` so the trait stays
//! dyn-compatible (`Vec<Box<dyn Provider>>`) without requiring the
//! `async-trait` crate, which is not a direct dependency of this crate.

pub mod cleveland;
pub mod danbooru;
pub mod e621;
pub mod gelbooru;
pub mod nasa;
pub mod pixabay;
pub mod rule34;
pub mod safety;
pub mod unsplash;
pub mod wallhaven;
pub mod wikimedia;
pub mod yandere;

use crate::models::{ProviderInfo, SearchPage, SearchQuery};
use std::future::Future;
use std::pin::Pin;

pub use cleveland::ClevelandProvider;
pub use danbooru::DanbooruProvider;
pub use e621::E621Provider;
pub use gelbooru::GelbooruProvider;
pub use nasa::NasaProvider;
pub use pixabay::PixabayProvider;
pub use rule34::Rule34Provider;
pub use unsplash::UnsplashProvider;
pub use wallhaven::WallhavenProvider;
pub use wikimedia::WikimediaProvider;
pub use yandere::YandereProvider;

/// User-Agent sent with every provider request.
pub(crate) const USER_AGENT: &str = "WallpaperStudio/0.1 (personal desktop wallpaper app)";

/// A boxed future, equivalent to what `#[async_trait]` would generate.
pub type SearchFuture<'a> =
    Pin<Box<dyn Future<Output = Result<SearchPage, String>> + Send + 'a>>;

/// A boxed future for provider work that must happen before a download starts.
pub type PrepareDownloadFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// A static wallpaper search provider.
pub trait Provider: Send + Sync {
    fn info(&self) -> ProviderInfo;
    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a>;

    /// Optional provider-specific hook (for example, Unsplash download tracking).
    fn prepare_download<'a>(&'a self, _remote_id: &'a str) -> PrepareDownloadFuture<'a> {
        Box::pin(async { Ok(()) })
    }
}

/// Build the static providers over a shared HTTP client.
pub fn registry(
    client: reqwest::Client,
    credentials: crate::credentials::Credentials,
) -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(WallhavenProvider::new(client.clone(), credentials.clone())),
        Box::new(WikimediaProvider::new(client.clone())),
        Box::new(NasaProvider::new(client.clone())),
        Box::new(ClevelandProvider::new(client.clone())),
        Box::new(UnsplashProvider::new(client.clone(), credentials.clone())),
        Box::new(PixabayProvider::new(client.clone(), credentials.clone())),
        Box::new(DanbooruProvider::new(client.clone(), credentials.clone())),
        Box::new(E621Provider::new(client.clone(), credentials.clone())),
        Box::new(YandereProvider::new(client.clone(), credentials.clone())),
        Box::new(GelbooruProvider::new(credentials.clone())),
        Box::new(Rule34Provider::new(credentials)),
    ]
}

/// Hosts allowed to serve downloaded image bytes for a provider.
pub fn allowed_download_hosts(provider: &str) -> Option<&'static [&'static str]> {
    match provider {
        "wallhaven" => Some(&["w.wallhaven.cc"]),
        "wikimedia" => Some(&["upload.wikimedia.org"]),
        "nasa" => Some(&["images-assets.nasa.gov"]),
        "cleveland" => Some(&["openaccess-cdn.clevelandart.org"]),
        "unsplash" => Some(&["images.unsplash.com"]),
        "pixabay" => Some(&["pixabay.com", "cdn.pixabay.com"]),
        "danbooru" => Some(&["cdn.donmai.us"]),
        "e621" => Some(&["static1.e621.net", "static.e621.net"]),
        "yandere" => Some(&["files.yande.re", "assets.yande.re"]),
        "gelbooru" => Some(&[
            "img.gelbooru.com",
            "img1.gelbooru.com",
            "img2.gelbooru.com",
            "img3.gelbooru.com",
            "img4.gelbooru.com",
        ]),
        "rule34" => Some(&[
            "wimg.rule34.xxx",
            "himg.rule34.xxx",
            "us.rule34.xxx",
            "img.rule34.xxx",
            "rule34.xxx",
        ]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_download_hosts_match_contract() {
        assert_eq!(allowed_download_hosts("wallhaven"), Some(&["w.wallhaven.cc"][..]));
        assert_eq!(allowed_download_hosts("wikimedia"), Some(&["upload.wikimedia.org"][..]));
        assert_eq!(allowed_download_hosts("nasa"), Some(&["images-assets.nasa.gov"][..]));
        assert_eq!(
            allowed_download_hosts("cleveland"),
            Some(&["openaccess-cdn.clevelandart.org"][..])
        );
        assert_eq!(allowed_download_hosts("unsplash"), Some(&["images.unsplash.com"][..]));
        assert_eq!(
            allowed_download_hosts("pixabay"),
            Some(&["pixabay.com", "cdn.pixabay.com"][..])
        );
        assert_eq!(allowed_download_hosts("danbooru"), Some(&["cdn.donmai.us"][..]));
        assert_eq!(
            allowed_download_hosts("e621"),
            Some(&["static1.e621.net", "static.e621.net"][..])
        );
        assert_eq!(
            allowed_download_hosts("yandere"),
            Some(&["files.yande.re", "assets.yande.re"][..])
        );
        assert_eq!(
            allowed_download_hosts("gelbooru"),
            Some(&[
                "img.gelbooru.com",
                "img1.gelbooru.com",
                "img2.gelbooru.com",
                "img3.gelbooru.com",
                "img4.gelbooru.com",
            ][..])
        );
        assert_eq!(
            allowed_download_hosts("rule34"),
            Some(&[
                "wimg.rule34.xxx",
                "himg.rule34.xxx",
                "us.rule34.xxx",
                "img.rule34.xxx",
                "rule34.xxx",
            ][..])
        );
        assert_eq!(allowed_download_hosts("pexels"), None);
        assert_eq!(allowed_download_hosts(""), None);
    }

    #[test]
    fn registry_has_eleven_static_providers_in_order() {
        let providers = registry(
            reqwest::Client::new(),
            crate::credentials::Credentials::in_memory(),
        );
        assert_eq!(providers.len(), 11);
        let infos: Vec<ProviderInfo> = providers.iter().map(|p| p.info()).collect();
        let ids: Vec<&str> = infos.iter().map(|info| info.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "wallhaven",
                "wikimedia",
                "nasa",
                "cleveland",
                "unsplash",
                "pixabay",
                "danbooru",
                "e621",
                "yandere",
                "gelbooru",
                "rule34",
            ]
        );
        assert!(infos.iter().all(|info| info.static_only));
        assert_eq!(infos[0].id, "wallhaven");
        assert_eq!(infos[0].name, "Wallhaven");
        assert_eq!(infos[0].filters, vec!["minWidth", "aspect", "sort"]);
        assert!(!infos[0].requires_credentials);
        assert_eq!(infos[1].id, "wikimedia");
        assert_eq!(infos[1].name, "Wikimedia Commons");
        assert_eq!(infos[1].filters, vec!["minWidth"]);
        assert!(!infos[1].requires_credentials);
        assert_eq!(infos[2].id, "nasa");
        assert_eq!(infos[2].name, "NASA Image Library");
        assert!(!infos[2].requires_credentials);
        assert_eq!(infos[3].id, "cleveland");
        assert_eq!(infos[3].name, "Cleveland Museum of Art");
        assert!(!infos[3].requires_credentials);
        assert_eq!(infos[4].id, "unsplash");
        assert_eq!(infos[4].name, "Unsplash");
        assert!(infos[4].requires_credentials);
        assert_eq!(infos[5].id, "pixabay");
        assert_eq!(infos[5].name, "Pixabay");
        assert!(infos[5].requires_credentials);
        for info in &infos[6..] {
            assert!(info.filters.contains(&"nsfw".to_string()), "{} must be NSFW", info.id);
            assert!(info.requires_credentials, "{} must require credentials", info.id);
        }
        assert_eq!(infos[8].id, "yandere");
        assert_eq!(infos[8].name, "yande.re");
        assert_eq!(infos[9].id, "gelbooru");
        assert_eq!(infos[9].name, "Gelbooru");
        assert_eq!(infos[10].id, "rule34");
        assert_eq!(infos[10].name, "Rule34");
    }

    #[test]
    fn provider_info_serializes_requires_credentials_as_camel_case() {
        let providers = registry(
            reqwest::Client::new(),
            crate::credentials::Credentials::in_memory(),
        );
        for provider in &providers {
            let info = provider.info();
            let json = serde_json::to_value(&info).unwrap();
            assert_eq!(json["id"], info.id);
            assert_eq!(json["staticOnly"], true);
            assert_eq!(json["requiresCredentials"], info.requires_credentials);
            assert!(json.get("requires_credentials").is_none());
            assert!(json.get("static_only").is_none());
        }
    }
}
