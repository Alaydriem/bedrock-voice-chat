use serde::{Deserialize, Serialize};
use ts_rs::TS;

// The serialized names are the values of the `feedback_kind` tag in Sentry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
#[serde(rename_all = "lowercase")]
pub enum FeedbackKind {
    Problem,
    Idea,
    Working,
}
