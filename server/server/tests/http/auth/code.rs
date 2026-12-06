//! POST /api/auth/code
//!
//! Plain JSON code login. A player presents their one-time code and receives
//! their issued mTLS cert/key/CA bundle plus other identity material.
//!
//! The code is the whole credential. It resolves the player, so the response also
//! reports the gamertag and the game rather than the caller asserting them.
//!
//! Contract:
//! - 200 + LoginResponse on a fresh, unexpired code
//! - 404 on unknown code
//! - 403 on an already-used ephemeral code
//! - 410 (Gone) on expired code

use crate::harness::{JsonLogin, TestServer};

use bvc_server_lib::services::AuthCodeService;
use common::Game;
use common::request::CodeLoginRequest;
use common::response::{JsonMessage, LoginResponse};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn returns_404_on_unknown_code() {
    let env = TestServer::start().await.unwrap();
    let result = JsonLogin::perform(
        &env,
        &CodeLoginRequest::new("DEFINITELY-NOT-A-REAL-CODE".into()),
    )
    .await;
    assert!(result.is_err(), "expected 404 for unknown code");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn returns_login_response_on_valid_code() {
    let env = TestServer::start().await.unwrap();
    let _ = env.issue_player("Bob", &Game::Minecraft).await.unwrap();

    let bob_player = entity::player::Entity::find()
        .filter(entity::player::Column::Gamertag.eq("Bob"))
        .one(&env.db)
        .await
        .unwrap()
        .expect("Bob should exist");

    let code = AuthCodeService::generate_code(&env.db, bob_player.id, 600, true)
        .await
        .unwrap();

    let response = JsonLogin::perform(
        &env,
        &CodeLoginRequest::new(code),
    )
    .await
    .expect("valid code should succeed");

    assert_eq!(response.gamertag, "Bob");
    assert!(!response.certificate.is_empty());
    assert!(!response.certificate_key.is_empty());
    assert!(!response.certificate_ca.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_login_returns_the_root_as_certificate_ca() {
    let env = TestServer::start_bridged().await.unwrap();
    let _ = env.issue_player("Bob", &Game::Minecraft).await.unwrap();

    let bob_player = entity::player::Entity::find()
        .filter(entity::player::Column::Gamertag.eq("Bob"))
        .one(&env.db)
        .await
        .unwrap()
        .expect("Bob should exist");
    let code = AuthCodeService::generate_code(&env.db, bob_player.id, 600, true)
        .await
        .unwrap();

    let response = JsonLogin::perform(&env, &CodeLoginRequest::new(code))
        .await
        .expect("valid code should succeed");

    assert_eq!(response.certificate_ca.trim(), env.root_pem().trim());
    let (_, parsed) = x509_parser::pem::parse_x509_pem(response.certificate.as_bytes()).unwrap();
    let leaf = parsed.parse_x509().unwrap();
    assert_eq!(
        leaf.signature_algorithm.algorithm.to_id_string(),
        "2.16.840.1.101.3.4.3.19"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rejects_reused_code() {
    let env = TestServer::start().await.unwrap();
    let _ = env.issue_player("Bob", &Game::Minecraft).await.unwrap();

    let bob_player = entity::player::Entity::find()
        .filter(entity::player::Column::Gamertag.eq("Bob"))
        .one(&env.db)
        .await
        .unwrap()
        .expect("Bob should exist");

    let code = AuthCodeService::generate_code(&env.db, bob_player.id, 600, true)
        .await
        .unwrap();

    // First redemption of a fresh code succeeds.
    let first = JsonLogin::perform(
        &env,
        &CodeLoginRequest::new(code.clone()),
    )
    .await;
    assert!(
        first.is_ok(),
        "first redemption of a fresh code must succeed"
    );

    // A code is single-use: the same code must not redeem a second time.
    let second = JsonLogin::perform(
        &env,
        &CodeLoginRequest::new(code),
    )
    .await;
    assert!(second.is_err(), "an already-used code must be rejected");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_ephemeral_code_redeems_more_than_once() {
    let env = TestServer::start().await.unwrap();
    let _ = env.issue_player("Bob", &Game::Minecraft).await.unwrap();

    let bob_player = entity::player::Entity::find()
        .filter(entity::player::Column::Gamertag.eq("Bob"))
        .one(&env.db)
        .await
        .unwrap()
        .expect("Bob should exist");

    // A non-ephemeral code is reusable until it expires.
    let code = AuthCodeService::generate_code(&env.db, bob_player.id, 600, false)
        .await
        .unwrap();

    let first = JsonLogin::perform(
        &env,
        &CodeLoginRequest::new(code.clone()),
    )
    .await;
    assert!(
        first.is_ok(),
        "first redemption of a reusable code must succeed"
    );

    let second = JsonLogin::perform(
        &env,
        &CodeLoginRequest::new(code),
    )
    .await;
    assert!(
        second.is_ok(),
        "a non-ephemeral code must redeem again before it expires"
    );
}

/// The code alone resolves who the caller is.
///
/// A client sends only a code, so the response is its only source for both fields. If
/// either stopped being reported the CLI would store an identity under the wrong game,
/// and the desktop client would have to ask the user and believe the answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resolves_the_player_and_game_from_the_code_alone() {
    let env = TestServer::start().await.unwrap();
    let _ = env.issue_player("Bob", &Game::Minecraft).await.unwrap();

    let bob_player = entity::player::Entity::find()
        .filter(entity::player::Column::Gamertag.eq("Bob"))
        .one(&env.db)
        .await
        .unwrap()
        .expect("Bob should exist");

    let code = AuthCodeService::generate_code(&env.db, bob_player.id, 600, true)
        .await
        .unwrap();

    let response = JsonLogin::perform(&env, &CodeLoginRequest::new(code))
        .await
        .expect("a code identifies its player without a gamertag");

    assert_eq!(response.gamertag, "Bob");
    assert_eq!(response.game, Some(Game::Minecraft));
}

// The envelope is plain JSON whatever `Accept` asks for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_login_answers_plain_json_even_when_ncryptf_is_asked_for() {
    let env = TestServer::start().await.unwrap();

    let code = AuthCodeService::generate_code(&env.db, env.admin_id, 600, true)
        .await
        .unwrap();

    let response = env
        .noauth_client()
        .unwrap()
        .post(format!("{}/api/auth/code", env.base_url))
        .header("Content-Type", "application/json")
        .header("Accept", "application/vnd.ncryptf+json")
        .json(&CodeLoginRequest::new(code))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 200);
    let content_type = response
        .headers()
        .get("content-type")
        .expect("a content-type header")
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        content_type.starts_with("application/json"),
        "unexpected content-type: {content_type}"
    );

    let body: JsonMessage<LoginResponse> = response.json().await.unwrap();
    assert_eq!(body.status, 200);
    assert!(
        body.data
            .expect("login data")
            .certificate
            .contains("BEGIN CERTIFICATE")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn code_login_without_a_protocol_version_is_refused_with_426() {
    let env = TestServer::start().await.unwrap();

    let code = AuthCodeService::generate_code(&env.db, env.admin_id, 600, true)
        .await
        .unwrap();

    let response = env
        .noauth_client()
        .unwrap()
        .post(format!("{}/api/auth/code", env.base_url))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "code": code }))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 426);
    let body: JsonMessage<LoginResponse> = response.json().await.unwrap();
    assert!(
        body.message
            .expect("a message")
            .contains("update Bedrock Voice Chat")
    );
}

// A refusal for the protocol must come before the code is redeemed, so the player can
// update and try the same code again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_code_login_does_not_spend_the_code() {
    let env = TestServer::start().await.unwrap();

    let code = AuthCodeService::generate_code(&env.db, env.admin_id, 600, true)
        .await
        .unwrap();

    let mut stale = CodeLoginRequest::new(code.clone());
    stale.protocol_version = Some("0.1.0".to_string());
    let refused = env
        .noauth_client()
        .unwrap()
        .post(format!("{}/api/auth/code", env.base_url))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&stale)
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status().as_u16(), 426);

    JsonLogin::perform(&env, &CodeLoginRequest::new(code))
        .await
        .expect("the code must still redeem after a refused attempt");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_ncryptf_key_route_is_gone() {
    let env = TestServer::start().await.unwrap();

    let response = env
        .noauth_client()
        .unwrap()
        .get(format!("{}/ncryptf/ek", env.base_url))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 404);
}
