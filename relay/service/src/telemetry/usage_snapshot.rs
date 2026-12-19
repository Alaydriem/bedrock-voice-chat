use serde::Serialize;

/// What the registry did in one reporting interval. Each field is a count since the last
/// report, except `udp_response_bytes`, which is bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct UsageSnapshot {
    pub dns_queries_udp: u64,
    pub dns_queries_tcp: u64,
    pub dns_qtype_a: u64,
    pub dns_qtype_aaaa: u64,
    pub dns_qtype_srv: u64,
    pub dns_qtype_soa: u64,
    pub dns_qtype_ns: u64,
    pub dns_qtype_any: u64,
    pub dns_qtype_other: u64,
    pub dns_rcode_noerror: u64,
    pub dns_rcode_nxdomain: u64,
    pub dns_rcode_refused: u64,
    pub dns_rcode_servfail: u64,
    pub dns_rcode_other: u64,
    pub udp_response_bytes: u64,
    pub rrl_slipped: u64,
    pub rrl_dropped: u64,
    pub tcp_refused: u64,
    pub axfr_served: u64,
    pub ixfr_served: u64,
    pub notify_sent: u64,
    pub probes_run: u64,
    pub preflight_rate_limited: u64,
    pub certificates_signed: u64,
    pub check_ins_play: u64,
    pub check_ins_enrolled: u64,
}
