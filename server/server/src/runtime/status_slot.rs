use std::sync::{Arc, RwLock};

use common::structs::server::{PreflightStatus, ServerPhase, ServerStatus, TlsSource};

struct SlotState {
    status: ServerStatus,
    phases_seen: Vec<ServerPhase>,
}

/// The status an embedded mod reads while the server boots, runs and after it stops.
///
/// Behind its own lock, never the runtime's: `bvc_server_start` holds the runtime for the
/// whole boot, which is when the status matters most.
#[derive(Clone)]
pub struct ServerStatusSlot {
    inner: Arc<RwLock<SlotState>>,
}

impl ServerStatusSlot {
    pub fn new(tls_source: TlsSource, tcp_port: u16, quic_port: u16) -> Self {
        let status = ServerStatus {
            phase: ServerPhase::Starting,
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol: common::consts::version::PROTOCOL_VERSION.to_string(),
            tls_source,
            play_name: None,
            connect: None,
            address: None,
            tcp_port,
            quic_port,
            certificate_expires: None,
            players_connected: None,
            preflight: None,
            reason: None,
            help_url: None,
        };

        Self {
            inner: Arc::new(RwLock::new(SlotState {
                status,
                phases_seen: vec![ServerPhase::Starting],
            })),
        }
    }

    pub fn snapshot(&self) -> ServerStatus {
        match self.inner.read() {
            Ok(state) => state.status.clone(),
            Err(poisoned) => poisoned.into_inner().status.clone(),
        }
    }

    /// Every phase this slot has held, in order, without repeats in a row.
    pub fn phases_seen(&self) -> Vec<ServerPhase> {
        match self.inner.read() {
            Ok(state) => state.phases_seen.clone(),
            Err(poisoned) => poisoned.into_inner().phases_seen.clone(),
        }
    }

    pub fn set_phase(&self, phase: ServerPhase) {
        self.update(|state| Self::enter(state, phase));
    }

    /// A preflight attempt and its outcome. The help link is kept only after a counted
    /// failure; an uncounted wait clears it.
    pub fn record_preflight(
        &self,
        status: PreflightStatus,
        address: Option<String>,
        help_url: Option<&'static str>,
    ) {
        self.update(|state| {
            Self::enter(state, ServerPhase::Preflight);
            let counted = status.counted;
            state.status.preflight = Some(status);
            if address.is_some() {
                state.status.address = address;
            }
            state.status.help_url = if counted { help_url.map(str::to_string) } else { None };
        });
    }

    pub fn set_play_name(&self, name: &str) {
        self.update(|state| state.status.play_name = Some(name.to_string()));
    }

    pub fn set_running(&self, connect: String, certificate_expires: Option<String>) {
        self.update(|state| {
            Self::enter(state, ServerPhase::Running);
            state.status.connect = Some(connect);
            state.status.certificate_expires = certificate_expires;
            state.status.reason = None;
            state.status.help_url = None;
        });
    }

    /// The boot failed. The last preflight stays, so the failure can be read with it.
    pub fn set_failed(&self, reason: String, help_url: &'static str) {
        self.update(|state| {
            Self::enter(state, ServerPhase::Failed);
            state.status.reason = Some(reason);
            state.status.help_url = Some(help_url.to_string());
            state.status.players_connected = None;
        });
    }

    pub fn set_stopped(&self) {
        self.update(|state| {
            Self::enter(state, ServerPhase::Stopped);
            state.status.players_connected = None;
        });
    }

    /// The `notAfter` of the first certificate in the PEM file at `path`, in RFC 3339.
    pub fn certificate_expires(path: &str) -> Option<String> {
        use x509_parser::prelude::*;

        let pem = std::fs::read(path).ok()?;
        let (_, pem) = x509_parser::pem::parse_x509_pem(&pem).ok()?;
        let (_, leaf) = X509Certificate::from_der(&pem.contents).ok()?;
        chrono::DateTime::from_timestamp(leaf.validity().not_after.timestamp(), 0)
            .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
    }

    fn enter(state: &mut SlotState, phase: ServerPhase) {
        state.status.phase = phase;
        if state.phases_seen.last() != Some(&phase) {
            state.phases_seen.push(phase);
        }
    }

    fn update(&self, change: impl FnOnce(&mut SlotState)) {
        match self.inner.write() {
            Ok(mut state) => change(&mut state),
            Err(poisoned) => change(&mut poisoned.into_inner()),
        }
    }
}
