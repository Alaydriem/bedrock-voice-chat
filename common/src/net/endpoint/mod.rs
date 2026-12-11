//! Turning a saved server address into the endpoint a request is sent to: a typed port, the
//! `_bvc._tcp` SRV record, or the first default port that accepts.

mod cached_endpoint;
mod default_port_probe;
mod server_endpoint_expiry;
mod server_endpoint_service;

pub use cached_endpoint::CachedEndpoint;
pub use default_port_probe::DefaultPortProbe;
pub use server_endpoint_expiry::ServerEndpointExpiry;
pub use server_endpoint_service::ServerEndpointService;
