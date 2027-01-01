use crate::audio::NativeDeviceId;
use common::structs::audio::AudioDeviceType;

mod waiting;

use waiting::Waiting;

/// Decides when a device that could not be opened is worth another try.
///
/// The rebuild breaker stops after about half a minute, so a device plugged in later stayed
/// silent. Trying again on a timer would pay forever for a permanent fault. This reports only a
/// change in what is there: a device that appears, or a different system default. A device that
/// never left, such as one another application holds, reports nothing.
#[derive(Debug, Default)]
pub struct DeviceReturn {
    input: Option<Waiting>,
    output: Option<Waiting>,
    input_reports: u32,
    output_reports: u32,
}

impl DeviceReturn {
    /// Returns reported before a device must open once.
    ///
    /// Each report starts a new round of rebuilds, and each round reports errors. A device that
    /// comes and goes but never opens would otherwise go on for as long as BVC runs.
    pub const MAX_REPORTS: u32 = 3;

    pub fn new() -> Self {
        Self::default()
    }

    /// Starts to wait. `last_seen` is the device that was there before the failed try, so a device
    /// that appears during the try still counts as a change.
    pub fn wait(&mut self, io: &AudioDeviceType, last_seen: Option<NativeDeviceId>) {
        *self.slot(io) = Some(Waiting::new(last_seen));
    }

    /// The stream was stopped or replaced on purpose. Nothing may bring it back.
    pub fn cancel(&mut self, io: &AudioDeviceType) {
        *self.slot(io) = None;
    }

    /// The device opened, so the next time it is lost starts with the full number of reports.
    pub fn opened(&mut self, io: &AudioDeviceType) {
        self.cancel(io);
        *self.reports(io) = 0;
    }

    pub fn is_waiting(&self, io: &AudioDeviceType) -> bool {
        match io {
            AudioDeviceType::InputDevice => self.input.is_some(),
            AudioDeviceType::OutputDevice => self.output.is_some(),
        }
    }

    /// Whether a waited-for device is worth another try. `present` is the device the selection
    /// stands for at this moment, or `None` when there is none.
    ///
    /// The ID is needed, not only whether there is a device: when the system default changes,
    /// there is one both before and after.
    ///
    /// The wait continues after a report: only a stream that opens or a stop ends it.
    pub fn observe(&mut self, io: &AudioDeviceType, present: Option<NativeDeviceId>) -> bool {
        let Some(waiting) = self.slot(io) else {
            return false;
        };

        if !waiting.look(present) || *self.reports(io) >= Self::MAX_REPORTS {
            return false;
        }

        *self.reports(io) += 1;
        true
    }

    // Kept apart from the wait, which every failed try replaces.
    fn reports(&mut self, io: &AudioDeviceType) -> &mut u32 {
        match io {
            AudioDeviceType::InputDevice => &mut self.input_reports,
            AudioDeviceType::OutputDevice => &mut self.output_reports,
        }
    }

    fn slot(&mut self, io: &AudioDeviceType) -> &mut Option<Waiting> {
        match io {
            AudioDeviceType::InputDevice => &mut self.input,
            AudioDeviceType::OutputDevice => &mut self.output,
        }
    }
}
