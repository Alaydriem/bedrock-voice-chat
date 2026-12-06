use std::sync::Arc;

use rustls::crypto::aws_lc_rs::{self, cipher_suite};
use rustls::crypto::{CryptoProvider, SupportedKxGroup};
use rustls::version::{TLS12, TLS13};
use rustls::{ClientConfig, ServerConfig, SupportedCipherSuite, SupportedProtocolVersion};

use super::accept_any_server::AcceptAnyServer;
use super::test_identity::TestIdentity;

/// Clients and servers built straight from rustls, the way a third party would build them.
pub struct StockTls;

impl StockTls {
    pub fn client(
        provider: CryptoProvider,
        versions: &[&'static SupportedProtocolVersion],
        identity: Option<&TestIdentity>,
    ) -> Arc<ClientConfig> {
        let builder = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(versions)
            .expect("client versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyServer));

        Arc::new(match identity {
            Some(identity) => builder
                .with_client_auth_cert(identity.chain.clone(), identity.key.clone_key())
                .expect("client identity"),
            None => builder.with_no_client_auth(),
        })
    }

    pub fn tls13_client() -> Arc<ClientConfig> {
        Self::client(aws_lc_rs::default_provider(), &[&TLS13], None)
    }

    pub fn tls12_client() -> Arc<ClientConfig> {
        Self::client(aws_lc_rs::default_provider(), &[&TLS12], None)
    }

    pub fn client_with_suites(suites: Vec<SupportedCipherSuite>) -> Arc<ClientConfig> {
        let provider = CryptoProvider {
            cipher_suites: suites,
            ..aws_lc_rs::default_provider()
        };
        Self::client(provider, &[&TLS13], None)
    }

    pub fn aes_128() -> SupportedCipherSuite {
        cipher_suite::TLS13_AES_128_GCM_SHA256
    }

    pub fn aes_256() -> SupportedCipherSuite {
        cipher_suite::TLS13_AES_256_GCM_SHA384
    }

    pub fn chacha20() -> SupportedCipherSuite {
        cipher_suite::TLS13_CHACHA20_POLY1305_SHA256
    }

    pub fn server(
        identity: &TestIdentity,
        versions: &[&'static SupportedProtocolVersion],
        kx_groups: Option<Vec<&'static dyn SupportedKxGroup>>,
    ) -> Arc<ServerConfig> {
        let mut provider = aws_lc_rs::default_provider();
        if let Some(groups) = kx_groups {
            provider.kx_groups = groups;
        }

        Arc::new(
            ServerConfig::builder_with_provider(Arc::new(provider))
                .with_protocol_versions(versions)
                .expect("server versions")
                .with_no_client_auth()
                .with_cert_resolver(identity.resolver()),
        )
    }
}
