//! Shared data-transfer objects between the Rust core and the WebView UI.
//!
//! Structs serialize to `camelCase` so TypeScript can use them directly.
//! Enums use the wire representations fixed by the Shared Contracts.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperKind {
    Image,
    Live,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Local,
    Wallhaven,
    Wikimedia,
    Nasa,
    Cleveland,
    Unsplash,
    Pixabay,
    Danbooru,
    E621,
    Yandere,
    Gelbooru,
    Rule34,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Appearance {
    Darkroom,
    Moodboard,
    MoodboardDark,
    Midnight,
    Sage,
    Blush,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    Terracotta,
    Amber,
    Forest,
    Ocean,
    Plum,
    Rose,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Moodboard,
    Sidebar,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LibraryFilter {
    All,
    Local,
    Downloaded,
    Favorites,
    Live,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum AspectFilter {
    #[serde(rename = "any")]
    Any,
    #[serde(rename = "16x9")]
    Ratio16x9,
    #[serde(rename = "16x10")]
    Ratio16x10,
    #[serde(rename = "21x9")]
    Ratio21x9,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum SortOrder {
    Relevance,
    Latest,
    Popular,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum DownloadState {
    Queued,
    Downloading,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LivePhase {
    Idle,
    Starting,
    Playing,
    PausedFullscreen,
    PausedBattery,
    PausedUser,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum DesktopMode {
    None,
    Static,
    Live,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Wallpaper {
    pub id: String,
    pub kind: WallpaperKind,
    pub title: String,
    pub path: String,
    pub thumb_path: Option<String>,
    pub file_name: String,
    pub format: String,
    pub file_size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub favorite: bool,
    pub origin: Origin,
    pub accent_color: Option<String>,
    pub source_id: Option<String>,
    pub source_url: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub license_url: Option<String>,
    pub credit_text: Option<String>,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteWallpaper {
    pub provider: String,
    pub remote_id: String,
    pub title: String,
    pub thumb_url: String,
    pub full_url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub file_size: Option<u64>,
    pub format: String,
    pub source_url: String,
    pub author: Option<String>,
    pub license: Option<String>,
    pub license_url: Option<String>,
    pub credit_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    pub page: u32,
    pub min_width: Option<u32>,
    pub aspect: AspectFilter,
    pub sort: SortOrder,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub items: Vec<RemoteWallpaper>,
    pub page: u32,
    pub has_more: bool,
    pub total: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub static_only: bool,
    pub filters: Vec<String>,
    pub requires_credentials: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSkip {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: Vec<Wallpaper>,
    pub skipped: Vec<ImportSkip>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEvent {
    pub task_id: String,
    pub provider: String,
    pub remote_id: String,
    pub title: String,
    pub received: u64,
    pub total: Option<u64>,
    pub state: DownloadState,
    pub error: Option<String>,
    pub wallpaper_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryCounts {
    pub all: u32,
    pub local: u32,
    pub downloaded: u32,
    pub favorites: u32,
    pub live: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub appearance: Appearance,
    pub pause_on_fullscreen: bool,
    pub pause_on_battery: bool,
    /// Missing in older persisted settings files; defaults to false.
    #[serde(default)]
    pub nsfw_enabled: bool,
    /// Missing in older persisted settings files; `None` uses the theme's default accent.
    #[serde(default)]
    pub accent: Option<Accent>,
    /// Missing in older persisted settings files; defaults to the top-navigation layout.
    #[serde(default)]
    pub layout: Layout,
    /// Missing in older persisted settings files; defaults to false.
    #[serde(default)]
    pub launch_on_startup: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AutoRotationSource {
    Favorites,
    Selected,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AutoRotationConfig {
    pub enabled: bool,
    pub interval_hours: u32,
    pub source: AutoRotationSource,
    pub selected_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AutoRotationState {
    pub enabled: bool,
    pub interval_hours: u32,
    pub source: AutoRotationSource,
    pub selected_ids: Vec<String>,
    pub next_change_at: Option<i64>,
    pub last_changed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatus {
    pub phase: LivePhase,
    pub wallpaper_id: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopState {
    pub mode: DesktopMode,
    pub static_wallpaper_id: Option<String>,
    pub live: LiveStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub library_root: String,
    pub db_path: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance::Darkroom
    }
}

impl Default for Layout {
    fn default() -> Self {
        Layout::Moodboard
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            appearance: Appearance::Darkroom,
            pause_on_fullscreen: true,
            pause_on_battery: false,
            nsfw_enabled: false,
            accent: None,
            layout: Layout::Moodboard,
            launch_on_startup: false,
        }
    }
}

impl Default for AutoRotationSource {
    fn default() -> Self {
        AutoRotationSource::Favorites
    }
}

impl Default for AutoRotationState {
    fn default() -> Self {
        AutoRotationState {
            enabled: false,
            interval_hours: 24,
            source: AutoRotationSource::Favorites,
            selected_ids: Vec::new(),
            next_change_at: None,
            last_changed_at: None,
        }
    }
}

impl Default for LiveStatus {
    fn default() -> Self {
        LiveStatus {
            phase: LivePhase::Idle,
            wallpaper_id: None,
            title: None,
            message: None,
        }
    }
}

impl fmt::Display for WallpaperKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            WallpaperKind::Image => "image",
            WallpaperKind::Live => "live",
        })
    }
}

impl FromStr for WallpaperKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "image" => Ok(WallpaperKind::Image),
            "live" => Ok(WallpaperKind::Live),
            other => Err(format!("unknown wallpaper kind: {other}")),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Origin::Local => "local",
            Origin::Wallhaven => "wallhaven",
            Origin::Wikimedia => "wikimedia",
            Origin::Nasa => "nasa",
            Origin::Cleveland => "cleveland",
            Origin::Unsplash => "unsplash",
            Origin::Pixabay => "pixabay",
            Origin::Danbooru => "danbooru",
            Origin::E621 => "e621",
            Origin::Yandere => "yandere",
            Origin::Gelbooru => "gelbooru",
            Origin::Rule34 => "rule34",
        };
        f.write_str(text)
    }
}

impl FromStr for Origin {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "local" => Ok(Origin::Local),
            "wallhaven" => Ok(Origin::Wallhaven),
            "wikimedia" => Ok(Origin::Wikimedia),
            "nasa" => Ok(Origin::Nasa),
            "cleveland" => Ok(Origin::Cleveland),
            "unsplash" => Ok(Origin::Unsplash),
            "pixabay" => Ok(Origin::Pixabay),
            "danbooru" => Ok(Origin::Danbooru),
            "e621" => Ok(Origin::E621),
            "yandere" => Ok(Origin::Yandere),
            "gelbooru" => Ok(Origin::Gelbooru),
            "rule34" => Ok(Origin::Rule34),
            other => Err(format!("unknown wallpaper origin: {other}")),
        }
    }
}

impl fmt::Display for Appearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Appearance::Darkroom => "darkroom",
            Appearance::Moodboard => "moodboard",
            Appearance::MoodboardDark => "moodboard-dark",
            Appearance::Midnight => "midnight",
            Appearance::Sage => "sage",
            Appearance::Blush => "blush",
        };
        f.write_str(text)
    }
}

impl FromStr for Appearance {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "darkroom" => Ok(Appearance::Darkroom),
            "moodboard" => Ok(Appearance::Moodboard),
            "moodboard-dark" => Ok(Appearance::MoodboardDark),
            "midnight" => Ok(Appearance::Midnight),
            "sage" => Ok(Appearance::Sage),
            "blush" => Ok(Appearance::Blush),
            other => Err(format!("unknown appearance: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_contract() {
        assert_eq!(Settings::default(), Settings {
            appearance: Appearance::Darkroom,
            pause_on_fullscreen: true,
            pause_on_battery: false,
            nsfw_enabled: false,
            accent: None,
            layout: Layout::Moodboard,
            launch_on_startup: false,
        });
        assert_eq!(LiveStatus::default(), LiveStatus {
            phase: LivePhase::Idle,
            wallpaper_id: None,
            title: None,
            message: None,
        });
    }

    #[test]
    fn enum_wire_formats_match_contract() {
        assert_eq!(serde_json::to_string(&WallpaperKind::Image).unwrap(), "\"image\"");
        assert_eq!(serde_json::to_string(&Origin::Wikimedia).unwrap(), "\"wikimedia\"");
        for origin in [
            Origin::Gelbooru,
            Origin::Rule34,
            Origin::Wallhaven,
            Origin::Nasa,
            Origin::Cleveland,
            Origin::Unsplash,
            Origin::Pixabay,
            Origin::Danbooru,
            Origin::E621,
            Origin::Yandere,
            Origin::Local,
        ] {
            let wire = serde_json::to_string(&origin).unwrap();
            let text = wire.trim_matches('"');
            assert_eq!(text.parse::<Origin>().unwrap(), origin);
            assert_eq!(serde_json::from_str::<Origin>(&wire).unwrap(), origin);
            assert_eq!(origin.to_string(), text);
        }
        assert_eq!(serde_json::to_string(&Origin::Gelbooru).unwrap(), "\"gelbooru\"");
        assert_eq!(serde_json::to_string(&Origin::Rule34).unwrap(), "\"rule34\"");
        assert_eq!(serde_json::to_string(&Origin::Nasa).unwrap(), "\"nasa\"");
        assert_eq!(serde_json::to_string(&Origin::Cleveland).unwrap(), "\"cleveland\"");
        assert_eq!(serde_json::to_string(&Origin::Unsplash).unwrap(), "\"unsplash\"");
        assert_eq!(serde_json::to_string(&Origin::Pixabay).unwrap(), "\"pixabay\"");
        assert_eq!(serde_json::to_string(&AspectFilter::Ratio16x9).unwrap(), "\"16x9\"");
        assert_eq!(serde_json::to_string(&AspectFilter::Ratio21x9).unwrap(), "\"21x9\"");
        assert_eq!(serde_json::to_string(&LivePhase::PausedFullscreen).unwrap(), "\"paused_fullscreen\"");
        assert_eq!(serde_json::to_string(&DesktopMode::None).unwrap(), "\"none\"");
        assert_eq!(serde_json::to_string(&Appearance::MoodboardDark).unwrap(), "\"moodboard-dark\"");
        for appearance in [
            Appearance::Darkroom,
            Appearance::Moodboard,
            Appearance::MoodboardDark,
            Appearance::Midnight,
            Appearance::Sage,
            Appearance::Blush,
        ] {
            let wire = serde_json::to_string(&appearance).unwrap();
            let text = wire.trim_matches('"');
            assert_eq!(text.parse::<Appearance>().unwrap(), appearance);
            assert_eq!(serde_json::from_str::<Appearance>(&wire).unwrap(), appearance);
            assert_eq!(appearance.to_string(), text);
        }
        for accent in [
            Accent::Terracotta,
            Accent::Amber,
            Accent::Forest,
            Accent::Ocean,
            Accent::Plum,
            Accent::Rose,
        ] {
            let wire = serde_json::to_string(&accent).unwrap();
            assert_eq!(serde_json::from_str::<Accent>(&wire).unwrap(), accent);
        }
        assert_eq!(serde_json::to_string(&Layout::Moodboard).unwrap(), "\"moodboard\"");
        assert_eq!(serde_json::to_string(&Layout::Sidebar).unwrap(), "\"sidebar\"");
    }

    #[test]
    fn settings_reject_unknown_appearance() {
        let bad = r#"{"appearance":"neon","pauseOnFullscreen":true,"pauseOnBattery":false}"#;
        assert!(serde_json::from_str::<Settings>(bad).is_err());
    }

    #[test]
    fn settings_default_nsfw_enabled_false_and_old_json_is_missing_field_safe() {
        assert!(!Settings::default().nsfw_enabled);
        let old = r#"{"appearance":"darkroom","pauseOnFullscreen":true,"pauseOnBattery":false}"#;
        let parsed: Settings = serde_json::from_str(old).unwrap();
        assert!(!parsed.nsfw_enabled);
        assert_eq!(parsed, Settings::default());
    }

    #[test]
    fn settings_nsfw_enabled_camel_case_roundtrip() {
        let settings = Settings {
            nsfw_enabled: true,
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"nsfwEnabled\":true"));
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    }

    #[test]
    fn settings_accent_roundtrip_and_invalid_values_rejected() {
        let settings = Settings {
            appearance: Appearance::MoodboardDark,
            accent: Some(Accent::Ocean),
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"accent\":\"ocean\""));
        assert!(json.contains("\"appearance\":\"moodboard-dark\""));
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);

        let bad_accent = r#"{"appearance":"moodboard","pauseOnFullscreen":true,"pauseOnBattery":false,"accent":"neon"}"#;
        assert!(serde_json::from_str::<Settings>(bad_accent).is_err());
        let old = r#"{"appearance":"moodboard","pauseOnFullscreen":true,"pauseOnBattery":false}"#;
        assert_eq!(serde_json::from_str::<Settings>(old).unwrap().accent, None);
    }

    #[test]
    fn settings_launch_on_startup_defaults_false_and_roundtrips() {
        assert!(!Settings::default().launch_on_startup);
        let old = r#"{"appearance":"darkroom","pauseOnFullscreen":true,"pauseOnBattery":false}"#;
        assert!(!serde_json::from_str::<Settings>(old).unwrap().launch_on_startup);

        let settings = Settings {
            launch_on_startup: true,
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"launchOnStartup\":true"));
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    }

    #[test]
    fn settings_layout_roundtrip_and_invalid_values_rejected() {
        let settings = Settings {
            layout: Layout::Sidebar,
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"layout\":\"sidebar\""));
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);

        let old = r#"{"appearance":"moodboard","pauseOnFullscreen":true,"pauseOnBattery":false}"#;
        assert_eq!(serde_json::from_str::<Settings>(old).unwrap().layout, Layout::Moodboard);
        let bad = r#"{"appearance":"moodboard","pauseOnFullscreen":true,"pauseOnBattery":false,"layout":"grid"}"#;
        assert!(serde_json::from_str::<Settings>(bad).is_err());
    }
}
