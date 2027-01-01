//! Checks GitHub Releases for a newer app version.

use serde::{Deserialize, Serialize};

const RELEASES_PATH: &str = "/repos/hitman207/Rust-Live-Wallpaper-Studio/releases/latest";
const NETWORK_ERROR: &str =
    "Could not check for updates. Check your internet connection and try again.";
const PARSE_ERROR: &str = "Could not read the latest release information.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest_version: String,
    pub available: bool,
    pub url: String,
    pub published_at: Option<String>,
    pub notes: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    published_at: Option<String>,
    body: Option<String>,
}

fn normalize_tag(tag: &str) -> String {
    let trimmed = tag.trim();
    trimmed
        .strip_prefix(['v', 'V'])
        .unwrap_or(trimmed)
        .to_string()
}

fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let normalized = normalize_tag(raw);
    let core = normalized.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = match parts.next() {
        Some(part) => part.parse::<u64>().ok()?,
        None => 0,
    };
    let patch = match parts.next() {
        Some(part) => part.parse::<u64>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub async fn check_latest(
    http: &reqwest::Client,
    api_base: &str,
    current_version: &str,
) -> Result<UpdateCheck, String> {
    let url = format!("{}{}", api_base.trim_end_matches('/'), RELEASES_PATH);
    let response = http
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|_| NETWORK_ERROR.to_string())?;

    let status = response.status();
    if !status.is_success() {
        let mut message = format!(
            "Could not check for updates. GitHub returned HTTP {}.",
            status.as_u16()
        );
        if matches!(status.as_u16(), 403 | 429) {
            message.push_str(" GitHub may be rate-limiting requests; wait a few minutes and try again.");
        }
        return Err(message);
    }

    let release: Release = response.json().await.map_err(|_| PARSE_ERROR.to_string())?;
    let current = parse_version(current_version).ok_or_else(|| PARSE_ERROR.to_string())?;
    let latest = parse_version(&release.tag_name).ok_or_else(|| PARSE_ERROR.to_string())?;
    let notes = release
        .body
        .map(|body| body.trim().to_string())
        .filter(|body| !body.is_empty());

    Ok(UpdateCheck {
        current_version: normalize_tag(current_version),
        latest_version: normalize_tag(&release.tag_name),
        available: latest > current,
        url: release.html_url,
        published_at: release.published_at,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const RELEASE_PATH: &str = "/repos/hitman207/Rust-Live-Wallpaper-Studio/releases/latest";

    fn test_client() -> reqwest::Client {
        reqwest::Client::builder().https_only(false).build().unwrap()
    }

    async fn mount_release(server: &MockServer, status: u16, body: String) {
        Mock::given(method("GET"))
            .and(path(RELEASE_PATH))
            .and(header("accept", "application/vnd.github+json"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .expect(1)
            .mount(server)
            .await;
    }

    fn release_json(tag: &str, body: &str) -> String {
        json!({
            "tag_name": tag,
            "html_url": "https://github.com/hitman207/Rust-Live-Wallpaper-Studio/releases/tag/v0.5.0",
            "published_at": "2026-12-01T12:00:00Z",
            "body": body,
        })
        .to_string()
    }

    #[test]
    fn version_comparison_is_numeric() {
        assert!(parse_version("0.5.0") > parse_version("0.4.0"));
        assert_eq!(parse_version("v0.4.0"), parse_version("0.4.0"));
        assert_eq!(parse_version("V0.4.0"), parse_version("0.4.0"));
        assert!(parse_version("0.4.10") > parse_version("0.4.9"));
        assert_eq!(parse_version("0.4.0-beta.1"), parse_version("0.4.0"));
        assert_eq!(parse_version("0.4.0+build.7"), parse_version("0.4.0"));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("1"), Some((1, 0, 0)));
    }

    #[test]
    fn malformed_versions_are_rejected() {
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("v"), None);
        assert_eq!(parse_version("banana"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("0..1"), None);
    }

    #[tokio::test]
    async fn newer_release_is_available_and_mapped() {
        let server = MockServer::start().await;
        mount_release(
            &server,
            200,
            release_json("v0.5.0", "  Adds update checks.\nFixes things.  "),
        )
        .await;

        let check = check_latest(&test_client(), &server.uri(), "0.4.0")
            .await
            .expect("check should succeed");
        assert_eq!(
            check,
            UpdateCheck {
                current_version: "0.4.0".into(),
                latest_version: "0.5.0".into(),
                available: true,
                url: "https://github.com/hitman207/Rust-Live-Wallpaper-Studio/releases/tag/v0.5.0".into(),
                published_at: Some("2026-12-01T12:00:00Z".into()),
                notes: Some("Adds update checks.\nFixes things.".into()),
            }
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn same_version_is_not_available() {
        let server = MockServer::start().await;
        mount_release(&server, 200, release_json("v0.4.0", "Notes")).await;

        let check = check_latest(&test_client(), &server.uri(), "0.4.0")
            .await
            .expect("check should succeed");
        assert!(!check.available);
        assert_eq!(check.latest_version, "0.4.0");
        server.verify().await;
    }

    #[tokio::test]
    async fn blank_body_gives_no_notes() {
        let server = MockServer::start().await;
        mount_release(&server, 200, release_json("v0.5.0", "  \n\t ")).await;

        let check = check_latest(&test_client(), &server.uri(), "0.4.0")
            .await
            .expect("check should succeed");
        assert_eq!(check.notes, None);
        server.verify().await;
    }

    #[tokio::test]
    async fn server_error_includes_status() {
        let server = MockServer::start().await;
        mount_release(&server, 500, "oops".into()).await;

        let err = check_latest(&test_client(), &server.uri(), "0.4.0")
            .await
            .expect_err("500 should fail");
        assert!(err.contains("500"), "unexpected error: {err}");
        server.verify().await;
    }

    #[tokio::test]
    async fn rate_limit_error_mentions_status_and_hint() {
        let server = MockServer::start().await;
        mount_release(&server, 403, "rate limited".into()).await;

        let err = check_latest(&test_client(), &server.uri(), "0.4.0")
            .await
            .expect_err("403 should fail");
        assert!(err.contains("403"), "unexpected error: {err}");
        assert!(err.contains("rate-limiting"), "unexpected error: {err}");
        server.verify().await;
    }

    #[tokio::test]
    async fn invalid_json_is_friendly_error() {
        let server = MockServer::start().await;
        mount_release(&server, 200, "not json".into()).await;

        let err = check_latest(&test_client(), &server.uri(), "0.4.0")
            .await
            .expect_err("invalid JSON should fail");
        assert_eq!(err, PARSE_ERROR);
        server.verify().await;
    }

    #[tokio::test]
    async fn invalid_tag_is_friendly_error() {
        let server = MockServer::start().await;
        mount_release(&server, 200, release_json("nightly", "Notes")).await;

        let err = check_latest(&test_client(), &server.uri(), "0.4.0")
            .await
            .expect_err("invalid tag should fail");
        assert_eq!(err, PARSE_ERROR);
        server.verify().await;
    }
}
