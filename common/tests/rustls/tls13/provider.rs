use common::rustls::Tls13Provider;
use rustls::crypto::CryptoProvider;
use rustls::{CipherSuite, NamedGroup};

fn suites(provider: &CryptoProvider) -> Vec<CipherSuite> {
    provider.cipher_suites.iter().map(|s| s.suite()).collect()
}

#[test]
fn the_provider_offers_aes_256_then_aes_128_and_nothing_else() {
    assert_eq!(
        suites(&Tls13Provider::provider()),
        vec![
            CipherSuite::TLS13_AES_256_GCM_SHA384,
            CipherSuite::TLS13_AES_128_GCM_SHA256,
        ]
    );
}

#[test]
fn the_groups_put_x25519mlkem768_first_and_p384_first_among_classical() {
    let names: Vec<NamedGroup> = Tls13Provider::provider()
        .kx_groups
        .iter()
        .map(|g| g.name())
        .collect();

    assert_eq!(
        names,
        vec![
            NamedGroup::X25519MLKEM768,
            NamedGroup::secp384r1,
            NamedGroup::secp256r1,
            NamedGroup::X25519,
        ]
    );
}

#[test]
fn the_tls12_provider_adds_only_ecdhe_aes_gcm_suites_256_first() {
    let found = suites(&Tls13Provider::with_tls12());

    assert_eq!(
        found,
        vec![
            CipherSuite::TLS13_AES_256_GCM_SHA384,
            CipherSuite::TLS13_AES_128_GCM_SHA256,
            CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
            CipherSuite::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
            CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
            CipherSuite::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
        ]
    );
    assert!(found.iter().all(|s| !format!("{s:?}").contains("CHACHA20")));
}
