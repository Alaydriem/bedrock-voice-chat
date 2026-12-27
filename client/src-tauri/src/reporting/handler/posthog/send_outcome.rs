/// What became of one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendOutcome {
    Accepted,
    // No answer, or one that says to come back later.
    Retry,
    // Something in the request will be refused every time.
    Refused,
    // The key is wrong, so everything sent with it will be refused.
    Unauthorized,
}
