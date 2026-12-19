use std::sync::Mutex;
use std::time::Instant;

use super::PlaySecondaryFreshness;

#[derive(Clone, Copy, Default)]
struct Entry {
    serial_lag: Option<u32>,
    last_in_sync: Option<Instant>,
    reachable: bool,
}

/// The latest freshness of every configured secondary, written by the checker and read by
/// the health route and the 15-minute report.
pub struct PlayFreshnessBoard {
    entries: Mutex<Vec<Entry>>,
}

impl PlayFreshnessBoard {
    pub fn new(secondaries: usize) -> Self {
        Self {
            entries: Mutex::new(vec![Entry::default(); secondaries]),
        }
    }

    /// One check of secondary `index`: its serial, or `None` when it did not answer.
    pub fn record(&self, index: usize, primary: u32, secondary: Option<u32>, at: Instant) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        let Some(entry) = entries.get_mut(index) else {
            return;
        };
        match secondary {
            Some(serial) => {
                let lag = Self::lag(primary, serial);
                entry.serial_lag = Some(lag);
                entry.reachable = true;
                if lag == 0 {
                    entry.last_in_sync = Some(at);
                }
            }
            None => entry.reachable = false,
        }
    }

    pub fn snapshot(&self) -> Vec<PlaySecondaryFreshness> {
        let now = Instant::now();
        self.entries
            .lock()
            .map(|entries| {
                entries
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| PlaySecondaryFreshness {
                        index,
                        serial_lag: entry.serial_lag,
                        last_in_sync_secs_ago: entry
                            .last_in_sync
                            .map(|at| now.saturating_duration_since(at).as_secs()),
                        reachable: entry.reachable,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    // RFC 1982: a secondary ahead of the primary, which only a primary restored from an
    // older copy can cause, reads as no lag.
    fn lag(primary: u32, secondary: u32) -> u32 {
        let difference = primary.wrapping_sub(secondary);
        if difference > u32::MAX / 2 { 0 } else { difference }
    }
}
