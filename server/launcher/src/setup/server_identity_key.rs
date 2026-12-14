use std::path::PathBuf;
use std::thread;
use std::time::Duration;

/// BDS's `keys/server_identity_key.pem`. Until the key is on disk, players who join the server
/// stall on the loading screen; BDS writes the key when its console receives
/// `serveridentity save`.
pub struct ServerIdentityKey {
    path: PathBuf,
    attempts: u32,
    delay: Duration,
}

impl ServerIdentityKey {
    pub const SAVE_COMMAND: &'static [u8] = b"serveridentity save\n";
    pub const ATTEMPTS: u32 = 12;
    pub const DELAY: Duration = Duration::from_secs(10);

    pub fn new(path: PathBuf, attempts: u32, delay: Duration) -> Self {
        Self {
            path,
            attempts,
            delay,
        }
    }

    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    /// Sends `SAVE_COMMAND` through `send` until the key is on disk, at most `attempts` times
    /// with `delay` between them. BDS may not read its console until it has finished starting,
    /// so one command is not enough. Returns whether the key exists.
    pub fn ensure(&self, mut send: impl FnMut(&[u8])) -> bool {
        for _ in 0..self.attempts {
            if self.exists() {
                return true;
            }
            send(Self::SAVE_COMMAND);
            thread::sleep(self.delay);
        }
        self.exists()
    }
}
