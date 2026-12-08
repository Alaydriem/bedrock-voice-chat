use super::InputLevelPeak;
use common::structs::audio::InputLevel;
use std::time::Duration;

/// The setup screen's raw level meter: the unquantised capture level, sent to the webview at
/// most ten times a second.
///
/// Affordable there and nowhere else: that screen has no session behind it, so nothing else is
/// competing for the webview, and the calibration it exists for wants the real amplitude rather
/// than a quantised one. In a session the levels go to `LevelBus` instead, which is what keeps
/// the message rate survivable on a phone.
pub(crate) struct RawLevelMeter;

impl RawLevelMeter {
    const BATCH_INTERVAL: Duration = Duration::from_millis(100);

    /// Starts the meter and returns the sender the capture core reports levels on. The meter
    /// ends when every sender is dropped, which is when the capture core goes.
    pub(crate) fn spawn(app_handle: tauri::AppHandle) -> flume::Sender<InputLevel> {
        let (level_tx, level_rx) = flume::unbounded::<InputLevel>();

        tokio::spawn(async move {
            use tauri::Manager;
            let mut batch_timer = tokio::time::interval(Self::BATCH_INTERVAL);
            let mut pending: Option<InputLevel> = None;

            loop {
                tokio::select! {
                    received = level_rx.recv_async() => {
                        match received {
                            Ok(level) => pending = Some(InputLevelPeak::merge(pending, level)),
                            // The core was dropped: the stream is gone and so is the meter.
                            Err(_) => break,
                        }
                    }
                    _ = batch_timer.tick() => {
                        if let Some(level) = pending.take() {
                            if let Some(broadcaster) = app_handle
                                .try_state::<crate::websocket::WebSocketBroadcaster>()
                            {
                                broadcaster.broadcast_input_level(level);
                            }
                        }
                    }
                }
            }
        });

        level_tx
    }
}
