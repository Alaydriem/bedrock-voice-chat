use super::PseudonymKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Tag,
    Attribute,
    Context,
    // Kept raw for local sinks; converted to a reference on the way to Sentry and PostHog.
    Pseudonym(PseudonymKind),
}
