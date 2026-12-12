use std::time::Duration;

use bvc_server_lib::config::AcmeProviderKind;
use bvc_server_lib::services::acme::{AcmeError, DnsFailure, IssuanceRetry};

fn dns(failure: DnsFailure) -> AcmeError {
    AcmeError::Dns {
        provider: AcmeProviderKind::AcmeDns,
        failure,
        domain: "a.example".to_string(),
        detail: "detail".to_string(),
    }
}

#[test]
fn transient_errors_wait_30_then_60_then_stop() {
    let error = dns(DnsFailure::Unreachable);
    assert_eq!(
        IssuanceRetry::delay_after(1, &error),
        Some(Duration::from_secs(30))
    );
    assert_eq!(
        IssuanceRetry::delay_after(2, &error),
        Some(Duration::from_secs(60))
    );
    assert_eq!(IssuanceRetry::delay_after(3, &error), None);
}

#[test]
fn permanent_errors_are_not_retried() {
    for failure in [DnsFailure::Credentials, DnsFailure::Domain, DnsFailure::Record] {
        assert_eq!(
            IssuanceRetry::delay_after(1, &dns(failure)),
            None,
            "{failure:?} must not be retried"
        );
    }
}
