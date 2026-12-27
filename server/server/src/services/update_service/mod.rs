//! Finds out whether a newer BVC release than this build has been published.

mod channel;
mod manifest;

use std::sync::Arc;
use std::time::Duration;

use common::curia;
use common::errors::UpdateCheckError;
use common::net::ErrorChain;
use common::structs::update::UpdateStatus;
use reqwest::StatusCode;
use semver::Version;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

pub use channel::ReleaseChannel;
use manifest::UpdaterManifest;

pub struct UpdateService {
    http: reqwest::Client,
    base_url: String,
    current: Version,
}

impl UpdateService {
    /// The `www.` host answers directly. The bare domain redirects to plain http.
    const BASE_URL: &'static str = "https://www.bedrockvoicechat.com/updater";
    /// Replaces [`Self::BASE_URL`] in a debug build.
    const BASE_URL_ENV: &'static str = "BVC_UPDATE_BASE_URL";
    const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
    pub const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

    pub fn new(base_url: String, current: &str) -> Result<Self, UpdateCheckError> {
        let current = Version::parse(current)
            .map_err(|e| UpdateCheckError::Version(format!("{current}: {e}")))?;
        let http = reqwest::Client::builder()
            .timeout(Self::REQUEST_TIMEOUT)
            .build()
            .map_err(|e| UpdateCheckError::Request(ErrorChain::render(&e)))?;

        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            current,
        })
    }

    /// The check for the version this library was built as, against the public manifests.
    pub fn for_this_build() -> Result<Self, UpdateCheckError> {
        Self::new(Self::base_url(), crate::VERSION)
    }

    fn base_url() -> String {
        if cfg!(debug_assertions) {
            if let Some(url) = std::env::var(Self::BASE_URL_ENV)
                .ok()
                .filter(|url| !url.trim().is_empty())
            {
                return url;
            }
        }
        Self::BASE_URL.to_string()
    }

    /// Reads every manifest of this build's channel and reports the newest release above it.
    ///
    /// An update found in one manifest is reported even when another could not be read.
    pub async fn check(&self) -> Result<UpdateStatus, UpdateCheckError> {
        let mut newest: Option<Version> = None;
        let mut failure = None;

        for file in ReleaseChannel::of(&self.current).manifest_files() {
            match self.released(file).await {
                Ok(Some(version)) if version > self.current => {
                    newest = newest.max(Some(version));
                }
                Ok(_) => {}
                Err(e) => failure = Some(e),
            }
        }

        match (newest, failure) {
            (None, Some(e)) => Err(e),
            (newest, _) => Ok(UpdateStatus {
                current: self.current.to_string(),
                latest: newest.map(|version| version.to_string()),
            }),
        }
    }

    /// Checks now and then once per `every`, and logs a warning each time a newer release is out.
    pub fn spawn_daily(
        self: Arc<Self>,
        every: Duration,
        cancel: CancellationToken,
    ) -> JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = ticker.tick() => {}
                }
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = self.report() => {}
                }
            }
        })
    }

    async fn report(&self) {
        match self.check().await {
            Ok(UpdateStatus { current, latest: Some(latest) }) => curia::warn!(
                "a BVC update is available; Bedrock players may not be able to connect until this server is updated",
                { "current": current, "latest": latest }
            ),
            Ok(_) => {}
            Err(e) => curia::debug!("update check failed", { "error": e.to_string() }),
        }
    }

    /// The version `file` names, or `None` when its channel has no release yet.
    async fn released(&self, file: &str) -> Result<Option<Version>, UpdateCheckError> {
        let response = self
            .http
            .get(format!("{}/{file}", self.base_url))
            .send()
            .await
            .map_err(|e| UpdateCheckError::Request(ErrorChain::render(&e)))?;

        match response.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => return Ok(None),
            status => return Err(UpdateCheckError::Status(status.as_u16())),
        }

        let body = response
            .bytes()
            .await
            .map_err(|e| UpdateCheckError::Request(ErrorChain::render(&e)))?;
        let manifest: UpdaterManifest = serde_json::from_slice(&body)
            .map_err(|e| UpdateCheckError::Manifest(e.to_string()))?;

        Version::parse(&manifest.display_version)
            .map(Some)
            .map_err(|e| UpdateCheckError::Manifest(e.to_string()))
    }
}
