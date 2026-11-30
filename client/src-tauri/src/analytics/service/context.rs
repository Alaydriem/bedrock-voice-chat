// The raw address of the connected server. Local only: it decides whether a connect is a server
// change, and only its reference is ever sent.
#[derive(Default, Clone)]
pub(super) struct AnalyticsContext {
    pub(super) connected_server: Option<String>,
}
