use std::sync::Arc;

use rustls::SupportedCipherSuite;
use rustls::crypto::CryptoProvider;
use rustls::crypto::SupportedKxGroup;
use rustls::crypto::aws_lc_rs::{self, cipher_suite, kx_group};

/// The one crypto provider every BVC endpoint builds its TLS configuration from.
pub struct Tls13Provider;

impl Tls13Provider {
    fn tls13_suites() -> Vec<SupportedCipherSuite> {
        vec![
            cipher_suite::TLS13_AES_256_GCM_SHA384,
            cipher_suite::TLS13_AES_128_GCM_SHA256,
        ]
    }

    fn groups() -> Vec<&'static dyn SupportedKxGroup> {
        vec![
            kx_group::X25519MLKEM768,
            kx_group::SECP384R1,
            kx_group::SECP256R1,
            kx_group::X25519,
        ]
    }

    /// TLS 1.3 only: AES-256 then AES-128, `X25519MLKEM768` first.
    pub fn provider() -> Arc<CryptoProvider> {
        Arc::new(CryptoProvider {
            cipher_suites: Self::tls13_suites(),
            kx_groups: Self::groups(),
            ..aws_lc_rs::default_provider()
        })
    }

    /// The same groups, with four ECDHE AES-GCM TLS 1.2 suites after the TLS 1.3 suites.
    pub fn with_tls12() -> Arc<CryptoProvider> {
        let mut suites = Self::tls13_suites();
        suites.extend([
            cipher_suite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
            cipher_suite::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
            cipher_suite::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
            cipher_suite::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
        ]);

        Arc::new(CryptoProvider {
            cipher_suites: suites,
            kx_groups: Self::groups(),
            ..aws_lc_rs::default_provider()
        })
    }

    /// Makes the TLS 1.2 capable provider the process default. The first install wins.
    pub fn install_default() {
        let _ = (*Self::with_tls12()).clone().install_default();
    }
}
