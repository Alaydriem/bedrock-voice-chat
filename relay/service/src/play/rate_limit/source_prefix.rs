use std::net::IpAddr;

// The prefix a source address is counted under.
pub struct PlayDnsSourcePrefix;

impl PlayDnsSourcePrefix {
    // An IPv4-mapped IPv6 source, as a dual-stack socket reports it, is counted as the
    // IPv4 address it carries.
    pub fn of(address: IpAddr, ipv4_bits: u8, ipv6_bits: u8) -> IpAddr {
        match address.to_canonical() {
            IpAddr::V4(v4) => {
                let bits = u32::from(ipv4_bits.min(32));
                let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
                IpAddr::V4((u32::from(v4) & mask).into())
            }
            IpAddr::V6(v6) => {
                let bits = u32::from(ipv6_bits.min(128));
                let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
                IpAddr::V6((u128::from(v6) & mask).into())
            }
        }
    }
}
