use bvc_server_lib::config::Cors;
use bvc_server_lib::http::cors::CorsFairing;
use rocket::http::{Header, Method, Status};
use rocket::local::asynchronous::Client;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[rocket::get("/ping")]
fn ping() -> &'static str {
    "pong"
}

#[rocket::post("/record")]
fn record(flag: &rocket::State<Arc<AtomicBool>>) -> &'static str {
    flag.store(true, Ordering::SeqCst);
    "recorded"
}

struct CorsRig;

impl CorsRig {
    async fn client(allowed_origins: &[&str], allow_credentials: bool) -> Client {
        let config = Cors {
            allowed_origins: allowed_origins.iter().map(|o| o.to_string()).collect(),
            allow_credentials,
        };
        let rocket = rocket::build()
            .mount("/", rocket::routes![ping])
            .attach(CorsFairing::new(&config));
        Client::untracked(rocket).await.expect("rocket builds")
    }
}

#[tokio::test]
async fn a_request_without_origin_is_not_changed() {
    let client = CorsRig::client(&[], false).await;
    let response = client.get("/ping").dispatch().await;
    assert_eq!(response.status(), Status::Ok);
    assert!(response.headers().get_one("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn any_origin_gets_a_wildcard_when_no_list_is_set() {
    let client = CorsRig::client(&[], false).await;
    let response = client
        .get("/ping")
        .header(Header::new("Origin", "https://example.test"))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);
    assert_eq!(
        response.headers().get_one("access-control-allow-origin"),
        Some("*")
    );
}

#[tokio::test]
async fn a_listed_origin_is_echoed_with_credentials() {
    let origin = "https://app.example.test";
    let client = CorsRig::client(&[origin], true).await;
    let response = client
        .get("/ping")
        .header(Header::new("Origin", origin))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Ok);
    assert_eq!(
        response.headers().get_one("access-control-allow-origin"),
        Some(origin)
    );
    assert_eq!(
        response.headers().get_one("access-control-allow-credentials"),
        Some("true")
    );
    assert_eq!(response.headers().get_one("vary"), Some("Origin"));
}

#[tokio::test]
async fn an_unlisted_origin_is_forbidden() {
    let client = CorsRig::client(&["https://app.example.test"], true).await;
    let response = client
        .get("/ping")
        .header(Header::new("Origin", "https://evil.example.test"))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Forbidden);
    assert!(response.into_string().await.unwrap_or_default().is_empty());
}

#[tokio::test]
async fn an_unlisted_origin_never_reaches_the_route() {
    let flag = Arc::new(AtomicBool::new(false));
    let config = Cors {
        allowed_origins: vec!["https://app.example.test".to_string()],
        allow_credentials: true,
    };
    let rocket = rocket::build()
        .manage(flag.clone())
        .mount("/", rocket::routes![record])
        .attach(CorsFairing::new(&config));
    let client = Client::untracked(rocket).await.expect("rocket builds");
    let response = client
        .post("/record")
        .header(Header::new("Origin", "https://evil.example.test"))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Forbidden);
    assert!(!flag.load(Ordering::SeqCst));
}

#[tokio::test]
async fn a_preflight_for_post_is_answered() {
    let client = CorsRig::client(&[], false).await;
    let response = client
        .req(Method::Options, "/ping")
        .header(Header::new("Origin", "https://example.test"))
        .header(Header::new("Access-Control-Request-Method", "POST"))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::NoContent);
    let methods = response
        .headers()
        .get_one("access-control-allow-methods")
        .expect("allow-methods header");
    assert!(methods.contains("POST"));
}

#[tokio::test]
async fn a_preflight_for_delete_is_forbidden() {
    let client = CorsRig::client(&[], false).await;
    let response = client
        .req(Method::Options, "/ping")
        .header(Header::new("Origin", "https://example.test"))
        .header(Header::new("Access-Control-Request-Method", "DELETE"))
        .dispatch()
        .await;
    assert_eq!(response.status(), Status::Forbidden);
}
