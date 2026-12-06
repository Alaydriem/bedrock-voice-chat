use rocket::http::Method;
use rocket::{Route, routes};

use super::LoopbackRoutes;
use crate::http::openapi::OpenApiSpec;
use crate::http::routes;

/// The routes the Bedrock Dedicated Server mod calls, and nothing else.
///
/// Bedrock Dedicated Server speaks TLS 1.2 at most, so the listener that serves it is
/// the one place the server accepts that version. It carries only what the mod calls with
/// its access token.
pub struct BdsRoutes;

impl BdsRoutes {
    /// `(method, full path)` of every route the mod calls.
    pub const ROUTES: [(Method, &'static str); 9] = [
        (Method::Get, "/api/channel/"),
        (Method::Get, "/api/state"),
        (Method::Get, "/api/preferences"),
        (Method::Post, "/api/position"),
        (Method::Post, "/api/audio/event"),
        (Method::Delete, "/api/audio/event/<event_id>"),
        (Method::Post, "/api/control"),
        (Method::Post, "/api/telemetry/host-capability"),
        (Method::Get, "/api/websocket/chat"),
    ];

    /// `(mount prefix, routes)` pairs, shaped like `OpenApiSpec::routes()`.
    pub fn routes() -> Vec<(&'static str, Vec<Route>)> {
        let mut grouped = OpenApiSpec::routes();
        // Mounted directly rather than through the OpenAPI spec: a WebSocket upgrade has no
        // response schema.
        grouped.push(("/api", routes![routes::api::websocket::chat::chat]));

        grouped
            .into_iter()
            .map(|(prefix, routes)| {
                let kept = routes
                    .into_iter()
                    .filter(|route| Self::admits(prefix, route))
                    .collect::<Vec<_>>();
                (prefix, kept)
            })
            .filter(|(_, routes)| !routes.is_empty())
            .collect()
    }

    fn admits(prefix: &str, route: &Route) -> bool {
        let Some(method) = route.method else {
            return false;
        };
        let path = LoopbackRoutes::full_path(prefix, route);

        Self::ROUTES
            .iter()
            .any(|(allowed_method, allowed_path)| *allowed_method == method && *allowed_path == path)
    }
}
