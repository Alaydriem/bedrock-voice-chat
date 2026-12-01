use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::PseudonymKind;

#[derive(Debug, Clone, Default)]
pub struct RoutedFields {
    pub tags: Vec<(String, String)>,
    pub attributes: Map<String, Value>,
    pub context: Map<String, Value>,
    // Raw values. Only `PseudonymizedFields::convert` may turn these into something sent.
    pub pseudonymized: BTreeMap<String, (PseudonymKind, Value)>,
}
