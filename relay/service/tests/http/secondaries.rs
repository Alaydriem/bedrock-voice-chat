//! `/healthz/secondaries`: play-zone secondary freshness, by position.

use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use bvc_relay_service::config::{DiscordConfig, HttpConfig};
use bvc_relay_service::db::Db;
use bvc_relay_service::discord::{FixedMemberSource, IdentitySource, MemberSource};
use bvc_relay_service::http::{HttpState, Router};
use bvc_relay_service::play::PlayFreshnessBoard;
use bvc_relay_service::registry::{ClaimService, RegistryService};
use tower::ServiceExt;

async fn app(board: Option<Arc<PlayFreshnessBoard>>) -> axum::Router {
    let conn = Arc::new(Db::connect("sqlite::memory:").await.expect("connects"));
    let discord = DiscordConfig {
        guild_id: "guild".to_string(),
        bot_token: "bot".to_string(),
        client_id: "client".to_string(),
        client_secret: "secret".to_string(),
        qualifying_role_ids: vec!["role-a".to_string()],
    };
    let registry = RegistryService::new_shared(
        conn.clone(),
        discord.clone(),
        MemberSource::Fixed(FixedMemberSource::absent()),
    );
    let state = HttpState::new_shared(
        HttpConfig {
            hostname: "registry.example".to_string(),
            page_origin: "https://page.example".to_string(),
            port: 443,
            bind: "127.0.0.1".to_string(),
            acme: Default::default(),
        },
        discord,
        registry,
        ClaimService::new_shared(conn),
        IdentitySource::Fixed("member-1".to_string()),
        board,
    );
    Router::build(state)
}

async fn body(app: axum::Router, uri: &str) -> (StatusCode, serde_json::Value) {
    let response = app
        .oneshot(Request::builder().uri(uri).body(Body::empty()).expect("request builds"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024).await.expect("body");
    (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
}

#[tokio::test]
async fn secondaries_route_lists_freshness_without_addresses() {
    let board = Arc::new(PlayFreshnessBoard::new(2));
    board.record(0, 1000, Some(1000), Instant::now());
    board.record(1, 1000, None, Instant::now());

    let (status, json) = body(app(Some(board)).await, "/healthz/secondaries").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json[0]["index"], 0);
    assert_eq!(json[0]["serial_lag"], 0);
    assert_eq!(json[0]["reachable"], true);
    assert_eq!(json[1]["reachable"], false);
    assert!(!json.to_string().contains("127.0.0.1"));
}

#[tokio::test]
async fn without_a_play_zone_the_list_is_empty_and_healthz_stays_plain() {
    let (status, json) = body(app(None).await, "/healthz/secondaries").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json, serde_json::json!([]));

    let (status, _) = body(app(None).await, "/healthz").await;
    assert_eq!(status, StatusCode::OK);
}
