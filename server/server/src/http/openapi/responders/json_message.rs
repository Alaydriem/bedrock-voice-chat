use common::response::JsonMessage;
use okapi::openapi3::Responses;
use rocket::http::Status;
use rocket::request::Request;
use rocket::response::{self, Responder, status};
use rocket::serde::json::Json;
use rocket_okapi::r#gen::OpenApiGenerator;
use rocket_okapi::response::OpenApiResponderInner;

/// A `JsonMessage` envelope answered with an explicit status code.
pub struct JsonMessageResponse<T: serde::Serialize> {
    status: Status,
    data: Option<T>,
    message: Option<String>,
}

impl<T: serde::Serialize> JsonMessageResponse<T> {
    pub fn new(status: Status, data: Option<T>, message: Option<String>) -> Self {
        Self {
            status,
            data,
            message,
        }
    }
}

impl<'r, T: serde::Serialize + Send + 'static> Responder<'r, 'static> for JsonMessageResponse<T> {
    fn respond_to(self, request: &'r Request<'_>) -> response::Result<'static> {
        status::Custom(
            self.status,
            Json(JsonMessage {
                status: self.status.code,
                data: self.data,
                message: self.message,
                errors: None,
            }),
        )
        .respond_to(request)
    }
}

impl<T: serde::Serialize + schemars::JsonSchema + Send + 'static> OpenApiResponderInner
    for JsonMessageResponse<T>
{
    fn responses(generator: &mut OpenApiGenerator) -> rocket_okapi::Result<Responses> {
        <Json<JsonMessage<T>>>::responses(generator)
    }
}
