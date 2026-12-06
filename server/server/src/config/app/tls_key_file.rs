use anyhow::Context;
use base64::{Engine, engine::general_purpose::STANDARD};
use rustls_pemfile::Item;

use super::ConfigError;

/// Reads the private key out of a PEM file that may hold other items.
///
/// ACME and openssl tooling write `EC PARAMETERS` blocks beside the key. Rocket reads a key
/// from bytes and refuses a file that holds more than the key.
pub struct TlsKeyFile;

impl TlsKeyFile {
    /// Returns the first PKCS#8, SEC1 or PKCS#1 private key in the file at `path`, as a PEM
    /// document that holds only that key.
    pub fn single_key_pem(path: &std::path::Path) -> anyhow::Result<String> {
        let bytes = std::fs::read(path)
            .with_context(|| format!("reading TLS private key at {}", path.display()))?;
        let mut reader = std::io::BufReader::new(bytes.as_slice());

        for item in rustls_pemfile::read_all(&mut reader) {
            let item = item.with_context(|| {
                format!("parsing TLS private key file at {}", path.display())
            })?;
            match item {
                Item::Pkcs8Key(key) => {
                    return Ok(Self::encode("PRIVATE KEY", key.secret_pkcs8_der()));
                }
                Item::Sec1Key(key) => {
                    return Ok(Self::encode("EC PRIVATE KEY", key.secret_sec1_der()));
                }
                Item::Pkcs1Key(key) => {
                    return Ok(Self::encode("RSA PRIVATE KEY", key.secret_pkcs1_der()));
                }
                _ => {}
            }
        }

        Err(ConfigError::NoPrivateKey {
            path: path.display().to_string(),
        }
        .into())
    }

    fn encode(label: &str, der: &[u8]) -> String {
        let body = STANDARD.encode(der);
        let mut pem = format!("-----BEGIN {label}-----\n");
        for line in body.as_bytes().chunks(64) {
            pem.push_str(std::str::from_utf8(line).unwrap_or_default());
            pem.push('\n');
        }
        pem.push_str(&format!("-----END {label}-----\n"));
        pem
    }
}
