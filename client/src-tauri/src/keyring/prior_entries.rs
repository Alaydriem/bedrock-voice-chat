use std::cell::Cell;

use tauri_plugin_curia::curia;

use super::{KeyringEntries, KeyringError};

/// Reads the plain keyring entries a prior client wrote for one server.
///
/// An optional entry that could not be read marks the read incomplete, so the move to the vault
/// waits for a read that works.
pub struct PriorEntries<'a, E: KeyringEntries> {
    entries: &'a E,
    server: &'a str,
    complete: Cell<bool>,
}

impl<'a, E: KeyringEntries> PriorEntries<'a, E> {
    pub fn new(entries: &'a E, server: &'a str) -> Self {
        Self {
            entries,
            server,
            complete: Cell::new(true),
        }
    }

    pub fn required(&self, key: &str) -> Result<String, KeyringError> {
        self.entries
            .get(self.server, key)?
            .ok_or_else(|| KeyringError::NotFound {
                key: key.to_string(),
            })
    }

    /// `None` for an entry that does not exist, and for one that could not be read.
    pub fn optional(&self, key: &str) -> Option<String> {
        match self.entries.get(self.server, key) {
            Ok(value) => value,
            Err(e) => {
                self.complete.set(false);
                curia::warn!("a prior keyring entry could not be read, so its move waits", {
                    credential: key.to_string(),
                    error: e.to_string(),
                });
                None
            }
        }
    }

    pub fn is_complete(&self) -> bool {
        self.complete.get()
    }
}
