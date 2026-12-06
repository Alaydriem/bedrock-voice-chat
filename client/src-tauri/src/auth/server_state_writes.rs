/// The credential writes a server state response calls for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerStateWrites {
    pub certificate_ca: Option<String>,
    pub certificate: Option<(String, String)>,
}

impl ServerStateWrites {
    /// The API client must be rebuilt when any credential it holds changed.
    pub fn needs_api_rebuild(&self) -> bool {
        self.certificate_ca.is_some() || self.certificate.is_some()
    }
}
