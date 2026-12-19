/// Which configured TSIG key verified a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayTsigKeyId {
    // `play.dns.tsig`.
    Shared,
    // The key of `play.dns.secondaries[index]`.
    Secondary(usize),
}
