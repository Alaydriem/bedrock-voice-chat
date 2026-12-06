use anyhow::{Context, anyhow};
use common::response::auth::AuthStateResponse;

// Deserializes a state response into the beta.27 `AuthStateResponse`.
pub struct StateProbe;

impl StateProbe {
    pub fn run(args: &[String]) -> anyhow::Result<String> {
        let [path] = args else {
            return Err(anyhow!("usage: state <response.json>"));
        };
        let body = std::fs::read_to_string(path).context("reading the response file")?;
        let state: AuthStateResponse =
            serde_json::from_str(&body).context("deserializing AuthStateResponse")?;
        let label = |present: bool| if present { "Some" } else { "None" };
        Ok(format!(
            "certificate={} certificate_key={}",
            label(state.certificate.is_some()),
            label(state.certificate_key.is_some())
        ))
    }
}
