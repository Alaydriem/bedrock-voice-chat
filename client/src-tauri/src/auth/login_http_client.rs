use common::rustls::BvcClientTls;

use common::structs::reachability::AddressFamilyPreference;
use tauri_plugin_http::reqwest;

use crate::auth::LoginClientConfig;

pub struct LoginHttpClient;

impl LoginHttpClient {
    pub const CONFIG_ENDPOINT: &'static str = "api/config";
    pub const AUTH_ENDPOINT: &'static str = "api/auth/minecraft";

    pub(crate) fn build(preference: AddressFamilyPreference) -> reqwest::Client {
        let config = LoginClientConfig::new(preference);

        let mut builder = BvcClientTls::http_client_builder(None, None)
            .expect("the built-in TLS configuration must build")
            .timeout(config.timeout())
            .connect_timeout(config.connect_timeout());

        if let Some(local) = config.local_address() {
            builder = builder.local_address(local);
        }

        builder.build().unwrap()
    }
}
