use rodio::cpal::{self, traits::HostTrait};
#[cfg(target_os = "windows")]
use rodio::cpal::{HostId, traits::DeviceTrait};
#[cfg(target_os = "windows")]
use tauri_plugin_curia::curia;

use crate::audio::{AudioDeviceType, DeviceFault};

/// The rule for opening the system default device when Windows refuses it.
///
/// cpal opens the default device through `ActivateAudioInterfaceAsync`. Once a Windows pool
/// thread has the wrong COM mode, that call fails for the rest of the process, while the same
/// device still opens by its ID. A stream opened by ID does not follow a later change of the
/// system default, so the ID is used only for that one error.
pub struct DefaultEndpoint;

impl DefaultEndpoint {
    /// The system default device of `host`, in a form that opens. `None` when there is none.
    pub(crate) fn open(host: &cpal::Host, io: &AudioDeviceType) -> Option<cpal::Device> {
        let default = match io {
            AudioDeviceType::InputDevice => host.default_input_device(),
            AudioDeviceType::OutputDevice => host.default_output_device(),
        }?;

        // Only WASAPI has the fault, and a probe of an ASIO device would load its driver.
        #[cfg(target_os = "windows")]
        if host.id() == HostId::Wasapi {
            return Some(Self::open_wasapi(host, io, default));
        }

        Some(default)
    }

    #[cfg(target_os = "windows")]
    fn open_wasapi(host: &cpal::Host, io: &AudioDeviceType, default: cpal::Device) -> cpal::Device {
        let (device, by_id) = Self::choose(
            default,
            |device| {
                match io {
                    AudioDeviceType::InputDevice => device.default_input_config(),
                    AudioDeviceType::OutputDevice => device.default_output_config(),
                }
                .map(|_| ())
                .map_err(|e| e.to_string())
            },
            |device| device.id().ok().and_then(|id| host.device_by_id(&id)),
        );

        if by_id {
            curia::warn!("default device refused by Windows; opened by its ID", {
                io: match io {
                    AudioDeviceType::InputDevice => "input",
                    AudioDeviceType::OutputDevice => "output",
                },
                device_name: device
                    .description()
                    .map(|d| d.name().to_string())
                    .unwrap_or_else(|_| "Default Device".to_string()),
            });
        }

        device
    }

    /// The device to open, and whether it was found by its ID.
    ///
    /// `probe` opens the default device far enough to see the error. `by_id` finds the same
    /// device by its ID. Every other error keeps the default, so the caller reports it as is.
    pub fn choose<D>(
        default: D,
        probe: impl FnOnce(&D) -> Result<(), String>,
        by_id: impl FnOnce(&D) -> Option<D>,
    ) -> (D, bool) {
        match probe(&default) {
            Err(error) if DeviceFault::is_thread_mode_conflict(&error) => match by_id(&default) {
                Some(device) => (device, true),
                None => (default, false),
            },
            _ => (default, false),
        }
    }
}
