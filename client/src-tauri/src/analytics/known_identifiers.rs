use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use common::structs::game::Game;
use common::structs::telemetry::{KnownIdentifier, KnownPlayer};
use common::telemetry::Pseudonym;
use parking_lot::RwLock;

use crate::logging::GameTag;

/// Every server address and player name this client has seen, bounded, with the reference
/// each maps to. The send-time scrubber matches these in free text; they are never sent.
pub struct KnownIdentifiers {
    pseudonym: Arc<Pseudonym>,
    players: RwLock<(VecDeque<String>, HashMap<String, KnownIdentifier>)>,
    servers: RwLock<(VecDeque<String>, HashMap<String, KnownIdentifier>)>,
    revision: AtomicU64,
}

impl KnownIdentifiers {
    pub const MAX_PLAYERS: usize = 512;
    pub const MAX_SERVERS: usize = 64;

    pub fn new(pseudonym: Arc<Pseudonym>) -> Self {
        Self {
            pseudonym,
            players: RwLock::new((VecDeque::new(), HashMap::new())),
            servers: RwLock::new((VecDeque::new(), HashMap::new())),
            revision: AtomicU64::new(0),
        }
    }

    pub fn new_shared(pseudonym: Arc<Pseudonym>) -> Arc<Self> {
        Arc::new(Self::new(pseudonym))
    }

    pub fn pseudonym(&self) -> &Arc<Pseudonym> {
        &self.pseudonym
    }

    /// Records a gamertag and returns its reference, which exists only when the game is known.
    /// An empty name records nothing.
    pub fn register_player(&self, game: Option<&Game>, name: &str) -> Option<String> {
        // A membership key (`minecraft:Steve`) names its own game, so it needs none passed.
        let prefixed = match game {
            Some(_) => None,
            None => name
                .trim()
                .split_once(':')
                .and_then(|(tag, rest)| GameTag::parse(tag).map(|game| (game, rest))),
        };
        let (game, name) = match prefixed.as_ref() {
            Some((game, rest)) => (Some(game), *rest),
            None => (game, name),
        };
        let (raw, reference, prefix) = match game {
            Some(game) => (
                Pseudonym::gamertag(game, name),
                Some(self.pseudonym.player(game, name)),
                game.as_str(),
            ),
            None => (name.trim(), None, "?"),
        };
        if raw.is_empty() {
            return reference;
        }
        let key = format!("{prefix}:{}", raw.to_lowercase());
        self.insert(&self.players, Self::MAX_PLAYERS, key, raw.to_string(), reference.clone());
        reference
    }

    /// Records a server address by its host and returns its reference.
    pub fn register_server(&self, address: &str) -> String {
        let reference = self.pseudonym.server(address);
        if let Some(host) = Self::matchable_host(address) {
            self.insert(&self.servers, Self::MAX_SERVERS, host.clone(), host, Some(reference.clone()));
        }
        reference
    }

    // A single-label name ("none", a LAN machine name) would match an ordinary word in free
    // text, so only dotted names, IP addresses and localhost are matched. The reference is
    // still computed for the others.
    fn matchable_host(address: &str) -> Option<String> {
        Pseudonym::normalize_host(address)
            .filter(|host| host.contains('.') || host.contains(':') || host == "localhost")
    }

    /// Records every server in a saved list, such as the webview's server roster.
    pub fn register_servers(&self, addresses: &[String]) {
        for address in addresses {
            self.register_server(address);
        }
    }

    pub fn register_players(&self, game: Option<&Game>, names: &[String]) {
        for name in names {
            self.register_player(game, name);
        }
    }

    /// Records saved gamertags, each under the game it was saved with.
    pub fn register_known_players(&self, players: &[KnownPlayer]) {
        for player in players {
            self.register_player(player.game.as_ref(), &player.gamertag);
        }
    }

    /// Records `alias` (a resolved IP, an SRV target) under `identity`'s reference, so the
    /// alias groups with the address the player entered.
    pub fn register_server_alias(&self, identity: &str, alias: &str) {
        let reference = self.register_server(identity);
        if let Some(host) = Self::matchable_host(alias) {
            self.insert(&self.servers, Self::MAX_SERVERS, host.clone(), host, Some(reference));
        }
    }

    pub fn players(&self) -> Vec<KnownIdentifier> {
        Self::snapshot(&self.players)
    }

    pub fn servers(&self) -> Vec<KnownIdentifier> {
        Self::snapshot(&self.servers)
    }

    // Moves on every insert that changes a set; a matcher built from the sets is stale once
    // this differs from the revision it was built at.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    fn insert(
        &self,
        set: &RwLock<(VecDeque<String>, HashMap<String, KnownIdentifier>)>,
        capacity: usize,
        key: String,
        raw: String,
        reference: Option<String>,
    ) {
        {
            let guard = set.read();
            let unchanged = guard.1.get(&key).is_some_and(|existing| existing.reference == reference);
            if unchanged && guard.0.back() == Some(&key) {
                return;
            }
        }

        let mut guard = set.write();
        let (order, entries) = &mut *guard;
        // Seen again: it moves to the newest end, so what is in use is evicted last. The sets'
        // contents do not change, so the revision does not move.
        if entries.get(&key).is_some_and(|existing| existing.reference == reference) {
            if let Some(position) = order.iter().position(|k| k == &key) {
                if let Some(seen) = order.remove(position) {
                    order.push_back(seen);
                }
            }
            return;
        }
        let entry = KnownIdentifier { raw, reference };
        if entries.insert(key.clone(), entry).is_none() {
            order.push_back(key);
            while order.len() > capacity {
                if let Some(oldest) = order.pop_front() {
                    entries.remove(&oldest);
                }
            }
        }
        self.revision.fetch_add(1, Ordering::AcqRel);
    }

    fn snapshot(set: &RwLock<(VecDeque<String>, HashMap<String, KnownIdentifier>)>) -> Vec<KnownIdentifier> {
        let guard = set.read();
        guard
            .0
            .iter()
            .filter_map(|key| guard.1.get(key).cloned())
            .collect()
    }
}
