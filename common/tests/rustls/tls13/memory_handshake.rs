use std::io::Cursor;
use std::sync::Arc;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, ServerConfig, ServerConnection};

use super::negotiated::Negotiated;

/// What each side saw when the handshake ended.
pub struct HandshakeOutcome {
    pub client: Result<Negotiated, rustls::Error>,
    pub server: Result<(), rustls::Error>,
    /// How many certificates the client received from the server.
    pub server_certificates: usize,
}

/// Runs a client and a server connection against each other through memory buffers.
pub struct MemoryHandshake;

impl MemoryHandshake {
    pub fn run(
        client: Arc<ClientConfig>,
        server: Arc<ServerConfig>,
        name: &str,
    ) -> HandshakeOutcome {
        let mut client = ClientConnection::new(
            client,
            ServerName::try_from(name.to_string()).expect("server name"),
        )
        .expect("client connection");
        let mut server = ServerConnection::new(server).expect("server connection");

        let mut client_error = None;
        let mut server_error = None;

        for _ in 0..32 {
            if client_error.is_some() || server_error.is_some() {
                break;
            }
            if !client.is_handshaking() && !server.is_handshaking() {
                break;
            }

            let mut bytes = Vec::new();
            while client.wants_write() {
                client.write_tls(&mut bytes).expect("client write");
            }
            let mut cursor = Cursor::new(bytes);
            while (cursor.position() as usize) < cursor.get_ref().len() {
                server.read_tls(&mut cursor).expect("server read");
                if let Err(error) = server.process_new_packets() {
                    server_error = Some(error);
                    break;
                }
            }

            let mut bytes = Vec::new();
            while server.wants_write() {
                server.write_tls(&mut bytes).expect("server write");
            }
            let mut cursor = Cursor::new(bytes);
            while (cursor.position() as usize) < cursor.get_ref().len() {
                client.read_tls(&mut cursor).expect("client read");
                if let Err(error) = client.process_new_packets() {
                    client_error = Some(error);
                    break;
                }
            }
        }

        let server_certificates = client.peer_certificates().map_or(0, |chain| chain.len());
        let client = match client_error {
            Some(error) => Err(error),
            None if client.is_handshaking() => Err(rustls::Error::HandshakeNotComplete),
            None => Ok(Negotiated::read(&client).expect("a finished handshake negotiates")),
        };
        let server = match server_error {
            Some(error) => Err(error),
            None => Ok(()),
        };

        HandshakeOutcome {
            client,
            server,
            server_certificates,
        }
    }
}
