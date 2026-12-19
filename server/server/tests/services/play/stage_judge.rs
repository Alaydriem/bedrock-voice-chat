//! Which registry answers count toward a play boot stage's limit.

use bvc_server_lib::services::EnrollmentError;
use bvc_server_lib::services::play::{PlayError, PlayStageJudge, PlayStageVerdict};
use common::structs::relay::enroll::{EnrollRefuseReason, PlayPreflightOutcome};

fn judge(error: impl Into<anyhow::Error>) -> PlayStageVerdict {
    PlayStageJudge::judge_error(&error.into())
}

#[test]
fn a_registry_without_play_stops_at_once() {
    assert_eq!(
        judge(EnrollmentError::PlayNotOffered { version: 2 }),
        PlayStageVerdict::Stops(PlayStageJudge::NOT_OFFERED)
    );
    assert_eq!(
        judge(EnrollmentError::refused(EnrollRefuseReason::PlayUnavailable)),
        PlayStageVerdict::Stops(PlayStageJudge::UNAVAILABLE)
    );
}

#[test]
fn no_shared_protocol_version_stops_at_once() {
    assert_eq!(
        judge(EnrollmentError::NoCommonVersion),
        PlayStageVerdict::Stops(PlayStageJudge::NO_COMMON_VERSION)
    );
}

#[test]
fn a_rate_limited_refusal_waits() {
    assert_eq!(
        judge(EnrollmentError::refused(EnrollRefuseReason::RateLimited)),
        PlayStageVerdict::Waits
    );
}

#[test]
fn other_refusals_count() {
    for reason in [
        EnrollRefuseReason::CsrRejected,
        EnrollRefuseReason::NoObservedAddress,
        EnrollRefuseReason::AddressCgnat,
    ] {
        assert_eq!(judge(EnrollmentError::refused(reason)), PlayStageVerdict::Counts, "{reason:?}");
    }
}

#[test]
fn a_bad_chain_from_the_registry_counts() {
    assert_eq!(judge(PlayError::WrongKey), PlayStageVerdict::Counts);
    assert_eq!(
        judge(PlayError::WrongNames { name: "x".to_string() }),
        PlayStageVerdict::Counts
    );
    assert_eq!(
        judge(PlayError::ChainDoesNotParse("bad".to_string())),
        PlayStageVerdict::Counts
    );
}

#[test]
fn transport_errors_and_timeouts_never_count() {
    assert_eq!(judge(EnrollmentError::Connect("down".to_string())), PlayStageVerdict::Uncounted);
    assert_eq!(judge(EnrollmentError::Transport("reset".to_string())), PlayStageVerdict::Uncounted);
    assert_eq!(
        judge(EnrollmentError::Unexpected { expected: "Ready" }),
        PlayStageVerdict::Uncounted
    );
    assert_eq!(
        judge(PlayError::RegistryTimeout(std::time::Duration::from_secs(30))),
        PlayStageVerdict::Uncounted
    );
    assert_eq!(judge(PlayError::ScriptedFailure), PlayStageVerdict::Uncounted);
}

#[test]
fn a_registry_internal_failure_never_counts() {
    assert_eq!(
        judge(EnrollmentError::refused(EnrollRefuseReason::Internal)),
        PlayStageVerdict::Uncounted
    );
}

#[test]
fn rate_limited_outcome_waits_and_failed_outcomes_count() {
    assert_eq!(
        PlayStageJudge::judge_outcome(&PlayPreflightOutcome::RateLimited { retry_after_secs: 60 }),
        PlayStageVerdict::Waits
    );
    let address = "203.0.113.9".to_string();
    for outcome in [
        PlayPreflightOutcome::Refused { address: address.clone(), port: 443 },
        PlayPreflightOutcome::TimedOut { address: address.clone(), port: 443 },
        PlayPreflightOutcome::WrongService { address: address.clone(), port: 443 },
        PlayPreflightOutcome::AddressNotPublic { address: address.clone() },
        PlayPreflightOutcome::AddressCgnat { address: address.clone() },
    ] {
        assert_eq!(PlayStageJudge::judge_outcome(&outcome), PlayStageVerdict::Counts, "{outcome:?}");
    }
}

#[test]
fn the_reason_names_the_refusal() {
    let error: anyhow::Error = EnrollmentError::refused(EnrollRefuseReason::CsrRejected).into();
    assert_eq!(PlayStageJudge::reason(&error), "CsrRejected");
}
