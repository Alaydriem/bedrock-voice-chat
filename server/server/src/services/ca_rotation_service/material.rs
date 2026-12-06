use rustls::pki_types::CertificateDer;

/// What the deployment presents and trusts at one moment. A new snapshot replaces the old one
/// whole, so a reader never sees a chain from one moment and roots from another.
pub struct ServerCaMaterial {
    pub(super) bridge_active: bool,
    pub(super) quic_chain: Vec<CertificateDer<'static>>,
    pub(super) client_roots: Vec<CertificateDer<'static>>,
    pub(super) root_pem: String,
    pub(super) server_chain_pem: String,
    pub(super) server_key_pem: String,
}

impl ServerCaMaterial {
    /// Whether the P-256 bridge is still presented and the legacy authority still trusted.
    pub fn bridge_active(&self) -> bool {
        self.bridge_active
    }

    /// The chain the QUIC listener presents: the server certificate, then the bridge while one
    /// is active.
    pub fn quic_chain(&self) -> Vec<CertificateDer<'static>> {
        self.quic_chain.clone()
    }

    /// The roots a client certificate may chain to: the root, then the legacy authority while
    /// the bridge is active.
    pub fn client_roots(&self) -> Vec<CertificateDer<'static>> {
        self.client_roots.clone()
    }

    pub fn root_pem(&self) -> &str {
        &self.root_pem
    }

    /// The root certificate, offered to a client only while the bridge is active.
    pub fn state_certificate_ca(&self) -> Option<String> {
        self.bridge_active.then(|| self.root_pem.clone())
    }

    pub fn server_chain_pem(&self) -> String {
        self.server_chain_pem.clone()
    }

    pub fn server_key_pem(&self) -> &str {
        &self.server_key_pem
    }
}
