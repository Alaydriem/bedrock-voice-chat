use tauri_plugin_curia::curia::Fields;

use crate::logging::Defect;

use common::telemetry::ServerKind;

use super::{Destination, FieldSpec, PseudonymKind, RoutedFields};

const RESERVED: &[&str] = &["ts", "level", "target", "msg", "session_id"];

// AudioDeviceHost's variants are cfg-gated per platform, so the union is
// declared here rather than a per-target set: a Windows user's log file read on
// a Linux triage machine must keep device_host as a tag.
const DECLARED: &[FieldSpec] = &[
    FieldSpec {
        name: "transport",
        destination: Destination::Tag,
        variants: &["quic", "wss"],
    },
    FieldSpec {
        name: "device_host",
        destination: Destination::Tag,
        variants: &["asio", "wasapi", "aaudio", "coreaudio", "alsa", "jack"],
    },
    FieldSpec {
        name: "io",
        destination: Destination::Tag,
        variants: &["input", "output"],
    },
    FieldSpec {
        name: "game",
        destination: Destination::Tag,
        variants: &["minecraft", "bedrock"],
    },
    FieldSpec {
        name: "defect",
        destination: Destination::Tag,
        variants: Defect::NAMES,
    },
    FieldSpec {
        name: "error",
        destination: Destination::Attribute,
        variants: &[],
    },
    FieldSpec {
        name: "device_name",
        destination: Destination::Attribute,
        variants: &[],
    },
    FieldSpec {
        name: "player",
        destination: Destination::Pseudonym(PseudonymKind::Player),
        variants: &[],
    },
    FieldSpec {
        name: "server",
        destination: Destination::Pseudonym(PseudonymKind::Server),
        variants: &[],
    },
    FieldSpec {
        name: "host",
        destination: Destination::Pseudonym(PseudonymKind::Server),
        variants: &[],
    },
    FieldSpec {
        name: "channel_id",
        destination: Destination::Attribute,
        variants: &[],
    },
    FieldSpec {
        name: "frames",
        destination: Destination::Attribute,
        variants: &[],
    },
    FieldSpec {
        name: "latency_ms",
        destination: Destination::Attribute,
        variants: &[],
    },
    FieldSpec {
        name: "seq",
        destination: Destination::Attribute,
        variants: &[],
    },
];

pub struct Vocabulary;

impl Vocabulary {
    pub fn declared() -> &'static [FieldSpec] {
        DECLARED
    }

    pub fn is_reserved(key: &str) -> bool {
        RESERVED.contains(&key)
    }

    fn spec(name: &str) -> Option<&'static FieldSpec> {
        DECLARED.iter().find(|f| f.name == name)
    }

    // Tag-destination fields only, for the throttle fingerprint. Attribute
    // fields are excluded deliberately: folding device_name in would defeat the
    // throttle this is meant to sharpen.
    pub fn tag_fields(fields: &Fields) -> Vec<(String, String)> {
        Self::route(fields).tags
    }

    pub fn route(fields: &Fields) -> RoutedFields {
        let mut routed = RoutedFields::default();

        for (key, value) in fields.as_map() {
            // An `Option` field passed as `None`: the value is unknown, so the field is absent.
            if value.is_null() {
                continue;
            }
            match Self::spec(key) {
                Some(spec) => match spec.destination {
                    Destination::Tag => match value.as_str() {
                        Some(s) if spec.variants.contains(&s) => {
                            routed.tags.push((key.clone(), s.to_string()));
                        }
                        // A typo, or a webview caller sending anything it likes.
                        // Searchable as an attribute, never an unbounded tag.
                        _ => {
                            routed.attributes.insert(key.clone(), value.clone());
                        }
                    },
                    Destination::Attribute => {
                        routed.attributes.insert(key.clone(), value.clone());
                    }
                    Destination::Context => {
                        routed.context.insert(key.clone(), value.clone());
                    }
                    Destination::Pseudonym(kind) => {
                        // The kind of address identifies no one and separates LAN, CGNAT and
                        // hosted failures, so it is a tag and joins the throttle fingerprint.
                        if kind == PseudonymKind::Server {
                            if let Some(address) = value.as_str() {
                                routed.tags.push((
                                    "server_kind".to_string(),
                                    ServerKind::of(address).as_str().to_string(),
                                ));
                            }
                        }
                        routed.pseudonymized.insert(key.clone(), (kind, value.clone()));
                    }
                },
                // An undeclared field is still evidence. Context costs nothing
                // and is never indexed.
                None => {
                    routed.context.insert(key.clone(), value.clone());
                }
            }
        }

        routed
    }
}
