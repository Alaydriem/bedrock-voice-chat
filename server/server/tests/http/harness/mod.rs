//! Shared test fixture for /api/admin/* and /api/auth/* integration tests.
//!
//! Each test file declares `mod common;` at the top and gets `TestServer::start()` plus
//! helpers for issuing player certs, signing requests, and asserting responses.
//!
//! The fixture spins up a real Rocket server on a random localhost port with mTLS
//! configured against an in-tempdir CA. No mocks: real TLS, real reqwest, real DB.

#![allow(dead_code)]

#[path = "../../harness/accept_any_server_cert.rs"]
pub mod accept_any_server_cert;
#[path = "../../harness/legacy_authority.rs"]
pub mod legacy_authority;
#[path = "../../harness/negotiated.rs"]
pub mod negotiated;
#[path = "../../harness/tls_identity.rs"]
pub mod tls_identity;
#[path = "../../harness/tls_probe.rs"]
pub mod tls_probe;

pub mod admin_api_client;
pub mod bds_server;
pub mod ca;
pub mod fixtures;
pub mod http_assert;
pub mod http_client;
pub mod loopback_server;
pub mod mtls_websocket;
pub mod json_login;
pub mod rocket_harness;
pub mod server;

pub use bds_server::BdsServer;
pub use http_assert::HttpAssert;
pub use loopback_server::{LOOPBACK_TOKEN, LoopbackServer};
pub use json_login::JsonLogin;
pub use negotiated::Negotiated;
pub use tls_probe::TlsProbe;
pub use server::TestServer;
