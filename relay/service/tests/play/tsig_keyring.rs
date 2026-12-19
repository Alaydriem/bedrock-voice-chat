//! Which secondary may pull the zone with which key.

use std::net::{IpAddr, SocketAddr};

use bvc_relay_service::config::PlayConfig;
use bvc_relay_service::play::{PlayTsigKeyId, PlayTsigKeyring};
use hickory_proto::rr::{RecordType, TSigner};

use crate::harness::{DnsProbe, PlayFixture};

const SECONDARY_A: &str = "192.0.2.10";
const SECONDARY_B: &str = "192.0.2.20";

fn ip(text: &str) -> IpAddr {
    text.parse().expect("an address")
}

fn notify(text: &str) -> SocketAddr {
    format!("{text}:53").parse().expect("an address")
}

// Two secondaries, each with its own key, and no shared key.
fn keyed_pair() -> PlayConfig {
    let mut config = PlayFixture::config();
    config.dns.secondaries = vec![
        PlayFixture::keyed_secondary(ip(SECONDARY_A), notify(SECONDARY_A), "key-a", PlayFixture::TSIG_SECRET),
        PlayFixture::keyed_secondary(ip(SECONDARY_B), notify(SECONDARY_B), "key-b", PlayFixture::OTHER_SECRET),
    ];
    config
}

fn signer(name: &str, secret: &str) -> TSigner {
    PlayFixture::tsig(name, secret).signer().expect("a valid key")
}

fn signed_query(signer: &TSigner) -> Vec<u8> {
    let mut request = DnsProbe::query("play.bedrockvc.stream.", RecordType::AXFR);
    request.finalize(signer, DnsProbe::now()).expect("signs");
    request.to_vec().expect("encodes")
}

#[test]
fn an_ipv4_mapped_secondary_may_transfer() {
    let keyring = PlayTsigKeyring::new(&PlayFixture::with_secondary(vec![ip(SECONDARY_A)], notify(SECONDARY_A)).dns);

    assert!(keyring.permits(ip("::ffff:192.0.2.10"), PlayTsigKeyId::Shared));
    assert!(keyring.permits(ip(SECONDARY_A), PlayTsigKeyId::Shared));
}

#[test]
fn a_secondary_using_another_secondarys_key_is_refused() {
    let keyring = PlayTsigKeyring::new(&keyed_pair().dns);

    let verified = keyring
        .verify(&signed_query(&signer("key-b", PlayFixture::OTHER_SECRET)), true, DnsProbe::now())
        .expect("verifies")
        .expect("signed");

    assert_eq!(verified.key, PlayTsigKeyId::Secondary(1));
    assert!(!keyring.permits(ip(SECONDARY_A), verified.key));
    assert!(!keyring.permits(ip("::ffff:192.0.2.10"), verified.key));
    assert!(keyring.permits(ip(SECONDARY_B), verified.key));
}

#[test]
fn a_secondary_without_its_own_key_uses_the_shared_key() {
    let mut config = PlayFixture::with_secondary(vec![ip(SECONDARY_A)], notify(SECONDARY_A));
    config.dns.secondaries.push(PlayFixture::keyed_secondary(
        ip(SECONDARY_B),
        notify(SECONDARY_B),
        "key-b",
        PlayFixture::OTHER_SECRET,
    ));
    let keyring = PlayTsigKeyring::new(&config.dns);

    let verified = keyring
        .verify(&signed_query(&PlayFixture::signer()), true, DnsProbe::now())
        .expect("verifies")
        .expect("signed");

    assert_eq!(verified.key, PlayTsigKeyId::Shared);
    assert!(keyring.permits(ip(SECONDARY_A), PlayTsigKeyId::Shared));
    assert!(!keyring.permits(ip(SECONDARY_B), PlayTsigKeyId::Shared), "a keyed secondary uses its own key");
}

#[test]
fn a_message_no_key_verifies_is_refused() {
    let keyring = PlayTsigKeyring::new(&keyed_pair().dns);

    let result = keyring.verify(&signed_query(&signer("key-c", PlayFixture::OTHER_SECRET)), true, DnsProbe::now());

    assert!(result.is_err());
}

#[test]
fn notify_uses_each_secondarys_own_key() {
    let keyring = PlayTsigKeyring::new(&keyed_pair().dns);

    assert_eq!(keyring.signer_for(0).map(|s| s.signer_name().to_string()), Some("key-a.".to_string()));
    assert_eq!(keyring.signer_for(1).map(|s| s.signer_name().to_string()), Some("key-b.".to_string()));
}
