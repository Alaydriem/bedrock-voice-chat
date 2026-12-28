use std::sync::Arc;
use std::time::{Duration, Instant};

use bvc_server_lib::services::UpdateService;
use common::errors::UpdateCheckError;
use common::structs::update::UpdateStatus;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::acme::stub::StubServer;

const BETA: &str = "/beta.json";
const STABLE: &str = "/latest.json";

struct Releases;

impl Releases {
    // A manifest left out answers 404, as a channel with no release does.
    async fn publish(manifests: &[(&str, &str)]) -> StubServer {
        let stub = StubServer::launch().await;
        for file in [BETA, STABLE] {
            match manifests.iter().find(|(name, _)| *name == file) {
                Some((_, version)) => stub
                    .state
                    .responses
                    .lock()
                    .unwrap()
                    .push((file.to_string(), json!({ "display_version": version }))),
                None => Self::answer(&stub, file, 404),
            }
        }
        stub
    }

    fn answer(stub: &StubServer, file: &str, status: u16) {
        stub.state
            .statuses
            .lock()
            .unwrap()
            .insert(0, (file.to_string(), status));
    }

    async fn check(stub: &StubServer, current: &str) -> Result<UpdateStatus, UpdateCheckError> {
        UpdateService::new(stub.base_url.clone(), current)
            .expect("a semver version")
            .check()
            .await
    }

    async fn latest(stub: &StubServer, current: &str) -> Option<String> {
        Self::check(stub, current).await.expect("a check result").latest
    }
}

#[tokio::test]
async fn beta_build_reports_a_newer_beta() {
    let stub = Releases::publish(&[(BETA, "1.0.0-beta.10")]).await;

    assert_eq!(
        Releases::latest(&stub, "1.0.0-beta.9").await.as_deref(),
        Some("1.0.0-beta.10")
    );
}

#[tokio::test]
async fn beta_build_reports_the_stable_release() {
    let stub = Releases::publish(&[(BETA, "1.0.0-beta.37"), (STABLE, "1.0.0")]).await;

    assert_eq!(
        Releases::latest(&stub, "1.0.0-beta.37").await.as_deref(),
        Some("1.0.0")
    );
}

#[tokio::test]
async fn stable_build_never_reads_the_beta_manifest() {
    let stub = Releases::publish(&[(BETA, "1.1.0-beta.1"), (STABLE, "1.0.0")]).await;

    assert_eq!(Releases::latest(&stub, "1.0.0").await, None);
    let requests = stub.state.requests.lock().unwrap();
    assert!(requests.iter().all(|request| request.path != BETA));
}

#[tokio::test]
async fn same_or_older_release_is_not_an_update() {
    let stub = Releases::publish(&[(BETA, "1.0.0-beta.37")]).await;

    assert_eq!(Releases::latest(&stub, "1.0.0-beta.37").await, None);
    assert_eq!(Releases::latest(&stub, "1.0.0-beta.38").await, None);
}

#[tokio::test]
async fn no_published_release_is_not_an_error() {
    let stub = Releases::publish(&[]).await;

    assert_eq!(Releases::latest(&stub, "1.0.0-beta.37").await, None);
}

#[tokio::test]
async fn one_failed_manifest_does_not_hide_the_other() {
    let stub = Releases::publish(&[(BETA, "1.0.0-beta.38")]).await;
    Releases::answer(&stub, STABLE, 500);

    assert_eq!(
        Releases::latest(&stub, "1.0.0-beta.37").await.as_deref(),
        Some("1.0.0-beta.38")
    );
}

#[tokio::test]
async fn a_failure_with_no_update_found_is_an_error() {
    let stub = Releases::publish(&[(BETA, "1.0.0-beta.37")]).await;
    Releases::answer(&stub, STABLE, 500);

    assert_eq!(
        Releases::check(&stub, "1.0.0-beta.37").await,
        Err(UpdateCheckError::Status(500))
    );
}

#[tokio::test]
async fn a_page_that_is_not_a_manifest_is_an_error() {
    let page = Releases::publish(&[]).await;
    page.state.statuses.lock().unwrap().clear();
    page.state
        .responses
        .lock()
        .unwrap()
        .push((STABLE.to_string(), json!("<html>maintenance</html>")));
    let markup = Releases::publish(&[(STABLE, "<b>hi</b>")]).await;

    for stub in [&page, &markup] {
        assert!(matches!(
            Releases::check(stub, "1.0.0").await,
            Err(UpdateCheckError::Manifest(_))
        ));
    }
}

#[tokio::test]
async fn spawn_daily_repeats_after_a_failure() {
    let stub = Releases::publish(&[]).await;
    Releases::answer(&stub, STABLE, 500);
    let service = Arc::new(UpdateService::new(stub.base_url.clone(), "1.0.0").unwrap());
    let checks = || {
        let requests = stub.state.requests.lock().unwrap();
        requests.iter().filter(|request| request.path == STABLE).count()
    };

    let cancel = CancellationToken::new();
    let task = service.spawn_daily(Duration::from_millis(50), cancel.clone());
    let deadline = Instant::now() + Duration::from_secs(2);
    while checks() < 2 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(checks() >= 2, "a failed check ended the schedule");

    cancel.cancel();
    tokio::time::timeout(Duration::from_secs(1), task)
        .await
        .expect("a cancelled schedule ends")
        .expect("the schedule does not panic");
}
