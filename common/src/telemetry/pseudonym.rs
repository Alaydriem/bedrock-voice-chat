use crate::structs::game::Game;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::sync::Arc;

/// A short keyed reference for a gamertag or a server address, sent to telemetry in place
/// of the raw value.
///
/// The key, the normalization and `REF_BYTES` are a cross-version contract: changing any of
/// them breaks every lookup against data already stored.
#[derive(Clone)]
pub struct Pseudonym {
    key: Vec<u8>,
    key_id: &'static str,
}

impl std::fmt::Debug for Pseudonym {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pseudonym").field("key_id", &self.key_id).finish_non_exhaustive()
    }
}

impl Pseudonym {
    pub const REF_BYTES: usize = 3;

    const DEV_KEY: &'static [u8] = b"bvc-dev-pseudonym-key";

    pub fn new(key: &[u8], key_id: &'static str) -> Self {
        Self {
            key: key.to_vec(),
            key_id,
        }
    }

    pub fn new_shared(key: &[u8], key_id: &'static str) -> Arc<Self> {
        Arc::new(Self::new(key, key_id))
    }

    // The key baked in by build.rs from `BVC_PSEUDONYM_KEY`; builds without it get the dev
    // key, and their references are marked `dev` so they are never mistaken for production.
    pub fn baked() -> Self {
        match option_env!("BVC_PSEUDONYM_KEY_BAKED") {
            Some(key) if !key.is_empty() => Self::new(key.as_bytes(), "prod"),
            _ => Self::new(Self::DEV_KEY, "dev"),
        }
    }

    pub fn baked_shared() -> Arc<Self> {
        Arc::new(Self::baked())
    }

    pub fn key_id(&self) -> &'static str {
        self.key_id
    }

    pub fn player(&self, game: &Game, name: &str) -> String {
        let normalized = Self::gamertag(game, name).to_lowercase();
        self.reference(format!("{}:{}", game.as_str(), normalized).as_bytes())
    }

    /// The bare gamertag: trimmed, with a `game:` membership-key prefix removed.
    pub fn gamertag<'a>(game: &Game, name: &'a str) -> &'a str {
        let trimmed = name.trim();
        let prefix = game.as_str();
        match trimmed.get(..prefix.len() + 1) {
            Some(head) if head.eq_ignore_ascii_case(&format!("{prefix}:")) => {
                trimmed[prefix.len() + 1..].trim()
            }
            _ => trimmed,
        }
    }

    pub fn server(&self, address: &str) -> String {
        let host = Self::normalize_host(address)
            .unwrap_or_else(|| address.trim().to_lowercase());
        self.reference(host.as_bytes())
    }

    /// The host part of a server address in the form every reference is computed from:
    /// scheme, userinfo, port, path and IPv6 brackets removed, lowercased, one trailing dot
    /// removed.
    pub fn normalize_host(address: &str) -> Option<String> {
        let trimmed = address.trim();
        if trimmed.is_empty() {
            return None;
        }

        let host = if trimmed.contains("://") {
            url::Url::parse(trimmed)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string))?
        } else {
            Self::strip_port(trimmed).to_string()
        };

        let mut host = host.trim_start_matches('[').trim_end_matches(']').to_lowercase();
        if host.ends_with('.') {
            host.pop();
        }
        if host.is_empty() { None } else { Some(host) }
    }

    fn strip_port(address: &str) -> &str {
        let without_path = address.split('/').next().unwrap_or(address);
        let without_user = without_path.rsplit('@').next().unwrap_or(without_path);

        if let Some(rest) = without_user.strip_prefix('[') {
            return rest.split(']').next().unwrap_or(rest);
        }

        // Two or more colons is a bare IPv6 address, which has no port without brackets.
        match without_user.matches(':').count() {
            1 => without_user.split(':').next().unwrap_or(without_user),
            _ => without_user,
        }
    }

    fn reference(&self, input: &[u8]) -> String {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.key)
            .expect("HMAC accepts a key of any length");
        mac.update(input);
        let digest = mac.finalize().into_bytes();
        digest[..Self::REF_BYTES]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}
