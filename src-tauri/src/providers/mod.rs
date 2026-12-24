//! Static remote wallpaper providers.
//!
//! Providers are stateless search adapters over a shared `reqwest::Client`.
//! They deliberately expose a boxed-future `search` so the trait stays
//! dyn-compatible (`Vec<Box<dyn Provider>>`) without requiring the
//! `async-trait` crate, which is not a direct dependency of this crate.

pub mod danbooru;
pub mod e621;
pub mod gelbooru;
pub mod rule34;
pub mod safety;
pub mod wallhaven;
pub mod wikimedia;
pub mod yandere;

use crate::models::{ProviderInfo, SearchPage, SearchQuery};
use std::future::Future;
use std::pin::Pin;

pub use danbooru::DanbooruProvider;
pub use e621::E621Provider;
pub use gelbooru::GelbooruProvider;
pub use rule34::Rule34Provider;
pub use wallhaven::WallhavenProvider;
pub use wikimedia::WikimediaProvider;
pub use yandere::YandereProvider;

/// User-Agent sent with every provider request.
pub(crate) const USER_AGENT: &str = "WallpaperStudio/0.1 (personal desktop wallpaper app)";

/// A boxed future, equivalent to what `#[async_trait]` would generate.
pub type SearchFuture<'a> =
    Pin<Box<dyn Future<Output = Result<SearchPage, String>> + Send + 'a>>;

/// A static wallpaper search provider.
pub trait Provider: Send + Sync {
    fn info(&self) -> ProviderInfo;
    fn search<'a>(&'a self, query: &'a SearchQuery) -> SearchFuture<'a>;
}

/// Build the static providers over a shared HTTP client.
pub fn registry(
    client: reqwest::Client,
    credentials: crate::credentials::Credentials,
) -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(WallhavenProvider::new(client.clone(), credentials.clone())),
        Box::new(WikimediaProvider::new(client.clone())),
        Box::new(DanbooruProvider::new(client.clone(), credentials.clone())),
        Box::new(E621Provider::new(client.clone(), credentials.clone())),
        Box::new(YandereProvider::new(client.clone())),
        Box::new(GelbooruProvider::new(credentials.clone())),
        Box::new(Rule34Provider::new(credentials)),
    ]
}

/// Hosts allowed to serve downloaded image bytes for a provider.
pub fn allowed_download_hosts(provider: &str) -> Option<&'static [&'static str]> {
    match provider {
        "wallhaven" => Some(&["w.wallhaven.cc"]),
        "wikimedia" => Some(&["upload.wikimedia.org"]),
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
    fn registry_has_seven_static_providers_in_order() {
        let providers = registry(
            reqwest::Client::new(),
            crate::credentials::Credentials::in_memory(),
        );
        assert_eq!(providers.len(), 7);
        let infos: Vec<ProviderInfo> = providers.iter().map(|p| p.info()).collect();
        let ids: Vec<&str> = infos.iter().map(|info| info.id.as_str()).collect();
        assert_eq!(
            ids,
            vec!["wallhaven", "wikimedia", "danbooru", "e621", "yandere", "gelbooru", "rule34"]
        );
        assert!(infos.iter().all(|info| info.static_only));
        assert_eq!(infos[0].id, "wallhaven");
        assert_eq!(infos[0].name, "Wallhaven");
        assert_eq!(infos[0].filters, vec!["minWidth", "aspect", "sort"]);
        assert!(!infos[0].filters.contains(&"nsfw".to_string()));
        assert_eq!(infos[1].id, "wikimedia");
        assert_eq!(infos[1].name, "Wikimedia Commons");
        assert_eq!(infos[1].filters, vec!["minWidth"]);
        assert!(!infos[1].filters.contains(&"nsfw".to_string()));
        for info in &infos[2..] {
            assert!(info.filters.contains(&"nsfw".to_string()), "{} must be NSFW", info.id);
        }
        assert_eq!(infos[5].id, "gelbooru");
        assert_eq!(infos[5].name, "Gelbooru");
        assert_eq!(infos[6].id, "rule34");
        assert_eq!(infos[6].name, "Rule34");
    }
}
