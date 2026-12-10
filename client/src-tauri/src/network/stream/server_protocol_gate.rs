use common::consts::version::PROTOCOL_VERSION;
use common::response::api::config::ProtocolCompatibility;

/// Decides, before a voice dial, whether this client can speak to the server at all.
pub struct ServerProtocolGate;

impl ServerProtocolGate {
    /// `Ok(None)` when the server's version is unknown, `Ok(Some(check))` when it is
    /// compatible, and `Err(check)` when the dial must not happen.
    pub fn admit(
        server_protocol: Option<&str>,
    ) -> Result<Option<ProtocolCompatibility>, ProtocolCompatibility> {
        let Some(version) = server_protocol else {
            return Ok(None);
        };
        let check = ProtocolCompatibility::between(version, PROTOCOL_VERSION);
        match check.compatible {
            true => Ok(Some(check)),
            false => Err(check),
        }
    }
}
