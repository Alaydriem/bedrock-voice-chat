use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use bvc_client_lib::{KeyringEntries, KeyringError};

#[derive(Default)]
struct State {
    values: HashMap<String, String>,
    unreadable: HashSet<String>,
    writes: Vec<String>,
}

/// A keyring held in memory, whose reads of chosen keys can be made to fail.
#[derive(Clone, Default)]
pub struct FakeEntries {
    state: Arc<Mutex<State>>,
}

impl FakeEntries {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes every read of `key` fail, the way a keyring that is busy or locked does.
    pub fn fail_reads_of(&self, key: &str) {
        self.state.lock().unwrap().unreadable.insert(key.to_string());
    }

    pub fn restore_reads_of(&self, key: &str) {
        self.state.lock().unwrap().unreadable.remove(key);
    }

    /// The stored value, whatever `fail_reads_of` says.
    pub fn value(&self, key: &str) -> Option<String> {
        self.state.lock().unwrap().values.get(key).cloned()
    }

    pub fn put(&self, key: &str, value: &str) {
        self.state
            .lock()
            .unwrap()
            .values
            .insert(key.to_string(), value.to_string());
    }

    /// Every `set:<key>` and `delete:<key>` this keyring received, in order.
    pub fn writes(&self) -> Vec<String> {
        self.state.lock().unwrap().writes.clone()
    }
}

impl KeyringEntries for FakeEntries {
    fn get(&self, _server: &str, key: &str) -> Result<Option<String>, KeyringError> {
        let state = self.state.lock().unwrap();
        if state.unreadable.contains(key) {
            return Err(KeyringError::Get {
                key: key.to_string(),
                error: tauri_plugin_keyring::Error::PlatformError(
                    "the keyring did not answer".to_string(),
                ),
            });
        }
        Ok(state.values.get(key).cloned())
    }

    fn set(&self, _server: &str, key: &str, value: &str) -> Result<(), KeyringError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push(format!("set:{key}"));
        state.values.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, _server: &str, key: &str) -> Result<(), KeyringError> {
        let mut state = self.state.lock().unwrap();
        state.writes.push(format!("delete:{key}"));
        state.values.remove(key);
        Ok(())
    }
}
