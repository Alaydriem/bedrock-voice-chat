use std::time::Duration;

use anyhow::{Context, anyhow};
use common::reqwest::{Certificate, Client, Identity};

// The beta.27 `api/client.rs` `get_client` path, including its unwraps: a key that
// beta.27 cannot load panics here, which is the crash the gate looks for.
pub struct ApiProbe;

impl ApiProbe {
    pub async fn run(args: &[String]) -> anyhow::Result<String> {
        let [url, ca_path, identity_path] = args else {
            return Err(anyhow!("usage: api <url> <ca.pem> <identity.pem>"));
        };
        let ca = std::fs::read(ca_path).context("reading the CA file")?;
        let identity = std::fs::read(identity_path).context("reading the identity file")?;

        #[allow(unused_mut)]
        let mut builder = Client::builder()
            .use_rustls_tls()
            .timeout(Duration::from_secs(10))
            .connect_timeout(Duration::from_secs(5))
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .add_root_certificate(Certificate::from_pem(&ca).unwrap())
            .identity(Identity::from_pem(&identity).unwrap());

        #[cfg(debug_assertions)]
        {
            builder = builder.danger_accept_invalid_certs(true);
        }

        let client = builder.build().unwrap();
        let response = client.get(url.as_str()).send().await?;
        Ok(format!("status={}", response.status().as_u16()))
    }
}
