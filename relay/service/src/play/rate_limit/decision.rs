// What happens to one UDP response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayDnsRateDecision {
    Send,
    // Sent empty with TC set, so a real client retries over TCP.
    Slip,
    Drop,
}
