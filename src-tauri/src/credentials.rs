//! API credentials stored in the OS keyring (Windows Credential Manager).
//!
//! Values are kept in memory after startup and never returned to the frontend;
//! commands only expose `CredentialStatus`. Errors are static strings so they
//! can never echo an identifier or secret.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

const SERVICE: &str = "WallpaperStudio";
const MAX_IDENTIFIER_LEN: usize = 128;
const MAX_SECRET_LEN: usize = 512;

/// Providers that accept (or require) API credentials, in display order.
pub const SUPPORTED_PROVIDERS: [&str; 8] = [
    "wallhaven",
    "unsplash",
    "pixabay",
    "danbooru",
    "e621",
    "yandere",
    "gelbooru",
    "rule34",
];

/// Providers that authenticate with the API key alone.
pub fn is_key_only(provider: &str) -> bool {
    matches!(provider, "wallhaven" | "unsplash" | "pixabay")
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Credential {
    pub identifier: String,
    pub secret: String,
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credential")
            .field("identifier", &"<redacted>")
            .field("secret", &"<redacted>")
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CredentialStatus {
    pub provider: String,
    pub configured: bool,
}

#[derive(Clone)]
pub struct Credentials {
    inner: Arc<Inner>,
}

struct Inner {
    entries: Mutex<HashMap<String, Credential>>,
    vault: bool,
}

impl Credentials {
    /// Load stored credentials from the OS keyring once at startup.
    /// Missing, unreadable or malformed entries are ignored.
    pub fn load() -> Self {
        let mut entries = HashMap::new();
        for provider in SUPPORTED_PROVIDERS {
            if let Some(credential) = read_vault(provider) {
                entries.insert(provider.to_string(), credential);
            }
        }
        Self {
            inner: Arc::new(Inner {
                entries: Mutex::new(entries),
                vault: true,
            }),
        }
    }

    /// Memory-only handle for tests; never touches the OS keyring.
    pub fn in_memory() -> Self {
        Self {
            inner: Arc::new(Inner {
                entries: Mutex::new(HashMap::new()),
                vault: false,
            }),
        }
    }

    pub fn get(&self, provider: &str) -> Option<Credential> {
        self.lock().get(provider).cloned()
    }

    pub fn statuses(&self) -> Vec<CredentialStatus> {
        let entries = self.lock();
        SUPPORTED_PROVIDERS
            .iter()
            .map(|provider| CredentialStatus {
                provider: (*provider).to_string(),
                configured: entries.contains_key(*provider),
            })
            .collect()
    }

    pub fn set(&self, provider: &str, identifier: &str, secret: &str) -> Result<(), String> {
        let (identifier, secret) = validate(provider, identifier, secret)?;
        let credential = Credential { identifier, secret };
        if self.inner.vault {
            write_vault(provider, &credential)?;
        }
        self.lock().insert(provider.to_string(), credential);
        Ok(())
    }

    pub fn clear(&self, provider: &str) -> Result<(), String> {
        ensure_supported(provider)?;
        if self.inner.vault {
            delete_vault(provider)?;
        }
        self.lock().remove(provider);
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Credential>> {
        // A poisoned cache lock must not take the app down; the map is still usable.
        self.inner
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn ensure_supported(provider: &str) -> Result<(), String> {
    if SUPPORTED_PROVIDERS.contains(&provider) {
        Ok(())
    } else {
        Err("Unsupported credential provider.".to_string())
    }
}

fn validate(provider: &str, identifier: &str, secret: &str) -> Result<(String, String), String> {
    ensure_supported(provider)?;
    let identifier = normalize_identifier(provider, identifier)?;
    let secret = validate_secret(secret)?;
    Ok((identifier, secret))
}

fn normalize_identifier(provider: &str, raw: &str) -> Result<String, String> {
    if is_key_only(provider) {
        return Ok(String::new());
    }
    let id = raw.trim();
    if id.is_empty() {
        return Err("Enter a username or user ID.".to_string());
    }
    if id.chars().any(char::is_control) {
        return Err("Identifier contains invalid characters.".to_string());
    }
    if id.chars().count() > MAX_IDENTIFIER_LEN {
        return Err("Identifier is too long.".to_string());
    }
    if matches!(provider, "gelbooru" | "rule34") && !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("User ID must contain digits only.".to_string());
    }
    Ok(id.to_string())
}

fn validate_secret(secret: &str) -> Result<String, String> {
    if secret.is_empty() {
        return Err("Enter an API key.".to_string());
    }
    if secret.len() > MAX_SECRET_LEN || !secret.chars().all(|c| c.is_ascii_graphic()) {
        return Err("API key must be 1-512 printable characters with no spaces.".to_string());
    }
    Ok(secret.to_string())
}

fn read_vault(provider: &str) -> Option<Credential> {
    let entry = keyring::Entry::new(SERVICE, provider).ok()?;
    let password = entry.get_password().ok()?;
    let credential: Credential = serde_json::from_str(&password).ok()?;
    let (identifier, secret) = validate(provider, &credential.identifier, &credential.secret).ok()?;
    Some(Credential { identifier, secret })
}

fn write_vault(provider: &str, credential: &Credential) -> Result<(), String> {
    const SAVE_ERROR: &str = "Could not save credentials to the system credential store.";
    let payload = serde_json::to_string(credential).map_err(|_| SAVE_ERROR.to_string())?;
    let entry = keyring::Entry::new(SERVICE, provider).map_err(|_| SAVE_ERROR.to_string())?;
    entry
        .set_password(&payload)
        .map_err(|_| SAVE_ERROR.to_string())
}

fn delete_vault(provider: &str) -> Result<(), String> {
    const DELETE_ERROR: &str = "Could not remove credentials from the system credential store.";
    let entry = keyring::Entry::new(SERVICE, provider).map_err(|_| DELETE_ERROR.to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(DELETE_ERROR.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(id: &str, configured: bool) -> CredentialStatus {
        CredentialStatus {
            provider: id.to_string(),
            configured,
        }
    }

    #[test]
    fn statuses_start_empty_in_stable_order() {
        let statuses = Credentials::in_memory().statuses();
        assert_eq!(
            statuses,
            vec![
                provider("wallhaven", false),
                provider("unsplash", false),
                provider("pixabay", false),
                provider("danbooru", false),
                provider("e621", false),
                provider("yandere", false),
                provider("gelbooru", false),
                provider("rule34", false),
            ]
        );
    }

    #[test]
    fn set_get_status_clear_roundtrip() {
        let credentials = Credentials::in_memory();
        assert!(credentials.get("danbooru").is_none());

        credentials
            .set("danbooru", "  alice_01  ", "danbooru-key")
            .unwrap();
        let stored = credentials.get("danbooru").expect("stored credential");
        assert_eq!(stored.identifier, "alice_01");
        assert_eq!(stored.secret, "danbooru-key");
        let statuses = credentials.statuses();
        assert!(statuses.iter().any(|s| s.provider == "danbooru" && s.configured));
        assert!(statuses.iter().filter(|s| s.configured).count() == 1);

        credentials.clear("danbooru").unwrap();
        assert!(credentials.get("danbooru").is_none());
        assert!(credentials.statuses().iter().all(|s| !s.configured));
        // Clearing an already-empty entry succeeds.
        credentials.clear("danbooru").unwrap();
    }

    #[test]
    fn wallhaven_stores_empty_identifier_and_requires_key() {
        let credentials = Credentials::in_memory();
        credentials.set("wallhaven", "", "wh-key-123").unwrap();
        let stored = credentials.get("wallhaven").unwrap();
        assert_eq!(stored.identifier, "");
        assert_eq!(stored.secret, "wh-key-123");

        credentials.set("wallhaven", "ignored", "wh-key-456").unwrap();
        assert_eq!(credentials.get("wallhaven").unwrap().identifier, "");

        assert!(credentials.set("wallhaven", "", "").is_err());
        assert!(credentials.set("wallhaven", "", "has space").is_err());
        assert!(credentials.set("wallhaven", "", "has\ttab").is_err());
        assert!(credentials.set("wallhaven", "", &"a".repeat(513)).is_err());
        assert!(credentials.set("wallhaven", "", &"a".repeat(512)).is_ok());
    }

    #[test]
    fn usernames_accept_letters_and_reject_bad_identifiers() {
        for provider_id in ["danbooru", "e621", "yandere"] {
            let credentials = Credentials::in_memory();
            credentials.set(provider_id, "user_name-01", "key-1").unwrap();
            assert_eq!(credentials.get(provider_id).unwrap().identifier, "user_name-01");

            assert!(credentials.set(provider_id, "", "key-1").is_err());
            assert!(credentials.set(provider_id, "   ", "key-1").is_err());
            assert!(credentials.set(provider_id, "bad\nname", "key-1").is_err());
            assert!(credentials.set(provider_id, "bad\0name", "key-1").is_err());
            assert!(credentials.set(provider_id, &"u".repeat(129), "key-1").is_err());
            assert!(credentials.set(provider_id, &"u".repeat(128), "key-1").is_ok());
            assert!(credentials.get(provider_id).is_some());
            assert!(credentials.set(provider_id, "user", "").is_err());
            assert!(credentials.set(provider_id, "user", "bad key").is_err());
            assert!(credentials.set(provider_id, "user", "bad\nkey").is_err());
            assert!(credentials.set(provider_id, "user", &"k".repeat(513)).is_err());
        }
    }

    #[test]
    fn numeric_ids_required_for_gelbooru_and_rule34() {
        for provider_id in ["gelbooru", "rule34"] {
            let credentials = Credentials::in_memory();
            credentials.set(provider_id, "  12345 ", "site-key").unwrap();
            assert_eq!(credentials.get(provider_id).unwrap().identifier, "12345");

            for bad in ["", "   ", "alice", "12a", "12 34", "-1", "12.3", "١٢٣", "12\n34", "12\0"] {
                assert!(
                    credentials.set(provider_id, bad, "site-key").is_err(),
                    "provider {provider_id} should reject identifier {bad:?}"
                );
            }
            assert!(credentials.get(provider_id).unwrap().identifier == "12345");
        }
    }

    #[test]
    fn key_only_providers_store_empty_identifier() {
        for provider_id in ["wallhaven", "unsplash", "pixabay"] {
            let credentials = Credentials::in_memory();
            credentials.set(provider_id, "ignored", "key-123").unwrap();
            assert_eq!(credentials.get(provider_id).unwrap().identifier, "");
            assert!(credentials.get(provider_id).is_some());
        }
    }

    #[test]
    fn unsupported_provider_is_rejected() {
        let credentials = Credentials::in_memory();
        let err = credentials.set("openverse", "user", "secret").unwrap_err();
        assert_eq!(err, "Unsupported credential provider.");
        assert!(credentials.get("openverse").is_none());
        let err = credentials.clear("openverse").unwrap_err();
        assert_eq!(err, "Unsupported credential provider.");
    }

    #[test]
    fn errors_statuses_and_debug_never_expose_values() {
        let credentials = Credentials::in_memory();
        let secret = "super-secret-value-987";
        let identifier = "bad-identifier\nvalue";
        for (provider_id, id, key) in [
            ("danbooru", identifier, secret),
            ("danbooru", "alice", format!("{secret} with space").as_str()),
            ("gelbooru", "not-a-number-777", secret),
            ("unknown-provider-555", "alice", secret),
        ] {
            let err = credentials.set(provider_id, id, key).unwrap_err();
            assert!(!err.contains(secret), "error leaked secret: {err}");
            assert!(!err.contains(key), "error leaked key: {err}");
            assert!(!err.contains("alice"), "error leaked identifier: {err}");
            assert!(!err.contains("not-a-number-777"), "error leaked identifier: {err}");
        }

        credentials.set("danbooru", "alice", secret).unwrap();
        let stored = credentials.get("danbooru").unwrap();
        let debug = format!("{stored:?}");
        assert!(!debug.contains("alice"));
        assert!(!debug.contains(secret));
        assert!(debug.contains("redacted"));

        let json = serde_json::to_string(&credentials.statuses()).unwrap();
        assert!(!json.contains(secret));
        assert!(!json.contains("alice"));
        assert!(json.contains("\"provider\":\"danbooru\""));
        assert!(json.contains("\"configured\":true"));
    }

    #[test]
    fn in_memory_handles_are_isolated_and_clone_shares_cache() {
        let first = Credentials::in_memory();
        let second = Credentials::in_memory();
        let shared = first.clone();
        first.set("e621", "user", "key").unwrap();
        assert!(shared.get("e621").is_some());
        assert!(second.get("e621").is_none());
        second.set("rule34", "42", "other").unwrap();
        assert!(first.get("rule34").is_none());
    }

    #[test]
    fn credential_payload_roundtrips_as_json() {
        let credential = Credential {
            identifier: "123".to_string(),
            secret: "key".to_string(),
        };
        let json = serde_json::to_string(&credential).unwrap();
        let parsed: Credential = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.identifier, "123");
        assert_eq!(parsed.secret, "key");
        assert!(json.contains("\"identifier\":\"123\""));
        assert!(json.contains("\"secret\":\"key\""));
    }
}
