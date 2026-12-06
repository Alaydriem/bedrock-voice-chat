use std::sync::Arc;

use bvc_server_lib::runtime::CaStore;
use bvc_server_lib::runtime::ca_cert::SanKeySet;
use bvc_server_lib::services::{CaTickOutcome, MetricsService};
use common::rustls::Tls13Provider;
use entity::certificate_authority;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::ClientCertVerifier;
use rustls::RootCertStore;
use sea_orm::{ConnectionTrait, EntityTrait};
use ::time::Duration;

use crate::harness::{BridgePlayer, CaBridgeFixture, LegacyAuthority};

fn days(count: i64) -> Duration {
    Duration::days(count)
}

fn certificates_in(pem: &str) -> Vec<CertificateDer<'static>> {
    CertificateDer::pem_slice_iter(pem.as_bytes())
        .collect::<Result<_, _>>()
        .expect("certificates")
}

fn accepts(verifier: &dyn ClientCertVerifier, player: &BridgePlayer) -> bool {
    let chain = player.chain();
    verifier
        .verify_client_cert(&chain[0], &chain[1..], UnixTime::now())
        .is_ok()
}

fn verifies_server(roots: Vec<CertificateDer<'static>>, chain: &[CertificateDer<'static>], name: &str) -> bool {
    let mut store = RootCertStore::empty();
    for root in roots {
        store.add(root).expect("root");
    }
    let verifier =
        WebPkiServerVerifier::builder_with_provider(Arc::new(store), Tls13Provider::provider())
            .build()
            .expect("verifier");
    verifier
        .verify_server_cert(
            &chain[0],
            &chain[1..],
            &ServerName::try_from(name.to_string()).expect("name"),
            &[],
            UnixTime::now(),
        )
        .is_ok()
}

async fn legacy_row(fixture: &CaBridgeFixture) -> certificate_authority::Model {
    certificate_authority::Entity::find_by_id(1)
        .one(&fixture.db.connection)
        .await
        .expect("query")
        .expect("row 1")
}

#[tokio::test]
async fn a_fresh_install_runs_without_a_bridge() {
    let fixture = CaBridgeFixture::fresh().await;
    let material = fixture.rotation.material();

    assert!(!material.bridge_active());
    assert_eq!(material.quic_chain().len(), 1);
    assert_eq!(material.client_roots().len(), 1);
    assert_eq!(material.state_certificate_ca(), None);
}

#[tokio::test]
async fn an_upgrade_runs_with_the_bridge() {
    let fixture = CaBridgeFixture::upgraded().await;
    let material = fixture.rotation.material();

    assert!(material.bridge_active());
    let chain = material.quic_chain();
    assert_eq!(chain.len(), 2);
    let on_disk = std::fs::read_to_string(fixture.dir.path().join("server.crt")).expect("server.crt");
    let on_disk = certificates_in(&on_disk);
    assert_eq!(on_disk.len(), 2);
    assert_eq!(on_disk[1], chain[1]);
    assert_eq!(material.client_roots().len(), 2);
    assert_eq!(
        material.state_certificate_ca(),
        Some(material.root_pem().to_string())
    );
    assert_eq!(
        std::fs::read_to_string(fixture.dir.path().join("ca.crt")).expect("ca.crt"),
        material.root_pem()
    );
}

#[tokio::test]
async fn the_bridge_retires_at_fifteen_days() {
    let fixture = CaBridgeFixture::upgraded().await;
    fixture.insert_player("Steve").await;
    let player = fixture.legacy_player("Steve");
    assert!(accepts(fixture.rotation.mandatory_verifier().as_ref(), &player));

    let early = fixture
        .rotation
        .tick(fixture.t0 + days(15) - Duration::seconds(1))
        .await
        .expect("tick");
    assert_eq!(early, CaTickOutcome::Unchanged);
    assert!(fixture.rotation.material().bridge_active());

    let due = fixture.rotation.tick(fixture.t0 + days(15)).await.expect("tick");

    assert_eq!(due, CaTickOutcome::BridgeRetired);
    assert_eq!(fixture.rotation.material().quic_chain().len(), 1);
    assert!(!accepts(fixture.rotation.mandatory_verifier().as_ref(), &player));
    assert!(!accepts(fixture.rotation.optional_verifier().as_ref(), &player));
    let row = legacy_row(&fixture).await;
    assert!(row.retired_at.is_some());
    assert!(row.key_pem.is_none());
}

#[tokio::test]
async fn a_boot_after_the_deadline_starts_without_the_bridge() {
    let fixture = CaBridgeFixture::upgraded().await;
    assert!(fixture.rotation.material().bridge_active());

    let later = fixture
        .reboot(&CaBridgeFixture::sans(), fixture.t0 + days(30))
        .await
        .expect("the later boot");

    assert!(!later.material().bridge_active());
    assert_eq!(later.material().client_roots().len(), 1);
    assert!(legacy_row(&fixture).await.retired_at.is_some());
}

#[tokio::test]
async fn a_restart_after_retirement_stays_retired() {
    let fixture = CaBridgeFixture::upgraded().await;
    fixture.rotation.tick(fixture.t0 + days(15)).await.expect("tick");

    let (_certificate, planted_key) =
        LegacyAuthority::write_at(fixture.dir.path(), &CaBridgeFixture::sans(), fixture.t0);
    let later = fixture
        .reboot(&CaBridgeFixture::sans(), fixture.t0 + days(31))
        .await
        .expect("the later boot");

    assert!(!later.material().bridge_active());
    assert_eq!(later.material().client_roots().len(), 1);
    let on_disk_key = std::fs::read_to_string(fixture.dir.path().join("ca.key")).expect("ca.key");
    assert_ne!(on_disk_key, planted_key);
    let kept: Vec<_> = std::fs::read_dir(fixture.dir.path())
        .expect("read_dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("ca.key.superseded-"))
        .collect();
    assert!(kept.is_empty(), "no P-256 key is kept on disk");
}

#[tokio::test]
async fn a_failed_retirement_write_is_completed_by_the_next_tick() {
    let fixture = CaBridgeFixture::upgraded().await;
    let player = fixture.legacy_player("Steve");
    fixture
        .db
        .connection
        .execute_unprepared(
            "CREATE TRIGGER block_authority_update BEFORE UPDATE ON certificate_authority \
             BEGIN SELECT RAISE(FAIL, 'blocked'); END",
        )
        .await
        .expect("trigger");

    let failed = fixture.rotation.tick(fixture.t0 + days(15)).await;

    assert!(failed.is_err());
    assert_eq!(fixture.rotation.material().quic_chain().len(), 1);
    assert!(!accepts(fixture.rotation.mandatory_verifier().as_ref(), &player));
    assert!(legacy_row(&fixture).await.key_pem.is_some());

    fixture
        .db
        .connection
        .execute_unprepared("DROP TRIGGER block_authority_update")
        .await
        .expect("drop trigger");
    let retried = fixture
        .rotation
        .tick(fixture.t0 + days(15) + Duration::hours(1))
        .await
        .expect("the next tick");

    assert_eq!(retried, CaTickOutcome::BridgeRetired);
    let row = legacy_row(&fixture).await;
    assert!(row.retired_at.is_some());
    assert!(row.key_pem.is_none());
}

#[tokio::test]
async fn a_failed_server_certificate_write_does_not_keep_the_legacy_authority_trusted() {
    let fixture = CaBridgeFixture::upgraded().await;
    fixture.insert_player("Steve").await;
    let player = fixture.legacy_player("Steve");
    let path = fixture.dir.path().join("server.crt");
    std::fs::remove_file(&path).expect("remove server.crt");
    std::fs::create_dir(&path).expect("a directory on the certificate path");

    let outcome = fixture.rotation.tick(fixture.t0 + days(15)).await.expect("tick");

    assert_eq!(outcome, CaTickOutcome::BridgeRetired);
    assert_eq!(fixture.rotation.material().quic_chain().len(), 1);
    assert!(!accepts(fixture.rotation.mandatory_verifier().as_ref(), &player));
    assert!(!accepts(fixture.rotation.optional_verifier().as_ref(), &player));
    assert!(legacy_row(&fixture).await.retired_at.is_some());
    assert!(path.is_dir());

    std::fs::remove_dir(&path).expect("remove the obstacle");
    fixture
        .rotation
        .tick(fixture.t0 + days(15) + Duration::hours(1))
        .await
        .expect("the next tick");

    let on_disk = std::fs::read_to_string(&path).expect("server.crt");
    assert_eq!(certificates_in(&on_disk).len(), 1);
}

#[tokio::test]
async fn a_san_change_while_bridged_reissues_only_the_server_certificate() {
    let fixture = CaBridgeFixture::upgraded().await;
    let first = fixture
        .reboot(&["a.example".to_string()], fixture.t0)
        .await
        .expect("boot with one name");
    let second = fixture
        .reboot(&["a.example".to_string(), "b.example".to_string()], fixture.t0)
        .await
        .expect("boot with two names");

    let before = first.material().quic_chain();
    let after = second.material().quic_chain();
    assert_ne!(before[0], after[0], "the server certificate is issued again");
    assert_eq!(before[1], after[1], "the bridge keeps its bytes");

    let names = SanKeySet::from_certificate_pem(
        &std::fs::read_to_string(fixture.dir.path().join("server.crt")).expect("server.crt"),
    )
    .expect("sans");
    assert!(names.contains("DNS:a.example"));
    assert!(names.contains("DNS:b.example"));

    assert!(verifies_server(vec![fixture.legacy_der()], &after, "b.example"));
    assert!(verifies_server(vec![fixture.root_der()], &after, "b.example"));
}

#[tokio::test]
async fn the_server_certificate_is_renewed_in_its_window() {
    let fixture = CaBridgeFixture::fresh().await;
    let mut changes = fixture.rotation.presented_chain_changes();
    let before = fixture.rotation.material().quic_chain();

    let outcome = fixture.rotation.tick(fixture.t0 + days(61)).await.expect("tick");

    assert_eq!(outcome, CaTickOutcome::ServerCertificateRenewed);
    assert!(changes.has_changed().expect("the sender is alive"));
    assert_ne!(fixture.rotation.material().quic_chain()[0], before[0]);
}

#[tokio::test]
async fn the_server_id_is_unchanged_by_the_upgrade_and_by_retirement() {
    let fixture = CaBridgeFixture::upgraded().await;
    // The certificate the deployment held before the first boot of this release.
    let before_upgrade = MetricsService::derive_server_id(&fixture.legacy_pem);
    let after_boot = MetricsService::derive_server_id(
        &CaStore::identity_certificate(&fixture.db.connection)
            .await
            .expect("identity"),
    );
    fixture.rotation.tick(fixture.t0 + days(15)).await.expect("tick");
    let after_retirement = MetricsService::derive_server_id(
        &CaStore::identity_certificate(&fixture.db.connection)
            .await
            .expect("identity"),
    );

    assert_eq!(before_upgrade, after_boot);
    assert_eq!(after_boot, after_retirement);
}
