use std::sync::Arc;
use std::time::Duration;

use common::response::TelemetryIdentity;
use common::structs::telemetry::SessionRefs;
use parking_lot::Mutex;
use tauri::Emitter;

use crate::analytics::{KnownIdentifiers, PlatformId, SessionContext};

/// Gives the webview the Rust side's Sentry identity: release, environment, platform id, the
/// session references, and the known sets its scrubber matches. Pushes a fresh copy on
/// `telemetry-context-changed` whenever any of them changes.
pub struct TelemetryIdentityService {
    platform_id: Arc<PlatformId>,
    session: Arc<SessionContext>,
    known: Arc<KnownIdentifiers>,
    release: String,
    environment: String,
    last_seen: Mutex<Option<(String, SessionRefs, u64)>>,
}

impl TelemetryIdentityService {
    pub const CHANGED_EVENT: &'static str = "telemetry-context-changed";
    const WATCH_INTERVAL: Duration = Duration::from_secs(2);

    pub fn new(
        platform_id: Arc<PlatformId>,
        session: Arc<SessionContext>,
        known: Arc<KnownIdentifiers>,
        release: String,
        environment: String,
    ) -> Self {
        Self {
            platform_id,
            session,
            known,
            release,
            environment,
            last_seen: Mutex::new(None),
        }
    }

    pub fn new_shared(
        platform_id: Arc<PlatformId>,
        session: Arc<SessionContext>,
        known: Arc<KnownIdentifiers>,
        release: String,
        environment: String,
    ) -> Arc<Self> {
        Arc::new(Self::new(platform_id, session, known, release, environment))
    }

    pub fn session(&self) -> &Arc<SessionContext> {
        &self.session
    }

    pub fn known(&self) -> &Arc<KnownIdentifiers> {
        &self.known
    }

    pub fn identity(&self) -> TelemetryIdentity {
        TelemetryIdentity {
            release: self.release.clone(),
            environment: self.environment.clone(),
            platform_id: self.platform_id.get(),
            refs: self.session.refs(),
            key_id: self.session.key_id().to_string(),
            known_servers: self.known.servers(),
            known_players: self.known.players(),
        }
    }

    /// True when the identity differs from the last time this returned true.
    pub fn take_change(&self) -> bool {
        let current = (self.platform_id.get(), self.session.refs(), self.known.revision());
        let mut last = self.last_seen.lock();
        if last.as_ref() == Some(&current) {
            return false;
        }
        *last = Some(current);
        true
    }

    // Polled rather than pushed from SessionContext and KnownIdentifiers, which stay free of
    // Tauri. A change reaches the webview within the interval.
    pub fn spawn_watcher(self: &Arc<Self>, app: tauri::AppHandle) {
        let service = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                if service.take_change() {
                    let _ = app.emit(Self::CHANGED_EVENT, service.identity());
                }
                tokio::time::sleep(Self::WATCH_INTERVAL).await;
            }
        });
    }
}
