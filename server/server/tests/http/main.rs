mod harness;

// The admin client's source reads the identity store through `crate::identity`.
#[path = "../../src/identity/mod.rs"]
mod identity;

mod admin;
mod asyncapi;
mod auth;
mod bds_routes;
mod channel;
mod clients;
mod config;
mod control;
mod cors;
mod group_link;
mod guards;
mod health;
mod loopback_routes;
mod metrics;
mod pool;
mod tls;
mod tls_provider;
mod websocket;
