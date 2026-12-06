//! The admin CLI's client, compiled from its source: the binary crate is not a library.

#[path = "../../../../src/commands/admin/api_error.rs"]
pub mod api_error;
#[path = "../../../../src/commands/admin/api_transport_error.rs"]
pub mod api_transport_error;
#[path = "../../../../src/commands/admin/api_client.rs"]
pub mod api_client;

pub use api_client::AdminApiClient;
