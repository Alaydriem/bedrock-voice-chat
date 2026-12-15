use serde::{Deserialize, Serialize};

use super::error::ConfigError;

// Response rate limiting for the play zone's UDP answers, after BIND RRL. Each source
// prefix gets a rate per answered name, one for NXDOMAIN, one for errors, and a ceiling
// over all three. TCP and TSIG-signed requests are never limited.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayDnsRateLimitConfig {
    #[serde(default = "PlayDnsRateLimitConfig::default_enabled")]
    pub enabled: bool,
    #[serde(default = "PlayDnsRateLimitConfig::default_responses_per_second")]
    pub responses_per_second: u32,
    #[serde(default = "PlayDnsRateLimitConfig::default_nxdomains_per_second")]
    pub nxdomains_per_second: u32,
    #[serde(default = "PlayDnsRateLimitConfig::default_errors_per_second")]
    pub errors_per_second: u32,
    #[serde(default = "PlayDnsRateLimitConfig::default_all_per_second")]
    pub all_per_second: u32,
    // Every slip-th response over a limit goes out empty with TC set, so a real client
    // retries over TCP; the rest are dropped. 0 drops them all.
    #[serde(default = "PlayDnsRateLimitConfig::default_slip")]
    pub slip: u32,
    #[serde(default = "PlayDnsRateLimitConfig::default_ipv4_prefix_bits")]
    pub ipv4_prefix_bits: u8,
    #[serde(default = "PlayDnsRateLimitConfig::default_ipv6_prefix_bits")]
    pub ipv6_prefix_bits: u8,
}

impl Default for PlayDnsRateLimitConfig {
    fn default() -> Self {
        Self {
            enabled: Self::default_enabled(),
            responses_per_second: Self::default_responses_per_second(),
            nxdomains_per_second: Self::default_nxdomains_per_second(),
            errors_per_second: Self::default_errors_per_second(),
            all_per_second: Self::default_all_per_second(),
            slip: Self::default_slip(),
            ipv4_prefix_bits: Self::default_ipv4_prefix_bits(),
            ipv6_prefix_bits: Self::default_ipv6_prefix_bits(),
        }
    }
}

impl PlayDnsRateLimitConfig {
    fn default_enabled() -> bool {
        true
    }

    fn default_responses_per_second() -> u32 {
        20
    }

    fn default_nxdomains_per_second() -> u32 {
        10
    }

    fn default_errors_per_second() -> u32 {
        5
    }

    fn default_all_per_second() -> u32 {
        100
    }

    fn default_slip() -> u32 {
        2
    }

    fn default_ipv4_prefix_bits() -> u8 {
        24
    }

    fn default_ipv6_prefix_bits() -> u8 {
        56
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(1..=32).contains(&self.ipv4_prefix_bits) {
            return Err(ConfigError::Parse(
                "play.dns.rate_limit.ipv4_prefix_bits must be between 1 and 32".to_string(),
            ));
        }

        if !(1..=128).contains(&self.ipv6_prefix_bits) {
            return Err(ConfigError::Parse(
                "play.dns.rate_limit.ipv6_prefix_bits must be between 1 and 128".to_string(),
            ));
        }

        let rates = [
            self.responses_per_second,
            self.nxdomains_per_second,
            self.errors_per_second,
            self.all_per_second,
        ];
        if self.enabled && rates.contains(&0) {
            return Err(ConfigError::Parse(
                "play.dns.rate_limit rates must be at least 1 while it is enabled".to_string(),
            ));
        }

        Ok(())
    }
}
