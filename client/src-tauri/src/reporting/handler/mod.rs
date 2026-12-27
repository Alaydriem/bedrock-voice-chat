mod memory;
mod posthog;
mod sentry;

pub use self::memory::MemoryHandler;
pub use self::posthog::PostHogHandler;
pub use self::sentry::SentryHandler;

use super::Report;

// One destination for reports. `handle` and `flush` run on the handler's own thread; `accepts`
// runs on the caller's, so it must not block.
pub trait ReportHandler {
    fn name(&self) -> &'static str;
    fn accepts(&self, report: &Report) -> bool;
    fn handle(&self, report: &Report);
    fn flush(&self);
}

pub enum ReportHandlerType {
    Sentry(SentryHandler),
    PostHog(PostHogHandler),
    Memory(MemoryHandler),
}

impl ReportHandler for ReportHandlerType {
    fn name(&self) -> &'static str {
        match self {
            Self::Sentry(h) => h.name(),
            Self::PostHog(h) => h.name(),
            Self::Memory(h) => h.name(),
        }
    }

    fn accepts(&self, report: &Report) -> bool {
        match self {
            Self::Sentry(h) => h.accepts(report),
            Self::PostHog(h) => h.accepts(report),
            Self::Memory(h) => h.accepts(report),
        }
    }

    fn handle(&self, report: &Report) {
        match self {
            Self::Sentry(h) => h.handle(report),
            Self::PostHog(h) => h.handle(report),
            Self::Memory(h) => h.handle(report),
        }
    }

    fn flush(&self) {
        match self {
            Self::Sentry(h) => h.flush(),
            Self::PostHog(h) => h.flush(),
            Self::Memory(h) => h.flush(),
        }
    }
}
