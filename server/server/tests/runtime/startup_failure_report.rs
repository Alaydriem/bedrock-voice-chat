use anyhow::anyhow;
use bvc_server_lib::config::AcmeProviderKind;
use bvc_server_lib::runtime::StartupFailureReport;
use bvc_server_lib::services::HostKind;
use bvc_server_lib::services::acme::{AcmeError, DnsFailure};

fn dns(provider: AcmeProviderKind, failure: DnsFailure, detail: &str) -> anyhow::Error {
    anyhow::Error::from(AcmeError::Dns {
        provider,
        failure,
        domain: "voice.example.com".to_string(),
        detail: detail.to_string(),
    })
}

fn cf_creds() -> anyhow::Error {
    dns(
        AcmeProviderKind::Cloudflare,
        DnsFailure::Credentials,
        "Invalid API Token",
    )
}

#[test]
fn fabric_prefixes_the_setting() {
    let text = StartupFailureReport::render(&cf_creds(), HostKind::Fabric);
    assert!(text.contains("Bedrock Voice Chat did not start."), "{text}");
    assert!(
        text.contains(
            "Problem: the DNS provider (cloudflare) rejected the credentials: Invalid API Token"
        ),
        "{text}"
    );
    assert!(
        text.contains("Setting: embedded-config.server.tls.acme.api_token"),
        "{text}"
    );
    assert!(text.lines().any(|l| l.starts_with("Fix:     ")), "{text}");
}

#[test]
fn standalone_has_no_prefix() {
    let text = StartupFailureReport::render(&cf_creds(), HostKind::Standalone);
    assert!(text.contains("Setting: server.tls.acme.api_token"), "{text}");
    assert!(!text.contains("embedded-config"), "{text}");
}

#[test]
fn two_settings_use_the_plural_line() {
    let error = dns(AcmeProviderKind::AcmeDns, DnsFailure::Credentials, "401");
    let text = StartupFailureReport::render(&error, HostKind::Paper);
    assert!(
        text.contains(
            "Settings: embedded-config.server.tls.acme.username, embedded-config.server.tls.acme.password"
        ),
        "{text}"
    );
}

#[test]
fn context_does_not_hide_the_advice() {
    let error = cf_creds().context("booting");
    let text = StartupFailureReport::render(&error, HostKind::Standalone);
    assert!(text.contains("Setting: server.tls.acme.api_token"), "{text}");
    assert!(text.contains("Fix:"), "{text}");
}

#[test]
fn no_settings_omits_the_line() {
    let error = dns(AcmeProviderKind::Cloudflare, DnsFailure::Propagation, "300 s");
    let text = StartupFailureReport::render(&error, HostKind::Standalone);
    assert!(!text.contains("Setting"), "{text}");
    assert!(text.contains("Fix:"), "{text}");
}

#[test]
fn other_failures_show_the_full_chain() {
    let error = anyhow!("inner").context("outer");
    let text = StartupFailureReport::render(&error, HostKind::Standalone);
    assert!(text.contains("Problem: outer: inner"), "{text}");
    assert!(!text.contains("Fix:"), "{text}");
}
