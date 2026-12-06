//! POST /api/auth/minecraft
//!
//! The protocol check runs before the authorization code is sent to Xbox Live.

use crate::harness::TestServer;

// A check placed after Xbox Live would answer 401 or 502 for this made-up code.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn minecraft_login_without_a_protocol_version_is_refused_before_xbox() {
    let env = TestServer::start().await.unwrap();

    let response = env
        .noauth_client()
        .unwrap()
        .post(format!("{}/api/auth/minecraft", env.base_url))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "code": "x",
            "redirect_uri": "https://example.invalid/cb"
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 426);
}
