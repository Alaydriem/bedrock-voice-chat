use rodio::cpal::{
    self, HostId,
    traits::{DeviceTrait, HostTrait},
};

#[cfg(target_os = "windows")]
use crate::audio::AudioDeviceHost;
use crate::audio::{AudioDevice, AudioDeviceType, NativeDeviceId};

/// Which native device a selected [`AudioDevice`] stands for at this moment.
///
/// The system default is a selection, not a device: its stored ID names whatever was the default
/// when it was selected, which can be a different device by now.
pub struct DeviceLookup;

impl DeviceLookup {
    /// Whether the selection follows the system default.
    pub fn is_default(device: &AudioDevice) -> bool {
        device.id == "default" || device.name == "default"
    }

    /// The ID of the native device the selection would open now. `None` when it is not there.
    ///
    /// Reads IDs only and opens nothing, so it can be asked repeatedly. ASIO always answers
    /// `None`: listing its devices loads the drivers.
    pub fn present_id(device: &AudioDevice) -> Option<NativeDeviceId> {
        #[cfg(target_os = "windows")]
        if matches!(device.host, AudioDeviceHost::Asio) {
            return None;
        }

        let host_id: HostId = device.host.clone().into();
        let host = cpal::host_from_id(host_id).ok()?;

        let native = if Self::is_default(device) {
            match device.io {
                AudioDeviceType::InputDevice => host.default_input_device(),
                AudioDeviceType::OutputDevice => host.default_output_device(),
            }?
        } else {
            host.device_by_id(&device.id.parse::<cpal::DeviceId>().ok()?)?
        };

        native
            .id()
            .ok()
            .map(|id| NativeDeviceId::new(id.to_string()))
    }
}
