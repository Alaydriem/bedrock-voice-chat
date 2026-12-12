/// What an operator changes to fix a failed certificate request.
///
/// Each setting is a path relative to `server.` in the server's configuration, such as
/// `tls.acme.api_token`. The host adds its own prefix when it prints one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsAdvice {
    pub settings: Vec<&'static str>,
    pub fix: String,
}

impl DnsAdvice {
    pub fn new(settings: Vec<&'static str>, fix: String) -> Self {
        Self { settings, fix }
    }
}
