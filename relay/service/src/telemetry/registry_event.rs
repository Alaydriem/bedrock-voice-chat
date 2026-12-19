use common::structs::relay::enroll::EnrollRefuseReason;

use super::{RegistrySnapshot, RequestOutcome, UsageSnapshot};

/// One thing the registry reports. Per-request events are about a node; the rest are about
/// the registry itself.
#[derive(Debug, Clone, PartialEq)]
pub enum RegistryEvent {
    Enrolled {
        outcome: RequestOutcome,
    },
    PlayPreflight {
        // A `PlayPreflightOutcome::kind()` value, or `RequestRefused` when the request was
        // refused before any probe.
        outcome_kind: &'static str,
        address_declared: bool,
        // `ipv4`, `ipv6`, or `unknown` when no address could be read.
        address_family: &'static str,
        refuse_reason: Option<EnrollRefuseReason>,
    },
    PlayNameClaimed {
        outcome: RequestOutcome,
        // `new` or `existing`, on success.
        claim: Option<&'static str>,
    },
    PlayCertificateIssued {
        outcome: RequestOutcome,
        // `first` or `renewal`, on success.
        issue: Option<&'static str>,
    },
    // What the registry did in the last interval.
    Usage(UsageSnapshot),
    // The registry's live counts.
    Snapshot(RegistrySnapshot),
}

impl RegistryEvent {
    pub const REQUEST_REFUSED: &'static str = "RequestRefused";

    pub fn name(&self) -> &'static str {
        match self {
            Self::Enrolled { .. } => "Registry::Enrolled",
            Self::PlayPreflight { .. } => "Registry::PlayPreflight",
            Self::PlayNameClaimed { .. } => "Registry::PlayNameClaimed",
            Self::PlayCertificateIssued { .. } => "Registry::PlayCertificateIssued",
            Self::Usage(_) => "Registry::Usage",
            Self::Snapshot(_) => "Registry::Snapshot",
        }
    }
}
