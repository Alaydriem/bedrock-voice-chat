use std::time::Duration;

use serde::Serialize;

use crate::curia;
use crate::structs::analytics::posthog::{BatchRequest, CaptureEvent};

/// Sends events to the PostHog batch API. Failures are logged and dropped: telemetry never
/// holds up, retries or fails the work it describes.
pub struct PosthogTransport {
    client: reqwest::Client,
    host: String,
    api_key: String,
}

impl PosthogTransport {
    const TIMEOUT: Duration = Duration::from_secs(10);
    const CHUNK_SIZE: usize = 25;

    pub fn new(host: String, api_key: String) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Self::TIMEOUT)
                .build()
                .unwrap_or_default(),
            host,
            api_key,
        }
    }

    pub async fn send<P: Serialize>(&self, events: Vec<CaptureEvent<P>>) {
        let url = format!("{}/batch/", self.host.trim_end_matches('/'));
        let mut events = events.into_iter().peekable();
        while events.peek().is_some() {
            let batch = BatchRequest {
                api_key: self.api_key.clone(),
                batch: events.by_ref().take(Self::CHUNK_SIZE).collect(),
            };
            match self.client.post(&url).json(&batch).send().await {
                Ok(response) if response.status().is_success() => {}
                Ok(response) => {
                    let status = response.status().as_u16();
                    let body = response.text().await.unwrap_or_default();
                    curia::warn!("PostHog refused a batch", { "status": status, "body": body });
                }
                Err(e) => curia::warn!("PostHog request failed", { "error": e.to_string() }),
            }
        }
    }
}
