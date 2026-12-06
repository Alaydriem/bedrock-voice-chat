use std::error::Error;
use std::net::SocketAddr;

use anyhow::{Context, anyhow};
use common::s2n_quic::Client;
use common::s2n_quic::client::Connect;

// The beta.27 `network/stream/mod.rs` `build_client` body, then one connect.
pub struct QuicProbe;

impl QuicProbe {
    async fn build_client(
        bind: &str,
        ca_cert: &str,
        cert: &str,
        key: &str,
    ) -> Result<Client, Box<dyn Error>> {
        let provider = common::rustls::MtlsProvider::new_from_vec(
            ca_cert.as_bytes().to_vec(),
            cert.as_bytes().to_vec(),
            key.as_bytes().to_vec(),
        )
        .await?;

        let dg_endpoint = common::s2n_quic::provider::datagram::default::Endpoint::builder()
            .with_send_capacity(1024)
            .expect("send cap > 0")
            .with_recv_capacity(1024)
            .expect("recv cap > 0")
            .build()
            .expect("build dg endpoint");

        let limits = common::s2n_quic::provider::limits::Limits::default()
            .with_max_keep_alive_period(std::time::Duration::from_secs(10))?
            .with_max_idle_timeout(std::time::Duration::from_secs(45))?;

        let client = Client::builder()
            .with_tls(provider)?
            .with_io(bind)?
            .with_limits(limits)?
            .with_datagram(dg_endpoint)?
            .start()?;

        Ok(client)
    }

    pub async fn run(args: &[String]) -> anyhow::Result<String> {
        let [addr, server_name, ca_path, cert_path, key_path] = args else {
            return Err(anyhow!(
                "usage: quic <addr> <server_name> <ca.pem> <cert.pem> <key.pem>"
            ));
        };
        let addr: SocketAddr = addr.parse().context("parsing the server address")?;
        let ca = std::fs::read_to_string(ca_path).context("reading the CA file")?;
        let cert = std::fs::read_to_string(cert_path).context("reading the certificate")?;
        let key = std::fs::read_to_string(key_path).context("reading the key")?;

        let client = Self::build_client("127.0.0.1:0", &ca, &cert, &key)
            .await
            .map_err(|e| anyhow!("building the client: {e}"))?;

        let connect = Connect::new(addr).with_server_name(server_name.clone());
        let connection = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            client.connect(connect),
        )
        .await
        .map_err(|_| anyhow!("connect timed out"))?
        .map_err(|e| anyhow!("connect failed: {e}"))?;

        // A voice session stays open; hold it long enough for the server to finish its own
        // handshake and to report any rejection of the client certificate.
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        connection.close(common::s2n_quic::application::Error::UNKNOWN);
        Ok("connected".to_string())
    }
}
