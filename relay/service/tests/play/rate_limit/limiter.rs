use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bvc_relay_service::config::PlayDnsRateLimitConfig;
use bvc_relay_service::play::{PlayDnsRateBucket, PlayDnsRateDecision, PlayDnsRateLimiter};

use PlayDnsRateDecision::{Drop, Send, Slip};

fn config(change: impl FnOnce(&mut PlayDnsRateLimitConfig)) -> PlayDnsRateLimitConfig {
    let mut config = PlayDnsRateLimitConfig::default();
    change(&mut config);
    config
}

fn ip(text: &str) -> IpAddr {
    text.parse().expect("an address")
}

fn answer(name: &str) -> PlayDnsRateBucket {
    PlayDnsRateBucket::Answer(name.to_string())
}

fn admits(
    limiter: &PlayDnsRateLimiter,
    source: &str,
    bucket: &PlayDnsRateBucket,
    now: Instant,
    count: usize,
) -> Vec<PlayDnsRateDecision> {
    (0..count)
        .map(|_| limiter.admit(ip(source), bucket.clone(), now))
        .collect()
}

#[test]
fn answers_up_to_the_rate_are_sent() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.responses_per_second = 3));

    let decisions = admits(&limiter, "192.0.2.1", &answer("a"), Instant::now(), 3);

    assert_eq!(decisions, vec![Send, Send, Send]);
}

#[test]
fn over_the_rate_alternates_drop_and_slip_with_slip_2() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.responses_per_second = 3));

    let decisions = admits(&limiter, "192.0.2.1", &answer("a"), Instant::now(), 7);

    assert_eq!(decisions, vec![Send, Send, Send, Drop, Slip, Drop, Slip]);
}

#[test]
fn slip_1_truncates_every_over_limit_response() {
    let limiter = PlayDnsRateLimiter::new(config(|c| {
        c.responses_per_second = 1;
        c.slip = 1;
    }));

    let decisions = admits(&limiter, "192.0.2.1", &answer("a"), Instant::now(), 4);

    assert_eq!(decisions, vec![Send, Slip, Slip, Slip]);
}

#[test]
fn slip_0_drops_every_over_limit_response() {
    let limiter = PlayDnsRateLimiter::new(config(|c| {
        c.responses_per_second = 1;
        c.slip = 0;
    }));

    let decisions = admits(&limiter, "192.0.2.1", &answer("a"), Instant::now(), 4);

    assert_eq!(decisions, vec![Send, Drop, Drop, Drop]);
}

#[test]
fn the_next_second_admits_again() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.responses_per_second = 1));
    let now = Instant::now();
    admits(&limiter, "192.0.2.1", &answer("a"), now, 3);

    let later = limiter.admit(ip("192.0.2.1"), answer("a"), now + Duration::from_secs(1));

    assert_eq!(later, Send);
}

#[test]
fn each_owner_name_has_its_own_rate() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.responses_per_second = 2));
    let now = Instant::now();
    admits(&limiter, "192.0.2.1", &answer("a"), now, 2);

    assert_ne!(limiter.admit(ip("192.0.2.1"), answer("a"), now), Send);
    assert_eq!(limiter.admit(ip("192.0.2.1"), answer("b"), now), Send);
}

#[test]
fn the_prefix_ceiling_caps_all_buckets_together() {
    let limiter = PlayDnsRateLimiter::new(config(|c| {
        c.responses_per_second = 3;
        c.all_per_second = 4;
    }));
    let now = Instant::now();

    assert_eq!(admits(&limiter, "192.0.2.1", &answer("a"), now, 3), vec![Send, Send, Send]);
    assert_eq!(limiter.admit(ip("192.0.2.1"), answer("b"), now), Send);
    assert_ne!(limiter.admit(ip("192.0.2.1"), answer("b"), now), Send);
    assert_ne!(limiter.admit(ip("192.0.2.1"), PlayDnsRateBucket::NxDomain, now), Send);
}

#[test]
fn the_nxdomain_and_error_buckets_have_their_own_rates() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.errors_per_second = 2));
    let now = Instant::now();

    let errors = admits(&limiter, "192.0.2.1", &PlayDnsRateBucket::Error, now, 3);

    assert_eq!(&errors[..2], &[Send, Send]);
    assert_ne!(errors[2], Send);
    assert_eq!(limiter.admit(ip("192.0.2.1"), PlayDnsRateBucket::NxDomain, now), Send);
}

#[test]
fn sources_in_one_v4_slash24_share_a_limit() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.responses_per_second = 1));
    let now = Instant::now();

    assert_eq!(limiter.admit(ip("192.0.2.1"), answer("a"), now), Send);
    assert_ne!(limiter.admit(ip("192.0.2.200"), answer("a"), now), Send);
    assert_eq!(limiter.admit(ip("198.51.100.1"), answer("a"), now), Send);
}

#[test]
fn v6_sources_in_one_slash56_share_a_limit() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.responses_per_second = 1));
    let now = Instant::now();

    assert_eq!(limiter.admit(ip("2001:db8:0:1::1"), answer("a"), now), Send);
    assert_ne!(limiter.admit(ip("2001:db8:0:ff::1"), answer("a"), now), Send);
    assert_eq!(limiter.admit(ip("2001:db8:1::1"), answer("a"), now), Send);
}

// A dual-stack socket reports IPv4 sources as ::ffff:a.b.c.d. Without folding, each would
// be a /56 of its own and escape the IPv4 /24 limit.
#[test]
fn an_ipv4_mapped_source_shares_the_v4_limit() {
    let limiter = PlayDnsRateLimiter::new(config(|c| c.responses_per_second = 1));
    let now = Instant::now();

    assert_eq!(limiter.admit(ip("::ffff:192.0.2.1"), answer("a"), now), Send);
    assert_ne!(limiter.admit(ip("192.0.2.7"), answer("a"), now), Send);
}

#[test]
fn a_disabled_limiter_sends_everything() {
    let limiter = PlayDnsRateLimiter::new(config(|c| {
        c.enabled = false;
        c.responses_per_second = 1;
    }));

    let decisions = admits(&limiter, "192.0.2.1", &answer("a"), Instant::now(), 50);

    assert!(decisions.iter().all(|d| *d == Send));
}

#[test]
fn concurrent_admits_never_exceed_the_rate() {
    let limiter = PlayDnsRateLimiter::new_shared(config(|c| c.responses_per_second = 10));
    let now = Instant::now();

    let threads: Vec<_> = (0..8)
        .map(|_| {
            let limiter = Arc::clone(&limiter);
            std::thread::spawn(move || {
                (0..50)
                    .filter(|_| limiter.admit(ip("192.0.2.1"), answer("a"), now) == Send)
                    .count()
            })
        })
        .collect();
    let sent: usize = threads
        .into_iter()
        .map(|t| t.join().expect("the thread finishes"))
        .sum();

    assert_eq!(sent, 10);
}
