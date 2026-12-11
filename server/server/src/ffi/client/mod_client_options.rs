use std::net::SocketAddr;

use common::errors::ModClientError;
use common::net::endpoint::DefaultPortProbe;
use common::net::srv::SrvResolverConfig;
use common::rustls::PlayRoots;
use rustls::pki_types::CertificateDer;

/// What a [`super::ModClient`] trusts and how it finds a server.
///
/// Production uses [`Self::production`]. The fields are open so a test can trust the root of
/// a chain it built, send a name to a loopback listener, and answer SRV queries itself.
pub struct ModClientOptions {
    pub play_roots: Vec<CertificateDer<'static>>,
    // Host to address. The port is ignored; the resolved endpoint's port is used.
    pub address_overrides: Vec<(String, SocketAddr)>,
    pub resolver: SrvResolverConfig,
    pub probe_ports: Vec<u16>,
}

impl ModClientOptions {
    pub fn new(
        play_roots: Vec<CertificateDer<'static>>,
        address_overrides: Vec<(String, SocketAddr)>,
        resolver: SrvResolverConfig,
        probe_ports: Vec<u16>,
    ) -> Self {
        Self {
            play_roots,
            address_overrides,
            resolver,
            probe_ports,
        }
    }

    pub fn production() -> Result<Self, ModClientError> {
        let play_roots =
            PlayRoots::builtin().map_err(|e| ModClientError::Protocol(e.to_string()))?;

        Ok(Self::new(
            play_roots,
            Vec::new(),
            SrvResolverConfig::production(),
            DefaultPortProbe::STANDARD_PORTS.to_vec(),
        ))
    }
}
