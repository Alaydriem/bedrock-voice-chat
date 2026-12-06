// The s2n-quic provider and the mTLS HTTP client need the `quic` and `net` features
// respectively. The play-zone verifier needs neither, so a build with only `net`
// (the default) still gets it.
#[cfg(feature = "net")]
pub mod http_client;
#[cfg(feature = "quic")]
mod mtls_provider;
pub mod play_zone;
#[cfg(feature = "quic")]
mod quic_server_tls_provider;
mod swappable_cert_resolver;
mod swappable_client_verifier;
pub mod tls13;

#[cfg(feature = "net")]
pub use http_client::MtlsHttpClient;
#[cfg(feature = "quic")]
pub use mtls_provider::MtlsProvider;
#[cfg(all(debug_assertions, feature = "dev-trust"))]
pub use play_zone::DevTrustRoots;
pub use play_zone::{BvcClientTls, PlayRoots, PlayZoneVerifier};
#[cfg(feature = "quic")]
pub use quic_server_tls_provider::QuicServerTlsProvider;
pub use swappable_cert_resolver::SwappableCertResolver;
pub use swappable_client_verifier::SwappableClientVerifier;
pub use tls13::{Tls13ClientConfig, Tls13Provider, Tls13ServerConfig};
