use rocket::http::Status;
use rocket::request::{FromRequest, Outcome, Request};
use rocket_okapi::r#gen::OpenApiGenerator;
use rocket_okapi::request::{OpenApiFromRequest, RequestHeaderInput};
use sea_orm::DatabaseConnection;

use super::AppDb;

/// Request guard that borrows the managed application database connection.
pub struct Db<'r>(&'r DatabaseConnection);

impl<'r> Db<'r> {
    pub fn into_inner(self) -> &'r DatabaseConnection {
        self.0
    }
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for Db<'r> {
    type Error = ();

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        match req.rocket().state::<AppDb>() {
            Some(app_db) => Outcome::Success(Db(app_db.conn())),
            None => Outcome::Error((Status::InternalServerError, ())),
        }
    }
}

impl<'a> OpenApiFromRequest<'a> for Db<'a> {
    fn from_request_input(
        _gen: &mut OpenApiGenerator,
        _name: String,
        _required: bool,
    ) -> rocket_okapi::Result<RequestHeaderInput> {
        Ok(RequestHeaderInput::None)
    }
}
