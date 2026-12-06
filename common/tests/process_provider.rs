use common::rustls::Tls13Provider;
use rustls::NamedGroup;
use rustls::crypto::CryptoProvider;

#[test]
fn installing_makes_the_tls12_provider_the_process_default() {
    Tls13Provider::install_default();
    Tls13Provider::install_default();

    let installed = CryptoProvider::get_default().expect("a default provider is installed");

    assert_eq!(installed.kx_groups[0].name(), NamedGroup::X25519MLKEM768);
    assert!(
        installed
            .cipher_suites
            .iter()
            .all(|s| !format!("{:?}", s.suite()).contains("CHACHA20"))
    );
}
