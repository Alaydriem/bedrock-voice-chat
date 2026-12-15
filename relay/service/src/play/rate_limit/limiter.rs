use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use moka::sync::Cache;

use crate::config::PlayDnsRateLimitConfig;

use super::bucket::PlayDnsRateBucket;
use super::decision::PlayDnsRateDecision;
use super::source_prefix::PlayDnsSourcePrefix;

// Decides, per UDP response, whether it goes out whole, empty with TC set, or not at all.
//
// A spoofed query aims the response at the victim, so the victim's prefix is what is
// metered: however many hosts send the queries, the victim receives at most
// `all_per_second` responses from this server.
pub struct PlayDnsRateLimiter {
    config: PlayDnsRateLimitConfig,
    // Window start and responses sent, per prefix and bucket.
    buckets: Cache<(IpAddr, PlayDnsRateBucket), (Instant, u32)>,
    // Window start, responses sent, and responses over a limit, per prefix.
    prefixes: Cache<IpAddr, (Instant, u32, u32)>,
    // Held across the reads and writes of one admission, so concurrent requests cannot
    // all pass a check that only the first of them would.
    admission: Mutex<()>,
}

impl PlayDnsRateLimiter {
    const WINDOW: Duration = Duration::from_secs(1);
    const RETAIN: Duration = Duration::from_secs(2);
    const CAPACITY: u64 = 100_000;

    pub fn new(config: PlayDnsRateLimitConfig) -> Self {
        Self {
            config,
            buckets: Cache::builder()
                .time_to_live(Self::RETAIN)
                .max_capacity(Self::CAPACITY)
                .build(),
            prefixes: Cache::builder()
                .time_to_live(Self::RETAIN)
                .max_capacity(Self::CAPACITY)
                .build(),
            admission: Mutex::new(()),
        }
    }

    pub fn new_shared(config: PlayDnsRateLimitConfig) -> Arc<Self> {
        Arc::new(Self::new(config))
    }

    pub fn admit(
        &self,
        source: IpAddr,
        bucket: PlayDnsRateBucket,
        now: Instant,
    ) -> PlayDnsRateDecision {
        if !self.config.enabled {
            return PlayDnsRateDecision::Send;
        }

        let prefix = PlayDnsSourcePrefix::of(
            source,
            self.config.ipv4_prefix_bits,
            self.config.ipv6_prefix_bits,
        );
        let rate = self.rate(&bucket);
        let key = (prefix, bucket);

        let _guard = self.admission.lock().expect("the rate limiter is not poisoned");

        let (bucket_start, bucket_sent) = match self.buckets.get(&key) {
            Some((start, sent)) if Self::current(start, now) => (start, sent),
            _ => (now, 0),
        };
        let (prefix_start, prefix_sent, prefix_over) = match self.prefixes.get(&prefix) {
            Some((start, sent, over)) if Self::current(start, now) => (start, sent, over),
            _ => (now, 0, 0),
        };

        if bucket_sent < rate && prefix_sent < self.config.all_per_second {
            self.buckets.insert(key, (bucket_start, bucket_sent + 1));
            self.prefixes
                .insert(prefix, (prefix_start, prefix_sent + 1, prefix_over));
            return PlayDnsRateDecision::Send;
        }

        let over = prefix_over + 1;
        self.prefixes.insert(prefix, (prefix_start, prefix_sent, over));

        if self.config.slip > 0 && over % self.config.slip == 0 {
            PlayDnsRateDecision::Slip
        } else {
            PlayDnsRateDecision::Drop
        }
    }

    fn rate(&self, bucket: &PlayDnsRateBucket) -> u32 {
        match bucket {
            PlayDnsRateBucket::Answer(_) => self.config.responses_per_second,
            PlayDnsRateBucket::NxDomain => self.config.nxdomains_per_second,
            PlayDnsRateBucket::Error => self.config.errors_per_second,
        }
    }

    fn current(start: Instant, now: Instant) -> bool {
        now.saturating_duration_since(start) < Self::WINDOW
    }
}
