use common::request::CodeLoginRequest;
use common::response::JsonMessage;
use common::response::LoginResponse;

use super::server::TestServer;

const ENDPOINT: &str = "/api/auth/code";

pub struct JsonLogin;

impl JsonLogin {
    pub async fn perform(
        env: &TestServer,
        request: &CodeLoginRequest,
    ) -> anyhow::Result<LoginResponse> {
        let resp = env
            .noauth_client()?
            .post(format!("{}{}", env.base_url, ENDPOINT))
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .json(request)
            .send()
            .await?;

        let status = resp.status();
        let wrapper: JsonMessage<LoginResponse> = resp.json().await?;

        if !status.is_success() {
            anyhow::bail!(
                "login failed: status={}, message={:?}",
                wrapper.status,
                wrapper.message
            );
        }

        wrapper
            .data
            .ok_or_else(|| anyhow::anyhow!("empty data field"))
    }
}
