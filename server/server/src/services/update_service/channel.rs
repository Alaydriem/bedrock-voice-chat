use semver::Version;

/// The release channel a build follows. `release.yml` publishes a version with a pre-release
/// part to `beta.json` and any other version to `latest.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseChannel {
    Stable,
    Beta,
}

impl ReleaseChannel {
    pub fn of(version: &Version) -> Self {
        if version.pre.is_empty() {
            Self::Stable
        } else {
            Self::Beta
        }
    }

    /// The manifests that can hold a newer release for this channel. Beta includes stable,
    /// because `beta.json` does not change when a stable release is published.
    pub fn manifest_files(self) -> &'static [&'static str] {
        match self {
            Self::Stable => &["latest.json"],
            Self::Beta => &["beta.json", "latest.json"],
        }
    }
}
