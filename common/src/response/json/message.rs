//! JSON message envelope for API responses

use serde::{Deserialize, Serialize};

use super::JsonError;

/// Standard JSON message wrapper for API responses
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JsonMessage<T> {
    pub status: u16,
    pub data: Option<T>,
    pub message: Option<String>,
    pub errors: Option<JsonError>,
}

#[cfg(feature = "openapi")]
impl<T: serde::Serialize + schemars::JsonSchema> schemars::JsonSchema for JsonMessage<T> {
    fn schema_name() -> String {
        format!("JsonMessage_{}", T::schema_name())
    }

    fn json_schema(r#gen: &mut schemars::r#gen::SchemaGenerator) -> schemars::schema::Schema {
        use schemars::schema::*;

        let obj = SchemaObject {
            instance_type: Some(InstanceType::Object.into()),
            object: Some(Box::new(ObjectValidation {
                properties: {
                    let mut props = schemars::Map::new();
                    props.insert("status".into(), r#gen.subschema_for::<u16>());
                    props.insert("data".into(), r#gen.subschema_for::<Option<T>>());
                    props.insert("message".into(), r#gen.subschema_for::<Option<String>>());
                    props.insert("errors".into(), r#gen.subschema_for::<Option<JsonError>>());
                    props
                },
                required: {
                    let mut req = std::collections::BTreeSet::new();
                    req.insert("status".into());
                    req
                },
                ..Default::default()
            })),
            ..Default::default()
        };
        Schema::Object(obj)
    }
}
