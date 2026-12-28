use serde::Deserialize;

/// The part of the published updater manifest a version check reads.
#[derive(Debug, Deserialize)]
pub(super) struct UpdaterManifest {
    /// The release name, such as `1.0.0-beta.37`. The manifest's own `version` is the encoded
    /// form the app installers compare.
    pub display_version: String,
}
