use tauri_plugin_curia::curia;

use crate::api::EndpointBreaker;

use super::ServerEndpointService;

/// Clears the process state that survives a redial, for one saved server.
///
/// A redial builds a new socket and buys a new ticket, but the server's circuit breaker and
/// its cached endpoint and default port belong to the process. The breaker is always cleared;
/// the endpoint is replaced only when resolving finds a real answer. When those are what is wrong,
/// every redial fails the same way until the app restarts. This is that restart, for one
/// server.
pub struct ConnectionReset;

impl ConnectionReset {
    pub async fn run(endpoints: &ServerEndpointService, server: &str) -> Result<(), String> {
        curia::warn!("resetting the connection to the server", {
            connected_server: server.to_string(),
        });

        EndpointBreaker::reset(server);
        endpoints
            .reresolve(server)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
