use crate::config::AcmeProviderKind;

use super::{DnsAdvice, DnsFailure};

/// The settings and fix text for each DNS-01 provider and failure class.
///
/// The only place that holds operator text specific to one provider.
pub struct DnsProviderGuidance {
    kind: AcmeProviderKind,
}

impl DnsProviderGuidance {
    pub fn new(kind: AcmeProviderKind) -> Self {
        Self { kind }
    }

    pub fn advice(&self, failure: DnsFailure, domain: &str) -> DnsAdvice {
        match self.kind {
            AcmeProviderKind::Cloudflare => Self::cloudflare(failure, domain),
            AcmeProviderKind::AcmeDns => Self::acme_dns(failure, domain),
            AcmeProviderKind::BvcRelay => Self::bvc_relay(failure),
        }
    }

    fn cloudflare(failure: DnsFailure, domain: &str) -> DnsAdvice {
        match failure {
            DnsFailure::Credentials => DnsAdvice::new(
                vec!["tls.acme.api_token"],
                "Create a Cloudflare API token with the Zone > DNS > Edit permission, put it in this setting, and restart the server.".to_string(),
            ),
            DnsFailure::Domain => DnsAdvice::new(
                vec!["tls.acme.api_token"],
                format!("Add the zone that contains {domain} to the token's Zone Resources, or check that {domain} is in this Cloudflare account. Then restart the server."),
            ),
            DnsFailure::Record => DnsAdvice::new(
                vec!["tls.acme.api_token"],
                format!("Check that the token can edit DNS records in the zone for {domain}, then restart the server."),
            ),
            DnsFailure::Unreachable => DnsAdvice::new(
                vec![],
                "Check that this machine can reach api.cloudflare.com, then restart the server.".to_string(),
            ),
            DnsFailure::Propagation => DnsAdvice::new(
                vec![],
                format!("Check that the nameservers for {domain} are the ones Cloudflare assigned to the zone, then restart the server."),
            ),
        }
    }

    fn acme_dns(failure: DnsFailure, domain: &str) -> DnsAdvice {
        match failure {
            DnsFailure::Credentials => DnsAdvice::new(
                vec!["tls.acme.username", "tls.acme.password"],
                "Set these to the values your acme-dns registration returned, then restart the server.".to_string(),
            ),
            DnsFailure::Domain => DnsAdvice::new(
                vec!["tls.acme.subdomain"],
                "Set this to the subdomain your acme-dns registration returned, then restart the server.".to_string(),
            ),
            DnsFailure::Record => DnsAdvice::new(
                vec!["tls.acme.subdomain"],
                "Check that your acme-dns server accepts updates for this subdomain, then restart the server.".to_string(),
            ),
            DnsFailure::Unreachable => DnsAdvice::new(
                vec!["tls.acme.server_url"],
                "Check that this machine can reach the acme-dns server in this setting, then restart the server.".to_string(),
            ),
            DnsFailure::Propagation => DnsAdvice::new(
                vec![],
                format!("Check that _acme-challenge.{domain} is a CNAME to the fulldomain your acme-dns registration returned, then restart the server."),
            ),
        }
    }

    fn bvc_relay(failure: DnsFailure) -> DnsAdvice {
        match failure {
            DnsFailure::Credentials => DnsAdvice::new(
                vec![],
                "The BVC registry refused this server. Read the reason above, then restart the server.".to_string(),
            ),
            DnsFailure::Domain => DnsAdvice::new(
                vec!["tls.names"],
                "Put the name the BVC registry assigned to this server in this setting, then restart the server.".to_string(),
            ),
            DnsFailure::Record => DnsAdvice::new(
                vec![],
                "The BVC registry refused the challenge record. Read the reason above, then restart the server.".to_string(),
            ),
            DnsFailure::Unreachable => DnsAdvice::new(
                vec![],
                "Check that this machine can reach the BVC registry, then restart the server.".to_string(),
            ),
            DnsFailure::Propagation => DnsAdvice::new(
                vec![],
                "The BVC registry's DNS did not publish the challenge in time. Restart the server to try again.".to_string(),
            ),
        }
    }
}
