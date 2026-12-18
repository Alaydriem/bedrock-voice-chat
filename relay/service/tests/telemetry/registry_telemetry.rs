//! What the registry would send, without sending it.

use bvc_relay_service::telemetry::{RegistryEvent, RegistryTelemetry, RequestOutcome};
use common::structs::relay::enroll::EnrollRefuseReason;

#[tokio::test]
async fn absent_telemetry_block_sends_nothing() {
    let (telemetry, task) = RegistryTelemetry::new_shared(None, "registry-node");

    telemetry.record("node-a", RegistryEvent::Enrolled { outcome: RequestOutcome::Ok });

    assert!(task.is_none());
    assert!(!telemetry.is_enabled());
    assert!(telemetry.recorded().is_empty());
}

#[test]
fn an_internal_refusal_is_an_error_not_a_refusal() {
    let outcome = RequestOutcome::refused(EnrollRefuseReason::Internal);

    assert_eq!(outcome.as_str(), "error");
    assert_eq!(outcome.refuse_reason(), None);
}

#[test]
fn the_reason_is_sent_only_with_a_refusal() {
    assert_eq!(
        RequestOutcome::refused(EnrollRefuseReason::RateLimited).refuse_reason(),
        Some("RateLimited".to_string())
    );
    assert_eq!(RequestOutcome::Ok.refuse_reason(), None);
}

#[test]
fn events_are_keyed_by_the_node_hash() {
    let telemetry = RegistryTelemetry::new_recording();

    telemetry.record(
        "node-a",
        RegistryEvent::PlayNameClaimed { outcome: RequestOutcome::Ok, claim: Some("new") },
    );

    let recorded = telemetry.recorded();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].distinct_id, common::telemetry::NodeHash::of("node-a"));
    assert_eq!(recorded[0].event, "Registry::PlayNameClaimed");
}
