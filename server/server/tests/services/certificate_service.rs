use bvc_server_lib::stream::quic::CertificateCommonName;
use common::Game;
use x509_parser::extensions::GeneralName;

use crate::harness::{CaBridgeFixture, CertificateFixture};
use bvc_server_lib::services::CertificateService;
use common::crypto::MlDsaSigningKey;
use entity::player;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;

const ML_DSA_87_OID: &str = "2.16.840.1.101.3.4.3.19";

struct RootIssued;

impl RootIssued {
    // A certificate signed by the root in `certs_path`, with a chosen name and end date.
    fn issue(certs_path: &str, cn: &str, days: i64) -> String {
        let key = MlDsaSigningKey::from_pkcs8_pem(
            &std::fs::read_to_string(format!("{certs_path}/ca.key")).unwrap(),
        )
        .unwrap();
        let issuer = rcgen::Issuer::from_ca_cert_pem(
            &std::fs::read_to_string(format!("{certs_path}/ca.crt")).unwrap(),
            key,
        )
        .unwrap();
        let mut params = rcgen::CertificateParams::default();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, cn.to_string());
        params.not_before = time::OffsetDateTime::now_utc() - time::Duration::days(1);
        params.not_after = time::OffsetDateTime::now_utc() + time::Duration::days(days);
        let leaf = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_87).unwrap();
        params.signed_by(&leaf, &issuer).unwrap().pem()
    }

    fn player(certificate: String) -> player::Model {
        player::Model {
            id: 1,
            gamertag: Some("Alice".to_string()),
            gamerpic: None,
            certificate,
            certificate_key: String::new(),
            banished: false,
            created_at: 0,
            updated_at: 0,
            game: common::Game::Minecraft,
        }
    }

    fn der(pem: &str) -> Vec<u8> {
        CertificateDer::from_pem_slice(pem.as_bytes())
            .unwrap()
            .to_vec()
    }
}

#[tokio::test]
async fn a_p256_certificate_from_the_legacy_ca_needs_refresh() {
    let fixture = CaBridgeFixture::upgraded().await;
    let service = CertificateService::new(fixture.certs_path()).unwrap();
    let legacy = fixture.legacy_player("Alice");

    assert!(service.needs_refresh(&RootIssued::player(legacy.certificate_pem), None));
}

#[test]
fn an_ml_dsa_certificate_from_the_root_does_not_need_refresh() {
    let certs = CertificateFixture::create().unwrap();
    let (certificate, _) = certs
        .service
        .sign_player_cert("Alice", &common::Game::Minecraft)
        .unwrap();

    assert!(
        !certs
            .service
            .needs_refresh(&RootIssued::player(certificate.pem()), None)
    );
}

#[test]
fn an_ml_dsa_certificate_from_another_root_needs_refresh() {
    let ours = CertificateFixture::create().unwrap();
    let theirs = CertificateFixture::create().unwrap();
    let (certificate, _) = theirs
        .service
        .sign_player_cert("Alice", &common::Game::Minecraft)
        .unwrap();

    assert!(
        ours.service
            .needs_refresh(&RootIssued::player(certificate.pem()), None)
    );
}

#[test]
fn an_expiring_ml_dsa_certificate_needs_refresh() {
    let certs = CertificateFixture::create().unwrap();
    let pem = RootIssued::issue(&certs.certs_path(), "minecraft:Alice", 14);

    assert!(certs.service.needs_refresh(&RootIssued::player(pem), None));
}

#[test]
fn a_legacy_cn_needs_refresh() {
    let certs = CertificateFixture::create().unwrap();
    let pem = RootIssued::issue(&certs.certs_path(), "Alice", 90);

    assert!(certs.service.needs_refresh(&RootIssued::player(pem), None));
}

#[tokio::test]
async fn a_presented_p256_certificate_needs_refresh_even_when_the_stored_one_is_current() {
    let fixture = CaBridgeFixture::upgraded().await;
    let service = CertificateService::new(fixture.certs_path()).unwrap();
    let current = fixture.root_player("Alice");
    let legacy = fixture.legacy_player("Alice");
    let stored = RootIssued::player(current.certificate_pem.clone());

    assert!(!service.needs_refresh(&stored, Some(&RootIssued::der(&current.certificate_pem))));
    assert!(service.needs_refresh(&stored, Some(&RootIssued::der(&legacy.certificate_pem))));
}

#[test]
fn issued_player_certificates_are_ml_dsa_87_from_the_root() {
    let certs = CertificateFixture::create().unwrap();
    let (certificate, _) = certs
        .service
        .sign_player_cert("Alice", &common::Game::Minecraft)
        .unwrap();
    let root_pem = std::fs::read_to_string(format!("{}/ca.crt", certs.certs_path())).unwrap();
    let root_der = RootIssued::der(&root_pem);

    let (_, leaf) = x509_parser::parse_x509_certificate(certificate.der()).unwrap();
    let (_, root) = x509_parser::parse_x509_certificate(&root_der).unwrap();

    assert_eq!(
        leaf.signature_algorithm.algorithm.to_id_string(),
        ML_DSA_87_OID
    );
    assert_eq!(leaf.issuer().as_raw(), root.subject().as_raw());
}

// Modern Xbox gamertags may use non-Latin scripts. The player's identity lives in the
// Common Name, so a gamertag that cannot be a DNS name must still get a certificate.
#[test]
fn a_non_ascii_gamertag_gets_a_certificate_whose_cn_round_trips() {
    let certs = CertificateFixture::create().expect("cert fixture");

    let (cert, _key) = certs
        .service
        .sign_player_cert("テスト ユーザー", &Game::Minecraft)
        .expect("a certificate for a non-ASCII gamertag");

    assert_eq!(
        CertificateCommonName::from_der(cert.der()),
        Some("minecraft:テスト ユーザー".to_string())
    );
}

// Existing BDS players with spaces in their gamertag already carry it as a DNS name;
// that must not change.
#[test]
fn a_gamertag_with_a_space_keeps_its_dns_name() {
    let certs = CertificateFixture::create().expect("cert fixture");

    let (cert, _key) = certs
        .service
        .sign_player_cert("Player One", &Game::Minecraft)
        .expect("a certificate for a gamertag with a space");

    let (_, parsed) = x509_parser::parse_x509_certificate(cert.der()).expect("parse");
    let san = parsed
        .subject_alternative_name()
        .expect("san extension parses")
        .expect("san extension present");
    let dns_names: Vec<&str> = san
        .value
        .general_names
        .iter()
        .filter_map(|name| match name {
            GeneralName::DNSName(dns) => Some(*dns),
            _ => None,
        })
        .collect();

    assert!(
        dns_names.contains(&"Player One"),
        "dns names were {dns_names:?}"
    );
}
