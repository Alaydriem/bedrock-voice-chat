use common::structs::app::{AppInfo, DeviceInfo};
use std::env;
use std::fs;
use std::sync::Arc;
use tauri::async_runtime::Mutex;
use tauri::{Manager, State};
use tauri_plugin_curia::curia;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_store::StoreExt;

use crate::analytics::sentry::SentryEnricher;
use crate::analytics::{AnalyticsService, PlatformId, TelemetryPreference};
use crate::commands::env::get_variant;
use crate::feature_flags::FeatureFlagService;
use crate::logging::Telemetry;
use crate::structs::app_state::AppState;

#[tauri::command]
pub(crate) fn get_app_info() -> AppInfo {
    AppInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: common::consts::version::PROTOCOL_VERSION.to_string(),
        build_commit: env!("BUILD_COMMIT").to_string(),
        build_variant: get_variant(),
        build_number: option_env!("APP_BUILD_NUMBER")
            .unwrap_or("local")
            .to_string(),
    }
}

#[tauri::command]
pub(crate) async fn get_telemetry(telemetry: State<'_, Arc<Telemetry>>) -> Result<bool, String> {
    Ok(telemetry.is_enabled())
}

#[tauri::command]
pub(crate) async fn set_telemetry(
    value: bool,
    app_handle: tauri::AppHandle,
    preference: State<'_, TelemetryPreference>,
) -> Result<(), String> {
    preference
        .choose(value, || {
            // Taken from the app handle: the one in AppState waits behind server requests.
            let store = app_handle
                .store("store.json")
                .map_err(|e| format!("Failed to open the store: {}", e))?;

            let previous = store.get("telemetry");
            store.set("telemetry", value);
            store.save().map_err(|e| {
                // The window reads the same store, so it must agree with the live switch. A
                // "No" stays in both. A "Yes" that was not applied is taken out again.
                if value {
                    match previous {
                        Some(previous) => store.set("telemetry", previous),
                        None => {
                            store.delete("telemetry");
                        }
                    }
                }
                format!("Failed to save telemetry setting: {}", e)
            })
        })
        .await
}

#[tauri::command]
pub(crate) async fn get_platform_id(
    platform_id: State<'_, Arc<PlatformId>>,
) -> Result<String, String> {
    Ok(platform_id.get())
}

/// The mobile OS and hardware description the Rust side reports to Sentry, so the webview SDK
/// reports the same. `None` on desktop.
#[tauri::command]
pub(crate) async fn get_device_info(
    enricher: State<'_, Arc<SentryEnricher>>,
) -> Result<Option<DeviceInfo>, String> {
    Ok(enricher.device())
}

/// Replaces the anonymous identity everything reports under, and returns the
/// replacement.
///
/// The store is written before the live value changes, so a failed save leaves the
/// session reporting under the id that is still on disk rather than one that would
/// disappear at the next launch. Everything after the swap is best effort: the
/// identity has already changed by then, and reporting failure would leave the screen
/// showing an id the session has stopped using.
#[tauri::command]
pub(crate) async fn refresh_platform_id(
    platform_id: State<'_, Arc<PlatformId>>,
    analytics: State<'_, Arc<AnalyticsService>>,
    feature_flags: State<'_, Arc<FeatureFlagService>>,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let next = PlatformId::generate();

    let store = state.lock().await.get_store().clone();
    store.set("install_id", next.clone());
    store
        .save()
        .map_err(|e| format!("Failed to save platform ID: {}", e))?;

    platform_id.set(next.clone());
    analytics.set_user(&next);
    curia::info!("platform ID replaced", {
        user_id: next.clone(),
    });

    // Registers the new identity with Flagsmith and re-evaluates every flag under it.
    // Without this the session keeps the segments the retired id was in until the
    // hourly poll, which is what a failure here falls back to.
    if let Err(e) = feature_flags.refresh().await {
        curia::warn!("feature flags did not re-evaluate under the new platform ID", {
            error: e.to_string(),
        });
    }

    Ok(next)
}

#[tauri::command]
pub(crate) async fn export_logs(app_handle: tauri::AppHandle) -> Result<bool, String> {
    let log_dir = app_handle
        .path()
        .app_log_dir()
        .map_err(|e| format!("Failed to get log directory: {}", e))?;

    if !log_dir.exists() {
        return Err("Log directory does not exist".to_string());
    }

    let tar_data = {
        let mut tar_builder = tar::Builder::new(Vec::new());
        tar_builder
            .append_dir_all("logs", &log_dir)
            .map_err(|e| format!("Failed to create tar archive: {}", e))?;
        tar_builder
            .into_inner()
            .map_err(|e| format!("Failed to finalize tar archive: {}", e))?
    };

    let compressed = zstd::encode_all(tar_data.as_slice(), 3)
        .map_err(|e| format!("Failed to compress logs: {}", e))?;

    let export_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|e| format!("Failed to get cache directory: {}", e))?
        .join("exports");

    fs::create_dir_all(&export_dir)
        .map_err(|e| format!("Failed to create export directory: {}", e))?;

    let export_path = export_dir.join("bvc-logs.tar.zst");

    fs::write(&export_path, &compressed)
        .map_err(|e| format!("Failed to write log archive: {}", e))?;

    curia::info!("exported logs", {
        path: export_path.display().to_string(),
    });

    let _ = app_handle
        .opener()
        .open_path(export_dir.to_string_lossy().to_string(), None::<&str>);

    Ok(true)
}
