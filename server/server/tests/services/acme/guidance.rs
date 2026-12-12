use bvc_server_lib::config::AcmeProviderKind;
use bvc_server_lib::services::acme::{AcmeError, DnsFailure, DnsProviderGuidance};

const PROVIDERS: [AcmeProviderKind; 3] = [
    AcmeProviderKind::Cloudflare,
    AcmeProviderKind::AcmeDns,
    AcmeProviderKind::BvcRelay,
];

const FAILURES: [DnsFailure; 5] = [
    DnsFailure::Credentials,
    DnsFailure::Domain,
    DnsFailure::Record,
    DnsFailure::Unreachable,
    DnsFailure::Propagation,
];

fn dns(provider: AcmeProviderKind, failure: DnsFailure) -> AcmeError {
    AcmeError::Dns {
        provider,
        failure,
        domain: "a.example".to_string(),
        detail: "detail".to_string(),
    }
}

#[test]
fn every_provider_and_failure_has_a_fix() {
    for provider in PROVIDERS {
        let guidance = DnsProviderGuidance::new(provider);
        for failure in FAILURES {
            let fix = guidance.advice(failure, "a.example").fix;
            assert!(!fix.is_empty(), "{provider:?} {failure:?} has no fix");
            assert!(
                fix.to_lowercase().contains("restart"),
                "{provider:?} {failure:?} fix does not say to restart: {fix}"
            );
        }
    }
}

#[test]
fn credentials_name_the_providers_own_settings() {
    let settings = |provider| {
        DnsProviderGuidance::new(provider)
            .advice(DnsFailure::Credentials, "a.example")
            .settings
    };
    assert_eq!(settings(AcmeProviderKind::Cloudflare), vec!["tls.acme.api_token"]);
    assert_eq!(
        settings(AcmeProviderKind::AcmeDns),
        vec!["tls.acme.username", "tls.acme.password"]
    );
    assert!(settings(AcmeProviderKind::BvcRelay).is_empty());
}

#[test]
fn only_cloudflare_rows_mention_cloudflare() {
    for failure in FAILURES {
        for provider in [AcmeProviderKind::AcmeDns, AcmeProviderKind::BvcRelay] {
            let fix = DnsProviderGuidance::new(provider).advice(failure, "a.example").fix;
            assert!(!fix.contains("Cloudflare"), "{provider:?} {failure:?}: {fix}");
        }
        let fix = DnsProviderGuidance::new(AcmeProviderKind::Cloudflare)
            .advice(failure, "a.example")
            .fix;
        assert!(!fix.contains("acme-dns"), "cloudflare {failure:?}: {fix}");
    }
}

#[test]
fn domain_is_substituted() {
    let fix = DnsProviderGuidance::new(AcmeProviderKind::Cloudflare)
        .advice(DnsFailure::Domain, "voice.example.com")
        .fix;
    assert!(fix.contains("voice.example.com"), "{fix}");
}

#[test]
fn transient_classes() {
    let provider = AcmeProviderKind::Cloudflare;
    assert!(dns(provider, DnsFailure::Unreachable).is_transient());
    assert!(dns(provider, DnsFailure::Propagation).is_transient());
    assert!(!dns(provider, DnsFailure::Credentials).is_transient());
    assert!(!dns(provider, DnsFailure::Domain).is_transient());
    assert!(!dns(provider, DnsFailure::Record).is_transient());

    let ca = |status| AcmeError::CaRejected {
        step: "order",
        status,
        detail: "detail".to_string(),
    };
    assert!(ca(Some(503)).is_transient());
    assert!(!ca(Some(400)).is_transient());
}

#[test]
fn dns_error_names_the_provider() {
    let error = AcmeError::Dns {
        provider: AcmeProviderKind::AcmeDns,
        failure: DnsFailure::Credentials,
        domain: "a.example".to_string(),
        detail: "401 Unauthorized".to_string(),
    };
    let text = error.to_string();
    assert!(text.contains("acme-dns"), "{text}");
    assert!(text.contains("401 Unauthorized"), "{text}");
}
