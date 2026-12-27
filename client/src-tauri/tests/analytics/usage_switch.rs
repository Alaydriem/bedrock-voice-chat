use bvc_client_lib::analytics::{AnalyticsContext, AnalyticsService, PlatformId, UsageSwitch};
use bvc_client_lib::logging::Telemetry;
use common::structs::AnalyticsEvent;
use common::telemetry::Pseudonym;
use std::sync::Arc;

fn build(telemetry: Arc<Telemetry>) -> (UsageSwitch, Arc<AnalyticsService>) {
    let service = Arc::new(AnalyticsService::new(
        telemetry,
        PlatformId::new_shared("00000000-0000-0000-0000-000000000000".to_string()),
        AnalyticsContext::new_shared(Pseudonym::new_shared(b"test")),
    ));
    (UsageSwitch::new(service.clone()), service)
}

#[tokio::test]
async fn a_no_is_off_before_the_save_and_stays_off_when_the_save_fails() {
    let telemetry = Arc::new(Telemetry::new(true));
    let (switch, service) = build(telemetry.clone());
    service.track(AnalyticsEvent::AppStarted, None);

    let result = switch
        .choose(false, || {
            assert!(!telemetry.is_enabled());
            assert!(service.queued().is_empty());
            Err("disk full".to_string())
        })
        .await;

    assert_eq!(result, Err("disk full".to_string()));
    assert!(!telemetry.is_enabled());
}

#[tokio::test]
async fn a_yes_applies_only_after_the_save() {
    let telemetry = Arc::new(Telemetry::new(false));
    let (switch, _service) = build(telemetry.clone());

    let failed = switch.choose(true, || Err("disk full".to_string())).await;
    assert!(failed.is_err());
    assert!(!telemetry.is_enabled());

    let saved = switch
        .choose(true, || {
            assert!(!telemetry.is_enabled());
            Ok(())
        })
        .await;
    assert!(saved.is_ok());
    assert!(telemetry.is_enabled());
}

#[tokio::test]
async fn the_last_choice_wins() {
    let telemetry = Arc::new(Telemetry::from_choice(None));
    let (switch, _service) = build(telemetry.clone());

    let (yes, no) = tokio::join!(
        switch.choose(true, || Ok(())),
        switch.choose(false, || Ok(()))
    );
    assert!(yes.is_ok() && no.is_ok());
    assert!(!telemetry.is_enabled());

    let (no, yes) = tokio::join!(
        switch.choose(false, || Ok(())),
        switch.choose(true, || Ok(()))
    );
    assert!(no.is_ok() && yes.is_ok());
    assert!(telemetry.is_enabled());
}
