use crate::audio::NativeDeviceId;

/// The wait for one device that failed to open.
#[derive(Debug)]
pub(super) struct Waiting {
    /// The device that was there at the last look. `None` when there was none.
    last_seen: Option<NativeDeviceId>,
}

impl Waiting {
    pub(super) fn new(last_seen: Option<NativeDeviceId>) -> Self {
        Self { last_seen }
    }

    /// Records the device that is there at this look, and returns whether it is one that was not
    /// there at the last look.
    pub(super) fn look(&mut self, present: Option<NativeDeviceId>) -> bool {
        let appeared = present.is_some() && present != self.last_seen;
        self.last_seen = present;
        appeared
    }
}
