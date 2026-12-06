//! GET /api/auth/state
//!
//! The state call is where a player holding a certificate from the P-256 legacy authority
//! is moved to one from the ML-DSA-87 root, and where a bridged server hands out the root.

use crate::harness::TestServer;

use common::Game;
use common::response::auth::AuthStateResponse;
use entity::player;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

struct StateCall;

impl StateCall {
    async fn get(env: &TestServer, certificate: &str, key: &str) -> AuthStateResponse {
        let response = env
            .mtls_client(certificate, key)
            .unwrap()
            .get(format!("{}/api/auth/state", env.base_url))
            .header("Accept", "application/json")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        response.json().await.unwrap()
    }

    fn signature_oid(pem: &str) -> String {
        let (_, parsed) = x509_parser::pem::parse_x509_pem(pem.as_bytes()).unwrap();
        let certificate = parsed.parse_x509().unwrap();
        certificate.signature_algorithm.algorithm.to_id_string()
    }
}

const ML_DSA_87_OID: &str = "2.16.840.1.101.3.4.3.19";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_legacy_p256_player_is_moved_to_ml_dsa_on_the_state_call() {
    let env = TestServer::start_bridged().await.unwrap();
    let (certificate, key) = env.legacy_player("Alice", &Game::Minecraft).await.unwrap();
    assert_ne!(StateCall::signature_oid(&certificate), ML_DSA_87_OID);

    let state = StateCall::get(&env, &certificate, &key).await;

    let issued = state.certificate.expect("a new certificate");
    assert_eq!(StateCall::signature_oid(&issued), ML_DSA_87_OID);
    assert!(state.certificate_key.is_some());
    assert_eq!(state.certificate_ca, Some(env.root_pem()));

    let stored = player::Entity::find()
        .filter(player::Column::Gamertag.eq("Alice"))
        .one(&env.db)
        .await
        .unwrap()
        .expect("Alice");
    assert_eq!(stored.certificate, issued);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_current_ml_dsa_player_gets_no_new_certificate() {
    let env = TestServer::start_bridged().await.unwrap();
    let (certificate, key) = env.issue_player("Alice", &Game::Minecraft).await.unwrap();

    let state = StateCall::get(&env, &certificate, &key).await;

    assert!(state.certificate.is_none());
    assert!(state.certificate_key.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_state_response_has_no_certificate_ca_after_retirement() {
    let env = TestServer::start_bridged().await.unwrap();
    let (certificate, key) = env.issue_player("Alice", &Game::Minecraft).await.unwrap();
    env.retire().await.unwrap();

    let state = StateCall::get(&env, &certificate, &key).await;

    assert!(state.certificate_ca.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fresh_install_never_sends_certificate_ca() {
    let env = TestServer::start().await.unwrap();
    let (certificate, key) = env.issue_player("Alice", &Game::Minecraft).await.unwrap();

    let state = StateCall::get(&env, &certificate, &key).await;

    assert!(state.certificate_ca.is_none());
}
