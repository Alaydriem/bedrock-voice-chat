use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hickory_proto::op::{Message, MessageType, OpCode, Query};
use hickory_proto::rr::{RData, RecordType};
use tokio::net::UdpSocket;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::PlayFreshnessBoard;
use crate::play::PlayZone;
use crate::config::PlayDnsConfig;

/// Asks each secondary for the zone's SOA and records how far behind it is.
pub struct PlayFreshnessChecker {
    zone: Arc<PlayZone>,
    targets: Vec<SocketAddr>,
}

impl PlayFreshnessChecker {
    pub const INTERVAL: Duration = Duration::from_secs(60);
    const TIMEOUT: Duration = Duration::from_secs(3);

    pub fn new(zone: Arc<PlayZone>, dns: &PlayDnsConfig) -> Self {
        Self {
            zone,
            targets: dns.secondaries.iter().map(|secondary| secondary.query_address()).collect(),
        }
    }

    /// One SOA query to every secondary at once.
    pub async fn check_once(&self, board: &PlayFreshnessBoard) {
        let primary = self.zone.serial();
        let answers = futures_util::future::join_all(
            self.targets.iter().map(|target| self.secondary_serial(*target)),
        )
        .await;
        let now = Instant::now();
        for (index, serial) in answers.into_iter().enumerate() {
            board.record(index, primary, serial, now);
        }
    }

    pub fn spawn(self, board: Arc<PlayFreshnessBoard>, cancel: CancellationToken) -> JoinHandle<()> {
        tokio::spawn(async move {
            if self.targets.is_empty() {
                return;
            }
            let mut tick = tokio::time::interval(Self::INTERVAL);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    _ = tick.tick() => self.check_once(&board).await,
                }
            }
        })
    }

    // The serial the secondary at `target` serves, or `None` when it does not answer in time.
    async fn secondary_serial(&self, target: SocketAddr) -> Option<u32> {
        let bind = if target.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        let socket = UdpSocket::bind(bind).await.ok()?;

        let mut id = [0u8; 2];
        getrandom::fill(&mut id).ok()?;
        let id = u16::from_le_bytes(id);
        let mut message = Message::new(id, MessageType::Query, OpCode::Query);
        let mut query = Query::new();
        query.set_name(self.zone.origin().clone()).set_query_type(RecordType::SOA);
        message.add_query(query);
        socket.send_to(&message.to_vec().ok()?, target).await.ok()?;

        let mut buffer = vec![0u8; 4096];
        tokio::time::timeout(Self::TIMEOUT, async {
            loop {
                let (length, from) = socket.recv_from(&mut buffer).await.ok()?;
                if from.ip() != target.ip() {
                    continue;
                }
                let Ok(reply) = Message::from_vec(&buffer[..length]) else {
                    continue;
                };
                if reply.metadata.id != id {
                    continue;
                }
                return reply.answers.iter().find_map(|record| match &record.data {
                    RData::SOA(soa) => Some(soa.serial),
                    _ => None,
                });
            }
        })
        .await
        .ok()
        .flatten()
    }
}
