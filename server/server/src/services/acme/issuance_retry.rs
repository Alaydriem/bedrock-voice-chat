use std::time::Duration;

use super::AcmeError;

const MAX_ATTEMPTS: u32 = 3;

/// When to try a failed certificate issuance again.
///
/// Only a failure that can heal by itself is retried. A refused credential fails the same
/// way every time, and waiting on it only delays the message that says how to fix it.
pub struct IssuanceRetry;

impl IssuanceRetry {
    pub fn delay_after(attempt: u32, error: &AcmeError) -> Option<Duration> {
        if !error.is_transient() || attempt >= MAX_ATTEMPTS {
            return None;
        }
        match attempt {
            1 => Some(Duration::from_secs(30)),
            _ => Some(Duration::from_secs(60)),
        }
    }
}
