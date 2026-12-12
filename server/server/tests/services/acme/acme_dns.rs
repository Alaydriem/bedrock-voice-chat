use bvc_server_lib::config::AcmeProviderKind;
use bvc_server_lib::services::acme::{AcmeDnsProvider, AcmeError, DnsFailure};

use super::stub::StubServer;

async fn publish_with_status(code: u16) -> AcmeError {
    let stub = StubServer::launch().await;
    stub.state
        .statuses
        .lock()
        .unwrap()
        .push(("/update".to_string(), code));
    let provider = AcmeDnsProvider::new(&stub.base_url, "the-user", "the-password", "sub");
    provider
        .publish_txt("voice.example.com", "txt-value")
        .await
        .expect_err("a refused update must fail")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unauthorized_is_credentials() {
    let error = publish_with_status(401).await;
    assert!(
        matches!(
            error,
            AcmeError::Dns {
                provider: AcmeProviderKind::AcmeDns,
                failure: DnsFailure::Credentials,
                ..
            }
        ),
        "{error:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bad_request_is_record() {
    let error = publish_with_status(400).await;
    assert!(
        matches!(
            error,
            AcmeError::Dns {
                provider: AcmeProviderKind::AcmeDns,
                failure: DnsFailure::Record,
                ..
            }
        ),
        "{error:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn publish_posts_update_with_credentials() {
    let stub = StubServer::launch().await;
    let provider = AcmeDnsProvider::new(
        &stub.base_url,
        "the-user",
        "the-password",
        "d420c923-bbd7-4056-ab64-c3ca54c9b3cf",
    );

    provider
        .publish_txt("voice.example.com", "txt-value-43-chars")
        .await
        .unwrap();

    let requests = stub.state.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    let req = &requests[0];
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, "/update");
    assert_eq!(req.api_user.as_deref(), Some("the-user"));
    assert_eq!(req.api_key.as_deref(), Some("the-password"));
    let body = req.body.as_ref().unwrap();
    assert_eq!(body["subdomain"], "d420c923-bbd7-4056-ab64-c3ca54c9b3cf");
    assert_eq!(body["txt"], "txt-value-43-chars");
}
