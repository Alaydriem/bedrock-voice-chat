//! The boot status an embedded mod reads.

use bvc_server_lib::runtime::ServerStatusSlot;
use common::structs::server::{PreflightStatus, ServerPhase, TlsSource};

const HELP: &str = "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/#nothing-answered-on-the-port";

fn attempt(attempt: u32, outcome: &str, counted: bool) -> PreflightStatus {
    PreflightStatus {
        attempt,
        max: 3,
        last_outcome: Some(outcome.to_string()),
        probed_port: Some(443),
        retry_in_secs: Some(15),
        counted,
    }
}

#[test]
fn a_counted_failure_sets_the_help_url_and_an_uncounted_wait_clears_it() {
    let slot = ServerStatusSlot::new(TlsSource::Play, 443, 443);

    slot.record_preflight(attempt(1, "Refused", true), Some("203.0.113.9".to_string()), Some(HELP));
    assert_eq!(slot.snapshot().help_url.as_deref(), Some(HELP));
    assert_eq!(slot.snapshot().address.as_deref(), Some("203.0.113.9"));

    slot.record_preflight(attempt(1, "RateLimited", false), None, None);
    let status = slot.snapshot();
    assert_eq!(status.help_url, None);
    assert_eq!(status.address.as_deref(), Some("203.0.113.9"), "a wait keeps the last address");
}

#[test]
fn failed_keeps_the_last_preflight() {
    let slot = ServerStatusSlot::new(TlsSource::Play, 443, 443);
    slot.record_preflight(attempt(3, "Refused", true), Some("203.0.113.9".to_string()), Some(HELP));

    slot.set_failed("Problem: preflight".to_string(), HELP);

    let status = slot.snapshot();
    assert_eq!(status.phase, ServerPhase::Failed);
    assert_eq!(status.preflight, Some(attempt(3, "Refused", true)));
    assert_eq!(status.reason.as_deref(), Some("Problem: preflight"));
    assert_eq!(status.help_url.as_deref(), Some(HELP));
}

#[test]
fn running_clears_reason_and_help() {
    let slot = ServerStatusSlot::new(TlsSource::Acme, 8444, 8443);
    slot.set_failed("earlier".to_string(), HELP);

    slot.set_running("voice.example.com:8444".to_string(), Some("2027-02-11T00:00:00Z".to_string()));

    let status = slot.snapshot();
    assert_eq!(status.phase, ServerPhase::Running);
    assert_eq!(status.reason, None);
    assert_eq!(status.help_url, None);
    assert_eq!(status.connect.as_deref(), Some("voice.example.com:8444"));
}

#[test]
fn phases_seen_records_each_change_once() {
    let slot = ServerStatusSlot::new(TlsSource::Play, 443, 443);
    slot.record_preflight(attempt(1, "Refused", true), None, Some(HELP));
    slot.record_preflight(attempt(2, "Refused", true), None, Some(HELP));
    slot.set_phase(ServerPhase::ClaimingName);
    slot.set_stopped();

    assert_eq!(
        slot.phases_seen(),
        vec![ServerPhase::Starting, ServerPhase::Preflight, ServerPhase::ClaimingName, ServerPhase::Stopped]
    );
}
