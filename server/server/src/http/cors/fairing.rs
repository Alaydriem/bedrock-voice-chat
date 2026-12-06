use crate::config::Cors;
use std::io::Cursor;
use rocket::fairing::{Fairing, Info, Kind};
use rocket::http::uri::Origin;
use rocket::http::{Header, Method, Status};
use rocket::{Build, Data, Request, Response, Rocket};
use std::str::FromStr;

/// Answers cross-origin requests for the HTTP API: GET, POST and PATCH from the
/// configured origins, or from any origin when the list is empty.
pub struct CorsFairing {
    pub allowed_origins: Vec<String>,
    pub allow_credentials: bool,
}

impl CorsFairing {
    pub fn new(config: &Cors) -> Self {
        Self {
            allowed_origins: config.allowed_origins.clone(),
            allow_credentials: config.allow_credentials,
        }
    }

    fn origin_allowed(&self, origin: &str) -> bool {
        self.allowed_origins.is_empty() || self.allowed_origins.iter().any(|o| o == origin)
    }

    fn method_allowed(method: Method) -> bool {
        match method {
            Method::Get | Method::Post | Method::Patch => true,
            _ => false,
        }
    }

    fn forbid(response: &mut Response<'_>) {
        response.set_status(Status::Forbidden);
        Self::clear_body(response);
    }

    fn clear_body(response: &mut Response<'_>) {
        response.set_sized_body(Some(0usize), Cursor::new(Vec::<u8>::new()));
    }

    fn reroute_to_forbidden(request: &mut Request<'_>) {
        if let Ok(uri) = Origin::parse(FORBIDDEN_PATH) {
            request.set_method(Method::Get);
            request.set_uri(uri);
        }
    }
}

// Fixed path of the route a rejected request is rerouted to, so its handler never runs.
const FORBIDDEN_PATH: &str = "/__bvc_cors/forbidden";

#[rocket::get("/forbidden")]
fn forbidden() -> (Status, &'static str) {
    (Status::Forbidden, "")
}

#[rocket::async_trait]
impl Fairing for CorsFairing {
    fn info(&self) -> Info {
        Info {
            name: "CORS",
            kind: Kind::Ignite | Kind::Request | Kind::Response,
        }
    }

    async fn on_ignite(&self, rocket: Rocket<Build>) -> rocket::fairing::Result {
        Ok(rocket.mount("/__bvc_cors", rocket::routes![forbidden]))
    }

    async fn on_request(&self, request: &mut Request<'_>, _: &mut Data<'_>) {
        let Some(origin) = request.headers().get_one("Origin") else {
            return;
        };

        let rejected = if !self.origin_allowed(origin) {
            true
        } else if request.method() == Method::Options {
            request
                .headers()
                .get_one("Access-Control-Request-Method")
                .map(|m| {
                    !Method::from_str(m)
                        .map(Self::method_allowed)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        } else {
            false
        };

        if rejected {
            Self::reroute_to_forbidden(request);
        }
    }

    async fn on_response<'r>(&self, request: &'r Request<'_>, response: &mut Response<'r>) {
        let Some(origin) = request.headers().get_one("Origin") else {
            return;
        };

        if request.uri().path().as_str() == FORBIDDEN_PATH {
            return;
        }

        if !self.origin_allowed(origin) {
            Self::forbid(response);
            return;
        }

        let requested_method = request.headers().get_one("Access-Control-Request-Method");
        let is_preflight = request.method() == Method::Options && requested_method.is_some();

        if is_preflight {
            let method_ok = requested_method
                .and_then(|m| Method::from_str(m).ok())
                .map(Self::method_allowed)
                .unwrap_or(false);
            if !method_ok {
                Self::forbid(response);
                return;
            }
            response.set_status(Status::NoContent);
            Self::clear_body(response);
            response.set_header(Header::new(
                "Access-Control-Allow-Methods",
                "GET, POST, PATCH",
            ));
            if let Some(headers) = request.headers().get_one("Access-Control-Request-Headers") {
                response.set_header(Header::new(
                    "Access-Control-Allow-Headers",
                    headers.to_string(),
                ));
            }
        }

        if self.allowed_origins.is_empty() && !self.allow_credentials {
            response.set_header(Header::new("Access-Control-Allow-Origin", "*"));
        } else {
            response.set_header(Header::new(
                "Access-Control-Allow-Origin",
                origin.to_string(),
            ));
            response.set_header(Header::new("Vary", "Origin"));
        }
        if self.allow_credentials {
            response.set_header(Header::new("Access-Control-Allow-Credentials", "true"));
        }
    }
}
