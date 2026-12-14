use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

// One open TCP connection's place under the total and per-source limits. Dropping it
// gives both back.
//
// The per-source count is a plain map rather than a cache: an entry leaves when its last
// connection closes, not after a time.
pub struct PlayDnsTcpSlot {
    _permit: OwnedSemaphorePermit,
    source: IpAddr,
    per_source: Arc<Mutex<HashMap<IpAddr, usize>>>,
}

impl PlayDnsTcpSlot {
    // `None` when either limit is reached. `source` is already reduced to its prefix.
    pub fn claim(
        sessions: &Arc<Semaphore>,
        per_source: &Arc<Mutex<HashMap<IpAddr, usize>>>,
        source: IpAddr,
        limit: usize,
    ) -> Option<Self> {
        // A poisoned lock only means another connection panicked; the counts stay valid.
        let mut counts = match per_source.lock() {
            Ok(counts) => counts,
            Err(poisoned) => poisoned.into_inner(),
        };
        let open = counts.get(&source).copied().unwrap_or(0);
        if open >= limit {
            return None;
        }

        let permit = Arc::clone(sessions).try_acquire_owned().ok()?;
        counts.insert(source, open + 1);

        Some(Self {
            _permit: permit,
            source,
            per_source: Arc::clone(per_source),
        })
    }
}

impl Drop for PlayDnsTcpSlot {
    fn drop(&mut self) {
        let mut counts = match self.per_source.lock() {
            Ok(counts) => counts,
            Err(poisoned) => poisoned.into_inner(),
        };

        if let Some(open) = counts.get_mut(&self.source) {
            *open -= 1;
            if *open == 0 {
                counts.remove(&self.source);
            }
        }
    }
}
