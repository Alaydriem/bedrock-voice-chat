use rustls::pki_types::CertificateDer;

/// What the rotation service changes while it runs. Held under one lock so a tick sees the
/// server certificate, the bridge and the retirement flag as one.
pub(super) struct RotationState {
    pub(super) server_certificate_pem: String,
    pub(super) server_key_pem: String,
    // The bridge certificate while the legacy authority is trusted.
    pub(super) bridge_pem: Option<String>,
    // The legacy authority certificate while it is trusted.
    pub(super) legacy_certificate: Option<CertificateDer<'static>>,
    // The bridge is gone from memory but row 1 is not retired. The next tick writes it again.
    pub(super) retirement_pending: bool,
    // `server.crt` on disk still holds the chain from before the bridge retired. The next tick
    // writes it again.
    pub(super) server_write_pending: bool,
}
