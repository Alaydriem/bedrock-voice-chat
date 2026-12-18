use serde::Serialize;

use super::{RegistrySnapshot, UsageSnapshot};

/// The properties of one registry event. Nothing here names a node, an address, a port, a
/// play name or a token: the node is known only by the event's hashed `distinct_id`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RegistryEventProperties {
    // Registry events describe nodes, not people, so PostHog makes no person profile.
    #[serde(rename = "$process_person_profile")]
    pub process_person_profile: bool,
    pub registry_version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refuse_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_declared: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_family: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<&'static str>,
    // Flattened, so each count is its own property PostHog can chart.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub usage: Option<UsageSnapshot>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<RegistrySnapshot>,
}
