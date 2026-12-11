use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use hickory_proto::op::{Message, OpCode};
use hickory_proto::rr::rdata::SRV;
use hickory_proto::rr::{RData, Record};
use tokio::net::UdpSocket;

/// A UDP DNS server on loopback that answers every SRV query with one port, which a test can
/// change. The target is the queried host.
pub struct SrvResponder {
    addr: SocketAddr,
    port: Arc<Mutex<u16>>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl SrvResponder {
    const TTL: u32 = 60;

    pub fn start(port: u16) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("a responder runtime");
        let socket = runtime
            .block_on(UdpSocket::bind("127.0.0.1:0"))
            .expect("a UDP socket");
        let addr = socket.local_addr().expect("a bound address");
        let answer = Arc::new(Mutex::new(port));

        runtime.spawn(Self::serve(socket, answer.clone()));

        Self {
            addr,
            port: answer,
            runtime: Some(runtime),
        }
    }

    // The `host:port` form a resolver config takes.
    pub fn nameserver(&self) -> String {
        self.addr.to_string()
    }

    pub fn answer_with(&self, port: u16) {
        *self.port.lock().expect("an unpoisoned answer") = port;
    }

    async fn serve(socket: UdpSocket, port: Arc<Mutex<u16>>) {
        let mut buffer = [0u8; 2048];
        loop {
            let Ok((length, peer)) = socket.recv_from(&mut buffer).await else {
                return;
            };
            let Ok(request) = Message::from_vec(&buffer[..length]) else {
                continue;
            };
            let Some(owner) = request.queries.first().map(|query| query.name().clone()) else {
                continue;
            };
            let current = *port.lock().expect("an unpoisoned answer");

            let mut reply = Message::response(request.metadata.id, OpCode::Query);
            reply.metadata.recursion_desired = request.metadata.recursion_desired;
            reply.queries = request.queries.clone();
            let target = owner.trim_to(owner.num_labels().saturating_sub(2) as usize);
            reply.add_answer(Record::from_rdata(
                owner,
                Self::TTL,
                RData::SRV(SRV::new(0, 0, current, target)),
            ));
            if let Ok(bytes) = reply.to_vec() {
                let _ = socket.send_to(&bytes, peer).await;
            }
        }
    }
}

impl Drop for SrvResponder {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}
