//! Which client certificates the API accepts while the P-256 bridge is active, and after it
//! is retired.

use crate::harness::TestServer;

use common::Game;

struct BridgeCall;

impl BridgeCall {
    // Any route guarded by `PlayerGuard`.
    async fn status(
        env: &TestServer,
        certificate: &str,
        key: &str,
    ) -> Result<u16, reqwest::Error> {
        let response = env
            .mtls_client(certificate, key)
            .unwrap()
            .get(format!("{}/api/auth/state", env.base_url))
            .send()
            .await?;
        Ok(response.status().as_u16())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_p256_player_is_accepted_by_the_api_while_bridged() {
    let env = TestServer::start_bridged().await.unwrap();
    let (certificate, key) = env.legacy_player("Alice", &Game::Minecraft).await.unwrap();

    let status = BridgeCall::status(&env, &certificate, &key).await;

    assert_eq!(status.expect("the handshake succeeds"), 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_p256_player_is_refused_by_the_api_after_retirement() {
    let env = TestServer::start_bridged().await.unwrap();
    let (certificate, key) = env.legacy_player("Alice", &Game::Minecraft).await.unwrap();
    env.retire().await.unwrap();

    let status = BridgeCall::status(&env, &certificate, &key).await;

    match status {
        Err(_) => {}
        Ok(code) => assert_eq!(code, 401),
    }
}
