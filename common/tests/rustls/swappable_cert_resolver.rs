use std::sync::Arc;

use common::rustls::{SwappableCertResolver, Tls13ServerConfig};

use super::tls13::{MemoryHandshake, StockTls, TestIdentity};

const NAME: &str = "bvc.test";

fn certificates_seen_by_a_new_client(resolver: &Arc<SwappableCertResolver>) -> usize {
    let config = Tls13ServerConfig::new(resolver.clone(), None, false).expect("server config");
    let outcome = MemoryHandshake::run(StockTls::tls13_client(), Arc::new(config), NAME);
    assert!(outcome.client.is_ok());
    outcome.server_certificates
}

#[test]
fn a_handshake_after_replace_sees_the_new_chain() {
    let identity = TestIdentity::new(NAME);
    let leaf = identity.chain[0].clone();
    let resolver = SwappableCertResolver::new_shared(
        vec![leaf.clone(), identity.ca_der.clone()],
        identity.key.clone_key(),
    )
    .expect("resolver");

    assert_eq!(certificates_seen_by_a_new_client(&resolver), 2);

    resolver
        .replace(vec![leaf], identity.key.clone_key())
        .expect("replace");

    assert_eq!(certificates_seen_by_a_new_client(&resolver), 1);
}

#[test]
fn a_key_that_does_not_match_the_chain_is_refused() {
    let identity = TestIdentity::new(NAME);
    let other = TestIdentity::new("other.test");
    let resolver = SwappableCertResolver::new_shared(
        vec![identity.chain[0].clone(), identity.ca_der.clone()],
        identity.key.clone_key(),
    )
    .expect("resolver");

    assert!(
        resolver
            .replace(vec![identity.chain[0].clone()], other.key.clone_key())
            .is_err()
    );
    assert_eq!(certificates_seen_by_a_new_client(&resolver), 2);
}
