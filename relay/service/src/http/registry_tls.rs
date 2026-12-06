use std::sync::Arc;

use anyhow::{Context, Result};
use common::rustls::{Tls13Provider, Tls13ServerConfig};
use rustls::ServerConfig;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::{CertifiedKey, SingleCertAndKey};

use super::registry_tls_error::RegistryTlsError;
use crate::storage::CertificateMaterial;

// The registry listener's TLS configuration: TLS 1.3 only, built from the same provider
// as every other BVC endpoint.
pub struct RegistryTls;

impl RegistryTls {
    pub fn server_config(material: &CertificateMaterial) -> Result<Arc<ServerConfig>> {
        let chain = CertificateDer::pem_slice_iter(material.chain_pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .context("reading the registry certificate chain")?;
        if chain.is_empty() {
            return Err(RegistryTlsError::EmptyChain.into());
        }
        let key = PrivateKeyDer::from_pem_slice(material.key_pem.as_bytes())
            .context("reading the registry private key")?;

        let certified = CertifiedKey::from_der(chain, key, &Tls13Provider::provider())
            .context("loading the registry certificate")?;

        let mut config =
            Tls13ServerConfig::new(Arc::new(SingleCertAndKey::from(certified)), None, false)?;
        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    }
}
