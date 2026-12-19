use super::PlayError;
use crate::runtime::RuntimeError;

/// The wiki page that explains a play failure.
///
/// The anchors come from heading text on the wiki's troubleshooting page. Changing a heading
/// there breaks the link here.
pub struct PlayHelpLink;

impl PlayHelpLink {
    pub const GENERAL: &'static str = "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/";
    pub const NOTHING_ANSWERED: &'static str =
        "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/#nothing-answered-on-the-port";
    pub const ANOTHER_SERVICE: &'static str =
        "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/#another-service-answers-on-the-port";
    pub const BEHIND_CGNAT: &'static str =
        "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/#behind-cgnat";
    pub const ADDRESS_PRIVATE: &'static str =
        "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/#the-address-is-private";

    /// `kind` is a `PlayPreflightOutcome::kind()` value.
    pub fn for_outcome(kind: &str) -> &'static str {
        match kind {
            "Refused" | "TimedOut" => Self::NOTHING_ANSWERED,
            "WrongService" => Self::ANOTHER_SERVICE,
            "AddressCgnat" => Self::BEHIND_CGNAT,
            "AddressNotPublic" => Self::ADDRESS_PRIVATE,
            _ => Self::GENERAL,
        }
    }

    /// The link a startup failure points to: the one its error names, else the general page.
    pub fn for_error(error: &anyhow::Error) -> &'static str {
        error
            .chain()
            .find_map(|cause| {
                cause
                    .downcast_ref::<PlayError>()
                    .and_then(PlayError::help_url)
                    .or_else(|| cause.downcast_ref::<RuntimeError>().and_then(RuntimeError::help_url))
            })
            .unwrap_or(Self::GENERAL)
    }
}
