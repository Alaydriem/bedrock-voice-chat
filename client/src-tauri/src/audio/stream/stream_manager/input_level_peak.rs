use common::structs::audio::InputLevel;

/// How the raw meter folds the levels of one batch window into the one it sends.
pub struct InputLevelPeak;

impl InputLevelPeak {
    /// The louder of the two levels. When the pending level is at least as loud it is kept, and
    /// the gate reads open if either level had it open; a louder new level replaces it whole.
    pub fn merge(pending: Option<InputLevel>, level: InputLevel) -> InputLevel {
        match pending {
            Some(prev) if prev.rms >= level.rms => InputLevel {
                rms: prev.rms,
                gate_open: prev.gate_open || level.gate_open,
            },
            _ => level,
        }
    }
}
