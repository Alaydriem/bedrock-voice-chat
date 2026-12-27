use tauri_plugin_curia::curia::Level;

#[derive(Debug, Clone, Copy)]
pub enum AnalyticsLevel {
    Info,
    Warning,
    Error,
}

impl From<AnalyticsLevel> for sentry::Level {
    fn from(value: AnalyticsLevel) -> Self {
        match value {
            AnalyticsLevel::Info => sentry::Level::Info,
            AnalyticsLevel::Warning => sentry::Level::Warning,
            AnalyticsLevel::Error => sentry::Level::Error,
        }
    }
}

impl From<AnalyticsLevel> for Level {
    fn from(value: AnalyticsLevel) -> Self {
        match value {
            AnalyticsLevel::Info => Level::Info,
            AnalyticsLevel::Warning => Level::Warn,
            AnalyticsLevel::Error => Level::Error,
        }
    }
}
