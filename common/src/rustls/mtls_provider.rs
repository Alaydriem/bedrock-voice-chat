// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use crate::rustls::{Tls13ClientConfig, Tls13Provider, Tls13ServerConfig};
use s2n_quic::provider::tls as s2n_quic_tls_provider;
use rustls::{
    self as rustls_crate, Error as RustlsError, RootCertStore,
    client::WebPkiServerVerifier,
    pki_types::{CertificateDer, PrivateKeyDer},
    sign::{CertifiedKey, SingleCertAndKey},
};
use std::{io::Cursor, path::Path, sync::Arc};
use tokio::{fs::File, io::AsyncReadExt};

pub struct MtlsProvider {
    client_roots: Vec<CertificateDer<'static>>,
    cert_chain: Vec<CertificateDer<'static>>,
    private_key: PrivateKeyDer<'static>,
}

impl s2n_quic_tls_provider::Provider for MtlsProvider {
    type Server = s2n_quic_tls_provider::rustls::Server;
    type Client = s2n_quic_tls_provider::rustls::Client;
    type Error = RustlsError;

    fn start_server(self) -> Result<Self::Server, Self::Error> {
        let config = self
            .server_config()
            .map_err(|e| RustlsError::General(format!("{e:#}")))?;
        Ok(config.into())
    }

    fn start_client(self) -> Result<Self::Client, Self::Error> {
        let config = self
            .client_config()
            .map_err(|e| RustlsError::General(format!("{e:#}")))?;
        Ok(config.into())
    }
}

impl MtlsProvider {
    /// The one place QUIC takes its client roots. The same roots verify a client certificate
    /// on the server and a server certificate on the client.
    pub fn new_from_der(
        client_roots: Vec<CertificateDer<'static>>,
        cert_chain: Vec<CertificateDer<'static>>,
        private_key: PrivateKeyDer<'static>,
    ) -> Self {
        Self {
            client_roots,
            cert_chain,
            private_key,
        }
    }

    pub async fn new<A: AsRef<Path>, B: AsRef<Path>, C: AsRef<Path>>(
        ca_cert_pem: A,
        my_cert_pem: B,
        my_key_pem: C,
    ) -> Result<Self, RustlsError> {
        let roots = into_certificate(ca_cert_pem.as_ref()).await?;
        let cert_chain = into_certificate(my_cert_pem.as_ref()).await?;
        let private_key = into_private_key(my_key_pem.as_ref()).await?;
        Ok(Self::new_from_der(roots, cert_chain, private_key))
    }

    pub async fn new_from_vec(
        ca_cert_pem: Vec<u8>,
        my_cert_pem: Vec<u8>,
        my_key_pem: Vec<u8>,
    ) -> Result<Self, RustlsError> {
        let roots = into_certificate_vec(&ca_cert_pem).await?;
        let cert_chain = into_certificate_vec(&my_cert_pem).await?;
        let private_key = into_private_key_vec(&my_key_pem).await?;
        Ok(Self::new_from_der(roots, cert_chain, private_key))
    }

    /// TLS 1.3 only, client certificate required, ALPN `h3`.
    pub fn server_config(&self) -> anyhow::Result<rustls_crate::ServerConfig> {
        let certified = CertifiedKey::from_der(
            self.cert_chain.clone(),
            self.private_key.clone_key(),
            &Tls13Provider::provider(),
        )?;
        let mut config = Tls13ServerConfig::new(
            Arc::new(SingleCertAndKey::from(certified)),
            Some(self.client_roots.clone()),
            false,
        )?;
        config.max_fragment_size = None;
        config.alpn_protocols = vec![b"h3".to_vec()];
        Ok(config)
    }

    /// TLS 1.3 only, verifying the server against the same roots, ALPN `h3`.
    pub fn client_config(&self) -> anyhow::Result<rustls_crate::ClientConfig> {
        let mut store = RootCertStore::empty();
        for root in &self.client_roots {
            store.add(root.clone())?;
        }
        let verifier =
            WebPkiServerVerifier::builder_with_provider(Arc::new(store), Tls13Provider::provider())
                .build()?;
        let mut config = Tls13ClientConfig::new(
            verifier,
            Some((self.cert_chain.clone(), self.private_key.clone_key())),
        )?;
        config.max_fragment_size = None;
        config.alpn_protocols = vec![b"h3".to_vec()];
        Ok(config)
    }
}

async fn read_file(path: &Path) -> Result<Vec<u8>, RustlsError> {
    let mut f = File::open(path)
        .await
        .map_err(|e| RustlsError::General(format!("Failed to load file: {}", e)))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)
        .await
        .map_err(|e| RustlsError::General(format!("Failed to read file: {}", e)))?;
    Ok(buf)
}

async fn into_certificate_vec(buf: &Vec<u8>) -> Result<Vec<CertificateDer<'static>>, RustlsError> {
    let mut cursor = Cursor::new(buf);
    rustls_pemfile::certs(&mut cursor)
        .map(|cert| {
            cert.map_err(|_| RustlsError::General("Could not read certificate".to_string()))
        })
        .collect()
}

async fn into_certificate(path: &Path) -> Result<Vec<CertificateDer<'static>>, RustlsError> {
    let buf = &read_file(path).await?;
    into_certificate_vec(buf).await
}

async fn into_private_key_vec(buf: &Vec<u8>) -> Result<PrivateKeyDer<'static>, RustlsError> {
    let mut cursor = Cursor::new(buf);

    macro_rules! parse_key {
        ($parser:ident, $key_type:expr) => {
            cursor.set_position(0);

            let keys: Result<Vec<_>, RustlsError> = rustls_pemfile::$parser(&mut cursor)
                .map(|key| {
                    key.map_err(|_| {
                        RustlsError::General("Could not load any private keys".to_string())
                    })
                })
                .collect();
            match keys {
                // try the next parser
                Err(_) => (),
                // try the next parser
                Ok(keys) if keys.is_empty() => (),
                Ok(mut keys) if keys.len() == 1 => {
                    return Ok($key_type(keys.pop().unwrap()));
                }
                Ok(keys) => {
                    return Err(RustlsError::General(format!(
                        "Unexpected number of keys: {} (only 1 supported)",
                        keys.len()
                    )));
                }
            }
        };
    }

    // attempt to parse PKCS8 encoded key. Returns early if a key is found
    parse_key!(pkcs8_private_keys, PrivateKeyDer::Pkcs8);
    // attempt to parse RSA key. Returns early if a key is found
    parse_key!(rsa_private_keys, PrivateKeyDer::Pkcs1);
    // attempt to parse a SEC1-encoded EC key. Returns early if a key is found
    parse_key!(ec_private_keys, PrivateKeyDer::Sec1);

    Err(RustlsError::General(
        "could not load any valid private keys".to_string(),
    ))
}

async fn into_private_key(path: &Path) -> Result<PrivateKeyDer<'static>, RustlsError> {
    let buf = &read_file(path).await?;
    into_private_key_vec(buf).await
}
