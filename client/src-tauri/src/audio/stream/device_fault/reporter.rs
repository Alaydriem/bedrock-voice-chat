use super::DeviceFault;
use crate::audio::stream::{RecoverySender, StreamRecoveryEvent};
use common::structs::audio::AudioDeviceType;
use rodio::cpal::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri_plugin_curia::curia;

/// The error callback for one opened stream, input or output.
///
/// Clones share one "rebuild requested" flag, so a backend that fires the callback many times
/// for one loss, or the fixed and default buffer attempts of one input, request one rebuild.
/// A new stream gets a new reporter.
#[derive(Clone)]
pub struct DeviceFaultReporter {
    device_type: AudioDeviceType,
    shutdown: Arc<AtomicBool>,
    recovery_tx: RecoverySender,
    rebuild_requested: Arc<AtomicBool>,
}

impl DeviceFaultReporter {
    pub fn new(
        device_type: AudioDeviceType,
        shutdown: Arc<AtomicBool>,
        recovery_tx: RecoverySender,
    ) -> Self {
        Self {
            device_type,
            shutdown,
            recovery_tx,
            rebuild_requested: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Classify one error and act on it. Returns the classification.
    pub fn report(&self, error: Error) -> DeviceFault {
        let fault = DeviceFault::classify(error.kind());
        let io = self.io();

        match fault {
            DeviceFault::Rebuild => {
                self.shutdown.store(true, Ordering::SeqCst);

                if self.rebuild_requested.swap(true, Ordering::SeqCst) {
                    curia::debug!("audio stream error after a rebuild was already requested", {
                        io: io,
                        error: error.to_string(),
                    });
                } else {
                    curia::error!("audio stream error; the device may have disconnected", {
                        io: io,
                        error: error.to_string(),
                    });
                    let _ = self.recovery_tx.send(StreamRecoveryEvent::DeviceError {
                        device_type: self.device_type.clone(),
                        error: error.to_string(),
                    });
                }
            }
            DeviceFault::Xrun => {
                curia::debug!("audio stream xrun", {
                    io: io,
                    error: error.to_string(),
                });
            }
            DeviceFault::Rerouted => {
                curia::info!("audio stream followed the default device", {
                    io: io,
                    error: error.to_string(),
                });
            }
            DeviceFault::RealtimeDenied => {
                curia::warn!("real-time scheduling was refused for the audio thread", {
                    io: io,
                    error: error.to_string(),
                });
            }
        }

        fault
    }

    /// The reporter as a cpal / rodio error callback.
    pub fn callback(&self) -> impl FnMut(Error) + Send + Clone + 'static {
        let reporter = self.clone();
        move |error: Error| {
            reporter.report(error);
        }
    }

    fn io(&self) -> &'static str {
        match self.device_type {
            AudioDeviceType::InputDevice => "input",
            AudioDeviceType::OutputDevice => "output",
        }
    }
}
