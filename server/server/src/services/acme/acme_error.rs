use crate::config::AcmeProviderKind;

use super::AcmeChallengeError;
use super::provider::{DnsAdvice, DnsFailure, DnsProviderGuidance};

/// Why a certificate could not be obtained.
///
/// Every variant's text is the whole problem, so `to_string()` loses nothing.
#[derive(Debug, thiserror::Error)]
pub enum AcmeError {
    #[error("{}", Self::dns_problem(*provider, *failure, domain, detail))]
    Dns {
        provider: AcmeProviderKind,
        failure: DnsFailure,
        domain: String,
        detail: String,
    },
    #[error("the certificate authority refused the {step}: {detail}")]
    CaRejected {
        step: &'static str,
        status: Option<u16>,
        detail: String,
    },
    #[error("could not reach the certificate authority at {directory}: {detail}")]
    CaUnreachable { directory: String, detail: String },
    #[error(transparent)]
    Challenge(#[from] AcmeChallengeError),
    #[error("storing ACME state: {0:#}")]
    Storage(#[source] anyhow::Error),
}

impl AcmeError {
    pub fn is_transient(&self) -> bool {
        match self {
            Self::Dns { failure, .. } => failure.is_transient(),
            Self::CaUnreachable { .. } => true,
            Self::CaRejected { status, .. } => status.is_some_and(|s| s >= 500),
            Self::Challenge(_) | Self::Storage(_) => false,
        }
    }

    pub fn advice(&self) -> DnsAdvice {
        match self {
            Self::Dns {
                provider,
                failure,
                domain,
                ..
            } => DnsProviderGuidance::new(*provider).advice(*failure, domain),
            Self::CaRejected { .. } => DnsAdvice::new(
                vec![],
                "Read the certificate authority's message above. If it names a rate limit, wait for it to pass before you restart.".to_string(),
            ),
            Self::CaUnreachable { .. } => DnsAdvice::new(
                vec!["tls.acme.directory"],
                "Check that this machine can reach the ACME directory in this setting, then restart the server.".to_string(),
            ),
            Self::Challenge(_) | Self::Storage(_) => DnsAdvice::new(
                vec![],
                "Restart the server. If this happens again, report it with the full log.".to_string(),
            ),
        }
    }

    fn dns_problem(
        provider: AcmeProviderKind,
        failure: DnsFailure,
        domain: &str,
        detail: &str,
    ) -> String {
        let provider = provider.as_str();
        match failure {
            DnsFailure::Credentials => {
                format!("the DNS provider ({provider}) rejected the credentials: {detail}")
            }
            DnsFailure::Domain => {
                format!("the DNS provider ({provider}) cannot manage {domain}: {detail}")
            }
            DnsFailure::Record => format!(
                "the DNS provider ({provider}) refused the challenge record for {domain}: {detail}"
            ),
            DnsFailure::Unreachable => {
                format!("could not reach the DNS provider ({provider}): {detail}")
            }
            DnsFailure::Propagation => format!(
                "public DNS did not show the challenge record for {domain} after {detail}"
            ),
        }
    }
}
