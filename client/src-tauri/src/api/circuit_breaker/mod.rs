mod failure_report;
mod send_error;
mod state;

pub use failure_report::FailureReport;
pub(crate) use send_error::SendError;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use once_cell::sync::Lazy;

use state::BreakerState;

const FAILURE_THRESHOLD: u32 = 5;
const BASE_COOLDOWN: Duration = Duration::from_secs(15);
const MAX_COOLDOWN: Duration = Duration::from_secs(300);
const MAX_BACKOFF_SHIFT: u32 = 5;

static REGISTRY: Lazy<Mutex<HashMap<String, Arc<EndpointBreaker>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

pub struct EndpointBreaker {
    state: Mutex<BreakerState>,
}

impl EndpointBreaker {
    /// Return the shared breaker for an endpoint. Breakers live in a process-global
    /// registry keyed by endpoint so they survive the frequent re-creation of the
    /// `Api`/`Client` structs (each `api_initialize_client` builds fresh ones).
    pub fn for_endpoint(endpoint: &str) -> Arc<EndpointBreaker> {
        let mut registry = REGISTRY.lock().unwrap();
        registry
            .entry(endpoint.to_string())
            .or_insert_with(|| Arc::new(EndpointBreaker::new()))
            .clone()
    }

    fn new() -> Self {
        Self {
            state: Mutex::new(BreakerState::new()),
        }
    }

    /// Whether a request may proceed. While the breaker is open and its cooldown
    /// has not elapsed this returns false, so the caller short-circuits without
    /// touching the network or logging another transport error. Once the cooldown
    /// elapses a single half-open probe is admitted.
    pub fn allow(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        match state.open_until {
            Some(until) if Instant::now() < until => false,
            Some(_) => {
                state.open_until = None;
                state.half_open = true;
                true
            }
            None => true,
        }
    }

    /// Close an endpoint's breaker on proof of reachability gathered outside it.
    ///
    /// The reconnect probe reaches the same host over plain HTTPS and is not routed
    /// through any breaker, so it can observe a server answering while this one is
    /// still holding a cooldown from the outage that just ended. Left standing, that
    /// verdict short-circuits the whole recovery — the config refresh, the channel
    /// list and the position feed's ticket all fail against a server that is up, for
    /// as long as the cooldown has left to run.
    pub(crate) fn note_reachable(endpoint: &str) {
        Self::for_endpoint(endpoint).on_success();
    }

    /// Close an endpoint's breaker and clear its cooldown and streak.
    ///
    /// Not proof that the server is up: this is the clean start a client asks for when its
    /// redials keep failing. The registry outlives every `Api`, so without it a cooldown
    /// that escalated during an outage was cleared only by restarting the app.
    ///
    /// The outage's report stays spent. A client resets every few failures while a server is
    /// down, and re-arming the report would log a fresh error for each reset of one outage.
    pub fn reset(endpoint: &str) {
        let breaker = Self::for_endpoint(endpoint);
        let mut state = breaker.state.lock().unwrap();
        state.consecutive_failures = 0;
        state.open_until = None;
        state.open_streak = 0;
        state.half_open = false;
    }

    /// Record a reachable server response (any HTTP status). The server answered,
    /// so the circuit closes.
    pub fn on_success(&self) {
        let mut state = self.state.lock().unwrap();
        state.consecutive_failures = 0;
        state.open_until = None;
        state.open_streak = 0;
        state.half_open = false;
        state.reported = false;
    }

    /// Record a transport-level failure (connection refused, TLS handshake failure,
    /// timeout). Opens the breaker once the failure threshold is crossed, or
    /// immediately when a half-open probe fails.
    pub fn on_transport_failure(&self) -> FailureReport {
        let mut state = self.state.lock().unwrap();

        let first = !state.reported;
        state.reported = true;

        if state.half_open {
            state.half_open = false;
            state.open_streak = state.open_streak.saturating_add(1);
            state.open_until = Some(Instant::now() + Self::cooldown(state.open_streak));
            return FailureReport {
                first,
                opened: true,
            };
        }

        state.consecutive_failures = state.consecutive_failures.saturating_add(1);
        if state.consecutive_failures < FAILURE_THRESHOLD {
            return FailureReport {
                first,
                opened: false,
            };
        }

        state.open_streak = state.open_streak.saturating_add(1);
        state.open_until = Some(Instant::now() + Self::cooldown(state.open_streak));
        state.consecutive_failures = 0;
        FailureReport {
            first,
            opened: true,
        }
    }

    fn cooldown(open_streak: u32) -> Duration {
        let shift = open_streak.saturating_sub(1).min(MAX_BACKOFF_SHIFT);
        BASE_COOLDOWN
            .saturating_mul(1u32 << shift)
            .min(MAX_COOLDOWN)
    }
}
