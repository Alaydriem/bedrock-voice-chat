use bvc_server_lib::config::AcmeProviderKind;
use bvc_server_lib::services::acme::{AcmeError, CloudflareProvider, DnsFailure};
use serde_json::json;

use super::stub::{StubServer, StubState};

fn zone_found(state: &StubState) {
    state.responses.lock().unwrap().push((
        "/zones".to_string(),
        json!({"success": true, "result": [{"id": "zone-123", "name": "example.com"}]}),
    ));
}

async fn publish_err(stub: &StubServer) -> (DnsFailure, String, String) {
    let provider = CloudflareProvider::new_with_base("cf-token", &stub.base_url);
    match provider.publish_txt("voice.example.com", "txt-value").await {
        Err(AcmeError::Dns {
            provider: AcmeProviderKind::Cloudflare,
            failure,
            domain,
            detail,
        }) => (failure, domain, detail),
        other => panic!("expected a Cloudflare DNS error, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bad_token_is_credentials() {
    let stub = StubServer::launch().await;
    stub.state.responses.lock().unwrap().push((
        "/zones".to_string(),
        json!({"success": false, "errors": [{"code": 1000, "message": "Invalid API Token"}], "result": null}),
    ));

    let (failure, _, detail) = publish_err(&stub).await;
    assert_eq!(failure, DnsFailure::Credentials);
    assert!(detail.contains("Invalid API Token"), "{detail}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_visible_zone_is_domain() {
    let stub = StubServer::launch().await;
    stub.state.responses.lock().unwrap().push((
        "/zones".to_string(),
        json!({"success": true, "result": []}),
    ));

    let (failure, domain, _) = publish_err(&stub).await;
    assert_eq!(failure, DnsFailure::Domain);
    assert_eq!(domain, "voice.example.com");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn record_create_failure_is_record() {
    let stub = StubServer::launch().await;
    // The dns_records prefix must be checked before /zones.
    stub.state.responses.lock().unwrap().push((
        "/zones/zone-123/dns_records".to_string(),
        json!({"success": false, "errors": [{"message": "Record already exists."}]}),
    ));
    zone_found(&stub.state);

    let (failure, _, detail) = publish_err(&stub).await;
    assert_eq!(failure, DnsFailure::Record);
    assert!(detail.contains("Record already exists."), "{detail}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rate_limit_is_unreachable_not_credentials() {
    let stub = StubServer::launch().await;
    stub.state
        .statuses
        .lock()
        .unwrap()
        .push(("/zones".to_string(), 429));

    let (failure, _, _) = publish_err(&stub).await;
    assert_eq!(failure, DnsFailure::Unreachable);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reply_without_success_is_credentials() {
    let stub = StubServer::launch().await;

    let (failure, _, detail) = publish_err(&stub).await;
    assert_eq!(failure, DnsFailure::Credentials);
    assert_eq!(detail, "Cloudflare gave no reason");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn publish_finds_zone_and_creates_txt_record() {
    let stub = StubServer::launch().await;
    // Order matters: the dns_records prefix must be checked before /zones.
    stub.state.responses.lock().unwrap().push((
        "/zones/zone-123/dns_records".to_string(),
        json!({"success": true, "result": {"id": "rec-1"}}),
    ));
    stub.state.responses.lock().unwrap().push((
        "/zones".to_string(),
        json!({"success": true, "result": [{"id": "zone-123", "name": "example.com"}]}),
    ));

    let provider = CloudflareProvider::new_with_base("cf-token", &stub.base_url);
    provider
        .publish_txt("voice.example.com", "txt-value")
        .await
        .unwrap();

    let requests = stub.state.requests.lock().unwrap().clone();
    let create = requests
        .iter()
        .find(|r| r.method == "POST")
        .expect("a record-create POST must happen");
    assert!(create.path.starts_with("/zones/zone-123/dns_records"));
    assert_eq!(create.authorization.as_deref(), Some("Bearer cf-token"));
    let body = create.body.as_ref().unwrap();
    assert_eq!(body["type"], "TXT");
    assert_eq!(body["name"], "_acme-challenge.voice.example.com");
    assert_eq!(body["content"], "txt-value");

    let lookups: Vec<_> = requests.iter().filter(|r| r.method == "GET").collect();
    assert!(!lookups.is_empty(), "zone lookup must happen before create");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cleanup_deletes_matching_records() {
    let stub = StubServer::launch().await;
    stub.state.responses.lock().unwrap().push((
        "/zones/zone-123/dns_records".to_string(),
        json!({"success": true, "result": [{"id": "rec-9"}]}),
    ));
    stub.state.responses.lock().unwrap().push((
        "/zones".to_string(),
        json!({"success": true, "result": [{"id": "zone-123", "name": "example.com"}]}),
    ));

    let provider = CloudflareProvider::new_with_base("cf-token", &stub.base_url);
    provider.cleanup_txt("voice.example.com").await.unwrap();

    let requests = stub.state.requests.lock().unwrap().clone();
    let delete = requests
        .iter()
        .find(|r| r.method == "DELETE")
        .expect("a DELETE must happen");
    assert!(delete.path.ends_with("/dns_records/rec-9"));
}
