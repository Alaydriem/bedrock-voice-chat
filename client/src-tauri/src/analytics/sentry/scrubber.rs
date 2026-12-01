use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use common::telemetry::Pseudonym;
use parking_lot::RwLock;
use regex::{Captures, Regex};

use super::{KnownMatcher, Scrubbed};
use crate::analytics::KnownIdentifiers;

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<(?:url|host|server|player|email|name)(?::[0-9a-f]+)?>").expect("valid regex")
});
static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b[a-z][a-z0-9+.\-]*://[^\s<>"'`]+"#).expect("valid regex")
});
static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}")
        .expect("valid regex")
});
static HOST_PORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)((?:[a-z0-9](?:[a-z0-9\-]{0,61}[a-z0-9])?\.)+([a-z]{2,63})):[0-9]{1,5}\b")
        .expect("valid regex")
});
static POSSESSIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b\p{L}[\p{L}\p{N}_\-]*(['’]s)\b").expect("valid regex")
});

// Source-file extensions that look like a top-level domain in `lib.rs:155`. Panic locations and
// stack lines are not server addresses.
const FILE_EXTENSIONS: &[&str] = &[
    "rs", "ts", "js", "mjs", "cjs", "svelte", "kt", "kts", "java", "toml", "json", "yaml", "yml",
    "py", "md", "txt", "log", "html", "css", "cpp", "hpp", "swift", "gradle",
];

const MIN_NAME_CHARS: usize = 3;

/// Rewrites free text before it is sent: URLs, `host:port` pairs, email addresses, and every
/// server address and player name in `KnownIdentifiers`. Each replacement keeps the reference
/// of what it replaced, so the event still groups with that server or player.
///
/// Bare IP addresses that are not a known server are left alone: they are the player's own
/// (LAN, ICE candidates), which are acceptable to send.
pub struct Scrubber {
    pseudonym: Arc<Pseudonym>,
    known: Arc<KnownIdentifiers>,
    #[allow(clippy::type_complexity)]
    cache: RwLock<Option<Arc<(u64, KnownMatcher, KnownMatcher, HashMap<String, String>)>>>,
}

impl Scrubber {
    pub fn new(pseudonym: Arc<Pseudonym>, known: Arc<KnownIdentifiers>) -> Self {
        Self {
            pseudonym,
            known,
            cache: RwLock::new(None),
        }
    }

    pub fn new_shared(pseudonym: Arc<Pseudonym>, known: Arc<KnownIdentifiers>) -> Arc<Self> {
        Arc::new(Self::new(pseudonym, known))
    }

    pub fn scrub(&self, text: &str) -> Scrubbed {
        let mut scrubbed = Scrubbed::default();
        if text.is_empty() {
            return scrubbed;
        }
        let matchers = self.matchers();
        let (_, servers, players, server_by_host) = &*matchers;

        let text = Self::outside_placeholders(text, |part| {
            URL.replace_all(part, |caps: &Captures| self.url(&caps[0], server_by_host, &mut scrubbed))
                .into_owned()
        });
        let text = Self::outside_placeholders(&text, |part| EMAIL.replace_all(part, "<email>").into_owned());
        let text = Self::outside_placeholders(&text, |part| self.host_ports(part, server_by_host, &mut scrubbed));
        let text = Self::outside_placeholders(&text, |part| {
            servers.replace(part, "server", |r| scrubbed.push_server(r.to_string()))
        });
        let text = Self::outside_placeholders(&text, |part| {
            players.replace(part, "player", |r| scrubbed.push_player(r.to_string()))
        });

        scrubbed.text = text;
        scrubbed
    }

    /// `scrub`, plus the owner's name in a possessive (`Alex's AirPods`). A heuristic, applied
    /// only to audio device names, where a Bluetooth device is often named after its owner.
    pub fn scrub_device_name(&self, text: &str) -> Scrubbed {
        let mut scrubbed = self.scrub(text);
        scrubbed.text = Self::outside_placeholders(&scrubbed.text, |part| {
            POSSESSIVE.replace_all(part, "<name>$1").into_owned()
        });
        scrubbed
    }

    fn matchers(&self) -> Arc<(u64, KnownMatcher, KnownMatcher, HashMap<String, String>)> {
        let revision = self.known.revision();
        if let Some(cached) = self.cache.read().as_ref() {
            if cached.0 == revision {
                return cached.clone();
            }
        }

        let servers = self.known.servers();
        let players = self.known.players();
        let server_by_host = servers
            .iter()
            .filter_map(|entry| Some((entry.raw.clone(), entry.reference.clone()?)))
            .collect();
        let built = Arc::new((
            revision,
            KnownMatcher::new(&servers, 1, true),
            KnownMatcher::new(&players, MIN_NAME_CHARS, false),
            server_by_host,
        ));
        *self.cache.write() = Some(built.clone());
        built
    }

    // Applies `rewrite` to the text between placeholders a previous pass wrote, so a name is
    // never matched inside `<url:…>` and a placeholder is never rewritten twice.
    fn outside_placeholders(text: &str, mut rewrite: impl FnMut(&str) -> String) -> String {
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        for placeholder in PLACEHOLDER.find_iter(text) {
            out.push_str(&rewrite(&text[cursor..placeholder.start()]));
            out.push_str(placeholder.as_str());
            cursor = placeholder.end();
        }
        out.push_str(&rewrite(&text[cursor..]));
        out
    }

    fn server_ref(&self, host: &str, server_by_host: &HashMap<String, String>) -> String {
        server_by_host
            .get(host)
            .cloned()
            .unwrap_or_else(|| self.pseudonym.server(host))
    }

    fn url(&self, matched: &str, server_by_host: &HashMap<String, String>, scrubbed: &mut Scrubbed) -> String {
        let url = Self::trim_url(matched);
        let trailing = &matched[url.len()..];
        let Some(host) = Pseudonym::normalize_host(url) else {
            return format!("<url>{trailing}");
        };
        if !server_by_host.contains_key(&host) && Self::is_local(&host) {
            return format!("{}{trailing}", Self::without_query(url));
        }
        let reference = self.server_ref(&host, server_by_host);
        scrubbed.push_server(reference.clone());
        format!("<url:{reference}>{trailing}")
    }

    // The app's own origins (Tauri IPC, the page itself, a loopback listener) name no one, and
    // their path says which command or page was involved. Their query can carry a server.
    fn is_local(host: &str) -> bool {
        host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1" || host == "::1"
    }

    fn without_query(url: &str) -> String {
        match url::Url::parse(url) {
            Ok(mut parsed) => {
                parsed.set_query(None);
                parsed.set_fragment(None);
                parsed.to_string()
            }
            Err(_) => url.split(['?', '#']).next().unwrap_or(url).to_string(),
        }
    }

    // Sentence punctuation after a URL is not part of it. A closing bracket is, when the URL
    // opened one (`https://[::1]/`).
    fn trim_url(url: &str) -> &str {
        let mut end = url.len();
        while let Some(c) = url[..end].chars().next_back() {
            let candidate = &url[..end];
            let unbalanced = |open: char, close: char| {
                candidate.matches(open).count() < candidate.matches(close).count()
            };
            let trim = match c {
                '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' => true,
                ')' => unbalanced('(', ')'),
                ']' => unbalanced('[', ']'),
                _ => false,
            };
            if !trim {
                break;
            }
            end -= c.len_utf8();
        }
        &url[..end]
    }

    fn host_ports(&self, text: &str, server_by_host: &HashMap<String, String>, scrubbed: &mut Scrubbed) -> String {
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        for caps in HOST_PORT.captures_iter(text) {
            let whole = caps.get(0).expect("group 0 always matches");
            let tld = caps[2].to_ascii_lowercase();
            let after_path = text[..whole.start()]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '/' | '\\' | '.' | '@' | '_' | '-'));
            if after_path || FILE_EXTENSIONS.contains(&tld.as_str()) {
                continue;
            }

            let host = caps[1].to_lowercase();
            let reference = self.server_ref(&host, server_by_host);
            scrubbed.push_server(reference.clone());
            out.push_str(&text[cursor..whole.start()]);
            out.push_str(&format!("<host:{reference}>"));
            cursor = whole.end();
        }
        out.push_str(&text[cursor..]);
        out
    }
}
