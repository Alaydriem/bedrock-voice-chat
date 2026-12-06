use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;

// The play roots that clients of this build pin. The registry cannot link the client's
// list, so it reads the same files.
pub struct PlayRootPin;

impl PlayRootPin {
    const PRODUCTION: &'static [u8] =
        include_bytes!("../../../../common/resources/play_roots/bvc-play-root-2026.pem");

    #[cfg(debug_assertions)]
    const PINNED: &'static [&'static [u8]] = &[
        Self::PRODUCTION,
        include_bytes!("../../../../common/resources/play_roots/bvc-play-root-dev.pem"),
    ];
    #[cfg(not(debug_assertions))]
    const PINNED: &'static [&'static [u8]] = &[Self::PRODUCTION];

    // The roots that clients of this build pin. An intermediate that chains to none of them
    // signs names that no client accepts.
    pub fn roots() -> Result<Vec<CertificateDer<'static>>, rustls::pki_types::pem::Error> {
        let mut pinned = Vec::new();
        for pem in Self::PINNED {
            for certificate in CertificateDer::pem_slice_iter(pem) {
                pinned.push(certificate?);
            }
        }

        Ok(pinned)
    }
}
