use common::structs::relay::enroll::EnrollRefuseReason;

/// What the registry answered to one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestOutcome {
    Ok,
    Refused(EnrollRefuseReason),
    // The registry failed on its side, answered as `Internal`.
    Error,
}

impl RequestOutcome {
    /// The outcome for a refusal sent with `reason`. `Internal` is the registry's own failure.
    pub fn refused(reason: EnrollRefuseReason) -> Self {
        match reason {
            EnrollRefuseReason::Internal => Self::Error,
            reason => Self::Refused(reason),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Refused(_) => "refused",
            Self::Error => "error",
        }
    }

    /// The refusal's variant name, only for a refusal.
    pub fn refuse_reason(&self) -> Option<String> {
        match self {
            Self::Refused(reason) => Some(format!("{reason:?}")),
            _ => None,
        }
    }
}
