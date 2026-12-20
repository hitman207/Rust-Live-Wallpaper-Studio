//! Static remote wallpaper providers.
//!
//! Both providers are stateless search adapters over a shared `reqwest::Client`.
//! They deliberately expose a boxed-future `search` so the trait stays
//! dyn-compatible (`Vec<Box<dyn Provider>>`) without requiring the
//! `async-trait` crate, which is not a direct dependency of this crate.

pub mod wallhaven;
pub mod wikimedia;

use crate::models::{ProviderInfo, SearchPage, SearchQuery};
use std::future::Future;
use std::pin::Pin;

pub use wallhaven::WallhavenProvider;
pub use wikimedia::WikimediaProvider;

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

/// Build the two static providers over a shared HTTP client.
pub fn registry(client: reqwest::Client) -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(WallhavenProvider::new(client.clone())),
        Box::new(WikimediaProvider::new(client)),
    ]
}

/// Hosts allowed to serve downloaded image bytes for a provider.
pub fn allowed_download_hosts(provider: &str) -> Option<&'static [&'static str]> {
    match provider {
        "wallhaven" => Some(&["w.wallhaven.cc"]),
        "wikimedia" => Some(&["upload.wikimedia.org"]),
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
        assert_eq!(allowed_download_hosts("pexels"), None);
        assert_eq!(allowed_download_hosts(""), None);
    }

    #[test]
    fn registry_has_exactly_two_static_providers() {
        let providers = registry(reqwest::Client::new());
        assert_eq!(providers.len(), 2);
        let infos: Vec<ProviderInfo> = providers.iter().map(|p| p.info()).collect();
        assert_eq!(infos[0].id, "wallhaven");
        assert_eq!(infos[0].name, "Wallhaven");
        assert!(infos[0].static_only);
        assert_eq!(infos[0].filters, vec!["minWidth", "aspect", "sort"]);
        assert_eq!(infos[1].id, "wikimedia");
        assert_eq!(infos[1].name, "Wikimedia Commons");
        assert!(infos[1].static_only);
        assert_eq!(infos[1].filters, vec!["minWidth"]);
    }
}
