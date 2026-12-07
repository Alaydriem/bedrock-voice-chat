use rodio::cpal::{self, HostId, traits::HostTrait};

use common::structs::audio::{AudioDevice, AudioDeviceHost, AudioDeviceType};

/// Extension trait for converting AudioDevice to a raw cpal Device.
/// This requires runtime host enumeration so it stays in the client crate.
pub trait AudioDeviceCpal {
    fn to_cpal_device(self) -> Option<cpal::Device>;
}

#[allow(unreachable_patterns)]
impl AudioDeviceCpal for AudioDevice {
    fn to_cpal_device(self) -> Option<cpal::Device> {
        let host: cpal::Host;

        #[cfg(target_os = "windows")]
        {
            host = match self.host {
                AudioDeviceHost::Asio => cpal::host_from_id(HostId::Asio).ok()?,
                AudioDeviceHost::Wasapi => cpal::host_from_id(HostId::Wasapi).ok()?,
                _ => return None,
            };
        }

        #[cfg(target_os = "android")]
        {
            host = match self.host {
                AudioDeviceHost::AAudio => cpal::host_from_id(HostId::AAudio).ok()?,
                _ => return None,
            };
        }

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            host = match self.host {
                AudioDeviceHost::CoreAudio => cpal::host_from_id(HostId::CoreAudio).ok()?,
                _ => return None,
            };
        }
        #[cfg(any(
            target_os = "linux",
            target_os = "dragonfly",
            target_os = "freebsd",
            target_os = "netbsd"
        ))]
        {
            host = match self.host {
                AudioDeviceHost::Alsa => cpal::host_from_id(HostId::Alsa).ok()?,
                _ => return None,
            };
        }

        // Treat both "default" id and "default" name as the system default device.
        // On AAudio (Android), the default device has id "aaudio:-1" (AAUDIO_UNSPECIFIED)
        // which doesn't appear in device enumeration, so we must use the host's default.
        let is_default = self.id == "default" || self.name == "default";

        if is_default {
            return match self.io {
                AudioDeviceType::InputDevice => host.default_input_device(),
                AudioDeviceType::OutputDevice => host.default_output_device(),
            };
        }

        // The stored id is cpal's `DeviceId` display form ("wasapi:…", "asio:…"). An id that
        // does not parse was never a cpal id and cannot name a device.
        let id = self.id.parse::<cpal::DeviceId>().ok()?;
        host.device_by_id(&id)
    }
}
