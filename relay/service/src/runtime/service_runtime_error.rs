#[derive(Debug, thiserror::Error)]
pub enum ServiceRuntimeError {
    #[error(
        "http.acme \"cloudflare\" is required: the registry needs a certificate \
         for its own hostname, and TLS is not optional"
    )]
    CloudflareRequired,
}
