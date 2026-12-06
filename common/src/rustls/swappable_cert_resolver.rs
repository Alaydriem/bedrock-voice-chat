use std::sync::Arc;

use arc_swap::ArcSwap;
use rustls::Error as RustlsError;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;

use super::Tls13Provider;

/// A server certificate resolver whose chain and key can change while connections are
/// accepted. A handshake that starts after `replace` presents the new chain.
#[derive(Debug)]
pub struct SwappableCertResolver {
    current: ArcSwap<CertifiedKey>,
}

impl SwappableCertResolver {
    pub fn new(
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            current: ArcSwap::from_pointee(Self::certified(chain, key)?),
        })
    }

    pub fn new_shared(
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> anyhow::Result<Arc<Self>> {
        Ok(Arc::new(Self::new(chain, key)?))
    }

    /// A key that does not belong to the first certificate of `chain` is refused and the
    /// current chain stays.
    pub fn replace(
        &self,
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> anyhow::Result<()> {
        self.current.store(Arc::new(Self::certified(chain, key)?));
        Ok(())
    }

    fn certified(
        chain: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> anyhow::Result<CertifiedKey> {
        let certified = CertifiedKey::from_der(chain, key, &Tls13Provider::provider())?;
        match certified.keys_match() {
            Ok(()) => {}
            // The key type cannot be compared. The handshake signature proves the match.
            Err(RustlsError::InconsistentKeys(rustls::InconsistentKeys::Unknown)) => {}
            Err(error) => return Err(anyhow::Error::new(error).context("the key does not match the certificate")),
        }
        Ok(certified)
    }
}

impl ResolvesServerCert for SwappableCertResolver {
    fn resolve(&self, _client_hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.current.load_full())
    }
}
