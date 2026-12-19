use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use hickory_proto::op::ResponseCode;
use hickory_proto::rr::RecordType;
use hickory_server::net::xfer::Protocol;

use super::UsageSnapshot;

/// Counts of what the registry did since the last report, read and reset by `take`.
///
/// Incremented on the request paths, so every method is one relaxed atomic add.
#[derive(Default)]
pub struct RegistryUsageCounters {
    // Whether anyone reads these. Counting response bytes means encoding the response a
    // second time, which is skipped when the registry reports nothing.
    enabled: AtomicBool,
    queries_udp: AtomicU64,
    queries_tcp: AtomicU64,
    qtype_a: AtomicU64,
    qtype_aaaa: AtomicU64,
    qtype_srv: AtomicU64,
    qtype_soa: AtomicU64,
    qtype_ns: AtomicU64,
    qtype_any: AtomicU64,
    qtype_other: AtomicU64,
    rcode_noerror: AtomicU64,
    rcode_nxdomain: AtomicU64,
    rcode_refused: AtomicU64,
    rcode_servfail: AtomicU64,
    rcode_other: AtomicU64,
    udp_bytes: AtomicU64,
    rrl_slipped: AtomicU64,
    rrl_dropped: AtomicU64,
    tcp_refused: AtomicU64,
    axfr: AtomicU64,
    ixfr: AtomicU64,
    notify_sent: AtomicU64,
    probes_run: AtomicU64,
    preflight_rate_limited: AtomicU64,
    certificates_signed: AtomicU64,
    check_ins_play: AtomicU64,
    check_ins_enrolled: AtomicU64,
}

impl RegistryUsageCounters {
    pub fn new_shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// One DNS query answered (or refused, or dropped) over `transport`.
    pub fn dns_query(&self, transport: Protocol, qtype: Option<RecordType>, rcode: ResponseCode) {
        let by_transport = match transport {
            Protocol::Tcp => &self.queries_tcp,
            _ => &self.queries_udp,
        };
        Self::add(by_transport, 1);

        let by_type = match qtype {
            Some(RecordType::A) => &self.qtype_a,
            Some(RecordType::AAAA) => &self.qtype_aaaa,
            Some(RecordType::SRV) => &self.qtype_srv,
            Some(RecordType::SOA) => &self.qtype_soa,
            Some(RecordType::NS) => &self.qtype_ns,
            Some(RecordType::ANY) => &self.qtype_any,
            _ => &self.qtype_other,
        };
        Self::add(by_type, 1);

        let by_code = match rcode {
            ResponseCode::NoError => &self.rcode_noerror,
            ResponseCode::NXDomain => &self.rcode_nxdomain,
            ResponseCode::Refused => &self.rcode_refused,
            ResponseCode::ServFail => &self.rcode_servfail,
            _ => &self.rcode_other,
        };
        Self::add(by_code, 1);
    }

    pub fn udp_bytes(&self, bytes: usize) {
        Self::add(&self.udp_bytes, bytes as u64);
    }

    pub fn rrl_slipped(&self) {
        Self::add(&self.rrl_slipped, 1);
    }

    pub fn rrl_dropped(&self) {
        Self::add(&self.rrl_dropped, 1);
    }

    pub fn tcp_refused(&self) {
        Self::add(&self.tcp_refused, 1);
    }

    pub fn axfr(&self) {
        Self::add(&self.axfr, 1);
    }

    pub fn ixfr(&self) {
        Self::add(&self.ixfr, 1);
    }

    pub fn notify_sent(&self) {
        Self::add(&self.notify_sent, 1);
    }

    pub fn probe_run(&self) {
        Self::add(&self.probes_run, 1);
    }

    pub fn preflight_rate_limited(&self) {
        Self::add(&self.preflight_rate_limited, 1);
    }

    pub fn certificate_signed(&self) {
        Self::add(&self.certificates_signed, 1);
    }

    pub fn check_in(&self, play: bool) {
        Self::add(if play { &self.check_ins_play } else { &self.check_ins_enrolled }, 1);
    }

    /// Every count since the last call, each reset to zero.
    pub fn take(&self) -> UsageSnapshot {
        let take = |counter: &AtomicU64| counter.swap(0, Ordering::Relaxed);
        UsageSnapshot {
            dns_queries_udp: take(&self.queries_udp),
            dns_queries_tcp: take(&self.queries_tcp),
            dns_qtype_a: take(&self.qtype_a),
            dns_qtype_aaaa: take(&self.qtype_aaaa),
            dns_qtype_srv: take(&self.qtype_srv),
            dns_qtype_soa: take(&self.qtype_soa),
            dns_qtype_ns: take(&self.qtype_ns),
            dns_qtype_any: take(&self.qtype_any),
            dns_qtype_other: take(&self.qtype_other),
            dns_rcode_noerror: take(&self.rcode_noerror),
            dns_rcode_nxdomain: take(&self.rcode_nxdomain),
            dns_rcode_refused: take(&self.rcode_refused),
            dns_rcode_servfail: take(&self.rcode_servfail),
            dns_rcode_other: take(&self.rcode_other),
            udp_response_bytes: take(&self.udp_bytes),
            rrl_slipped: take(&self.rrl_slipped),
            rrl_dropped: take(&self.rrl_dropped),
            tcp_refused: take(&self.tcp_refused),
            axfr_served: take(&self.axfr),
            ixfr_served: take(&self.ixfr),
            notify_sent: take(&self.notify_sent),
            probes_run: take(&self.probes_run),
            preflight_rate_limited: take(&self.preflight_rate_limited),
            certificates_signed: take(&self.certificates_signed),
            check_ins_play: take(&self.check_ins_play),
            check_ins_enrolled: take(&self.check_ins_enrolled),
        }
    }

    fn add(counter: &AtomicU64, value: u64) {
        counter.fetch_add(value, Ordering::Relaxed);
    }
}
