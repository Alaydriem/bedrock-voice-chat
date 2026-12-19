use common::structs::relay::enroll::{EnrollRefuseReason, PlayPreflightOutcome};

use super::{PlayError, PlayStageVerdict};
use crate::services::EnrollmentError;

/// Decides whether an answer from the registry counts toward a stage's limit.
///
/// Only concrete answers count. A registry that cannot be reached, or that does not answer in
/// time, never stops a server: an outage would otherwise stop every server that boots during it.
pub struct PlayStageJudge;

impl PlayStageJudge {
    pub const NOT_OFFERED: &'static str =
        "Registry is older than enrollment version 3 and has no play names. Upgrade the registry.";
    pub const UNAVAILABLE: &'static str = "Registry does not offer play names.";
    pub const NO_COMMON_VERSION: &'static str =
        "Registry and this server share no enrollment protocol version. Upgrade the older one.";

    pub fn judge_error(error: &anyhow::Error) -> PlayStageVerdict {
        if let Some(enrollment) = error.downcast_ref::<EnrollmentError>() {
            return match enrollment {
                EnrollmentError::PlayNotOffered { .. } => PlayStageVerdict::Stops(Self::NOT_OFFERED),
                EnrollmentError::NoCommonVersion => PlayStageVerdict::Stops(Self::NO_COMMON_VERSION),
                EnrollmentError::Refused { reason, .. } => match reason {
                    EnrollRefuseReason::PlayUnavailable => PlayStageVerdict::Stops(Self::UNAVAILABLE),
                    EnrollRefuseReason::NoCommonVersion => {
                        PlayStageVerdict::Stops(Self::NO_COMMON_VERSION)
                    }
                    EnrollRefuseReason::RateLimited => PlayStageVerdict::Waits,
                    // The registry answers Internal for its own failures, such as a database outage
                    EnrollRefuseReason::Internal => PlayStageVerdict::Uncounted,
                    _ => PlayStageVerdict::Counts,
                },
                EnrollmentError::Connect(_)
                | EnrollmentError::Transport(_)
                | EnrollmentError::Unexpected { .. }
                | EnrollmentError::Wire(_) => PlayStageVerdict::Uncounted,
            };
        }

        match error.downcast_ref::<PlayError>() {
            Some(
                PlayError::WrongNames { .. }
                | PlayError::WrongKey
                | PlayError::ChainDoesNotParse(_)
                | PlayError::LeafDoesNotParse(_)
                | PlayError::MalformedSan(_),
            ) => PlayStageVerdict::Counts,
            _ => PlayStageVerdict::Uncounted,
        }
    }

    pub fn judge_outcome(outcome: &PlayPreflightOutcome) -> PlayStageVerdict {
        match outcome {
            PlayPreflightOutcome::RateLimited { .. } => PlayStageVerdict::Waits,
            _ => PlayStageVerdict::Counts,
        }
    }

    /// The refusal reason for an operator, when the answer was a refusal.
    pub fn reason(error: &anyhow::Error) -> String {
        if let Some(EnrollmentError::Refused { reason, .. }) = error.downcast_ref::<EnrollmentError>() {
            return format!("{reason:?}");
        }
        match error.downcast_ref::<PlayError>() {
            Some(PlayError::WrongNames { .. }) => "WrongNames".to_string(),
            Some(PlayError::WrongKey) => "WrongKey".to_string(),
            Some(PlayError::ChainDoesNotParse(_)) => "ChainDoesNotParse".to_string(),
            Some(PlayError::LeafDoesNotParse(_)) => "LeafDoesNotParse".to_string(),
            Some(PlayError::MalformedSan(_)) => "MalformedSan".to_string(),
            _ => "Unknown".to_string(),
        }
    }
}
