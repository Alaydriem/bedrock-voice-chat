use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::curia;
use common::logging::LogThrottle;
use hickory_proto::op::{OpCode, ResponseCode};
use hickory_proto::rr::{Record, RecordType};
use hickory_server::net::runtime::Time;
use hickory_server::net::xfer::Protocol;
use hickory_server::server::{Request, RequestHandler, ResponseHandler, ResponseInfo};

use crate::config::PlayDnsConfig;
use crate::telemetry::RegistryUsageCounters;

use super::rate_limit::{PlayDnsRateBucket, PlayDnsRateDecision, PlayDnsRateLimiter};
use super::tsig_signed::PlayTsigSigned;
use super::zone::PlayZone;
use super::zone_entry::PlayZoneEntry;
use super::zone_location::ZoneLocation;
use super::zone_transfer::PlayZoneTransfer;

// Answers for the play zone, from the in-memory records.
//
// Authoritative only. Names under the zone that are not published are NXDOMAIN with the
// SOA; names outside it are REFUSED without AA, because this server is not a resolver and
// has no authority over them. ANY gets one RRset (RFC 8482): at the apex, the SOA.
// Cloned for each listener; the clones share one rate limiter and one set of log throttles.
#[derive(Clone)]
pub struct PlayDnsHandler {
    zone: Arc<PlayZone>,
    transfer: Arc<PlayZoneTransfer>,
    limiter: Arc<PlayDnsRateLimiter>,
    // Spoofed UDP reaches both warn sites at line rate, so each logs once per interval.
    signature_log: Arc<LogThrottle>,
    transfer_log: Arc<LogThrottle>,
    usage: Arc<RegistryUsageCounters>,
}

impl PlayDnsHandler {
    const LOG_INTERVAL: Duration = Duration::from_secs(60);

    pub fn new(zone: Arc<PlayZone>, dns: PlayDnsConfig, usage: Arc<RegistryUsageCounters>) -> Self {
        let limiter = PlayDnsRateLimiter::new_shared(dns.rate_limit.clone());
        let transfer = Arc::new(PlayZoneTransfer::new(zone.clone(), dns, usage.clone()));
        Self {
            zone,
            transfer,
            limiter,
            signature_log: Arc::new(LogThrottle::new(Self::LOG_INTERVAL)),
            transfer_log: Arc::new(LogThrottle::new(Self::LOG_INTERVAL)),
            usage,
        }
    }

    fn count(&self, request: &Request, code: ResponseCode) {
        let qtype = request.request_info().ok().map(|info| info.query.query_type());
        self.usage.dns_query(request.protocol(), qtype, code);
    }

    async fn answer<R: ResponseHandler>(&self, request: &Request, mut handle: R) -> ResponseInfo {
        let mac = match self.transfer.verify(request) {
            Ok(mac) => mac,
            Err(e) => {
                if let Some(suppressed) = self.signature_log.should_log() {
                    curia::warn!("Play DNS request refused: signature rejected", { "source": request.src().to_string(), "error": e.to_string(), "suppressed": suppressed.to_string() });
                }
                return self.reply(request, &mut handle, None, true, ResponseCode::Refused, Vec::new(), Vec::new()).await;
            }
        };
        let mac = mac.as_ref();

        if request.metadata.op_code != OpCode::Query {
            return self.reply(request, &mut handle, mac, true, ResponseCode::NotImp, Vec::new(), Vec::new()).await;
        }

        let Ok(info) = request.request_info() else {
            return self.reply(request, &mut handle, mac, true, ResponseCode::FormErr, Vec::new(), Vec::new()).await;
        };
        let kind = info.query.query_type();
        let location = self.zone.locate(&info.query.name().to_string());

        match location {
            ZoneLocation::Outside => {
                self.reply(request, &mut handle, mac, false, ResponseCode::Refused, Vec::new(), Vec::new()).await
            }
            ZoneLocation::Apex if matches!(kind, RecordType::AXFR | RecordType::IXFR) => {
                self.transfer_zone(request, &mut handle, mac).await
            }
            ZoneLocation::Apex => {
                let answers = match kind {
                    RecordType::SOA | RecordType::ANY => vec![self.zone.soa_record()],
                    RecordType::NS => self.zone.ns_records(),
                    _ => Vec::new(),
                };
                self.positive(request, &mut handle, mac, answers).await
            }
            ZoneLocation::Service(_) | ZoneLocation::EmptyNonTerminal(_)
                if matches!(kind, RecordType::AXFR | RecordType::IXFR) =>
            {
                self.reply(request, &mut handle, mac, true, ResponseCode::Refused, Vec::new(), Vec::new()).await
            }
            ZoneLocation::Service(label) => match self.zone.lookup(&label) {
                Some(PlayZoneEntry { port: Some(port), .. })
                    if matches!(kind, RecordType::SRV | RecordType::ANY) =>
                {
                    let answers = vec![self.zone.service_record(&label, port)];
                    self.positive(request, &mut handle, mac, answers).await
                }
                Some(_) => self.positive(request, &mut handle, mac, Vec::new()).await,
                None => {
                    self.reply(request, &mut handle, mac, true, ResponseCode::NXDomain, Vec::new(), vec![self.zone.soa_record()]).await
                }
            },
            ZoneLocation::EmptyNonTerminal(label) => match self.zone.lookup(&label) {
                Some(_) => self.positive(request, &mut handle, mac, Vec::new()).await,
                None => {
                    self.reply(request, &mut handle, mac, true, ResponseCode::NXDomain, Vec::new(), vec![self.zone.soa_record()]).await
                }
            },
            ZoneLocation::Host(_) if matches!(kind, RecordType::AXFR | RecordType::IXFR) => {
                self.reply(request, &mut handle, mac, true, ResponseCode::Refused, Vec::new(), Vec::new()).await
            }
            ZoneLocation::Host(label) => match self.zone.lookup(&label) {
                Some(PlayZoneEntry { address, .. }) => {
                    let wanted = match (kind, address) {
                        (RecordType::A, IpAddr::V4(_)) => true,
                        (RecordType::AAAA, IpAddr::V6(_)) => true,
                        (RecordType::ANY, _) => true,
                        _ => false,
                    };
                    let answers = if wanted {
                        vec![self.zone.address_record(&label, address)]
                    } else {
                        Vec::new()
                    };
                    self.positive(request, &mut handle, mac, answers).await
                }
                None => {
                    self.reply(request, &mut handle, mac, true, ResponseCode::NXDomain, Vec::new(), vec![self.zone.soa_record()]).await
                }
            },
        }
    }

    // NOERROR with the answers, or with the SOA in authority when there are none.
    async fn positive<R: ResponseHandler>(
        &self,
        request: &Request,
        handle: &mut R,
        mac: Option<&PlayTsigSigned>,
        answers: Vec<Record>,
    ) -> ResponseInfo {
        let authority = if answers.is_empty() {
            vec![self.zone.soa_record()]
        } else {
            Vec::new()
        };

        self.reply(request, handle, mac, true, ResponseCode::NoError, answers, authority).await
    }

    async fn transfer_zone<R: ResponseHandler>(
        &self,
        request: &Request,
        handle: &mut R,
        mac: Option<&PlayTsigSigned>,
    ) -> ResponseInfo {
        if !self.transfer.permits(request, mac) {
            if let Some(suppressed) = self.transfer_log.should_log() {
                curia::warn!("Play zone transfer refused", { "source": request.src().to_string(), "signed": mac.is_some().to_string(), "suppressed": suppressed.to_string() });
            }
            return self.reply(request, handle, mac, true, ResponseCode::Refused, Vec::new(), Vec::new()).await;
        }

        // Not through `reply`: a permitted transfer is signed and over TCP, so the rate
        // limit never applies to it.
        self.count(request, ResponseCode::NoError);
        match request.request_info().ok().map(|info| info.query.query_type()) {
            Some(RecordType::IXFR) => self.usage.ixfr(),
            _ => self.usage.axfr(),
        }
        self.transfer
            .respond(request, handle, mac, true, ResponseCode::NoError, self.transfer.stream())
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn reply<R: ResponseHandler>(
        &self,
        request: &Request,
        handle: &mut R,
        mac: Option<&PlayTsigSigned>,
        authoritative: bool,
        code: ResponseCode,
        answers: Vec<Record>,
        authority: Vec<Record>,
    ) -> ResponseInfo {
        self.count(request, code);

        // UDP from an unverified source is where a spoofed query lands; TCP needs a
        // handshake and a signed request comes from a secondary.
        if request.protocol() == Protocol::Udp && mac.is_none() {
            let name = request.request_info().ok().map(|info| info.query.name().to_string());
            let bucket = PlayDnsRateBucket::for_response(code, name.as_deref());

            match self.limiter.admit(request.src().ip(), bucket, Instant::now()) {
                PlayDnsRateDecision::Send => {}
                PlayDnsRateDecision::Slip => {
                    self.usage.rrl_slipped();
                    return self
                        .transfer
                        .respond_truncated(request, handle, authoritative, code)
                        .await;
                }
                PlayDnsRateDecision::Drop => {
                    self.usage.rrl_dropped();
                    return PlayZoneTransfer::unsent(request, code);
                }
            }
        }

        self.transfer
            .respond(request, handle, mac, authoritative, code, vec![(answers, authority)])
            .await
    }
}

#[async_trait::async_trait]
impl RequestHandler for PlayDnsHandler {
    async fn handle_request<R: ResponseHandler, T: Time>(
        &self,
        request: &Request,
        handle: R,
    ) -> ResponseInfo {
        self.answer(request, handle).await
    }
}
