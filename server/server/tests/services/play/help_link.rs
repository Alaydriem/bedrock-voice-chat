//! The wiki links a play failure points to. The anchors are a contract with the wiki's
//! heading text.

use bvc_server_lib::services::play::{PlayError, PlayHelpLink};

const BASE: &str = "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/";

#[test]
fn each_outcome_links_to_its_heading() {
    let cases = [
        ("Refused", "#nothing-answered-on-the-port"),
        ("TimedOut", "#nothing-answered-on-the-port"),
        ("WrongService", "#another-service-answers-on-the-port"),
        ("AddressCgnat", "#behind-cgnat"),
        ("AddressNotPublic", "#the-address-is-private"),
    ];
    for (kind, anchor) in cases {
        assert_eq!(PlayHelpLink::for_outcome(kind), format!("{BASE}{anchor}"), "{kind}");
    }
}

#[test]
fn anything_else_links_to_the_general_page() {
    assert_eq!(PlayHelpLink::for_outcome("RegistryError"), BASE);
    assert_eq!(PlayHelpLink::GENERAL, BASE);
}

#[test]
fn a_startup_error_takes_the_link_its_play_error_names() {
    let error = anyhow::Error::from(PlayError::ClaimGaveUp {
        max: 3,
        reason: "Internal".to_string(),
        help_url: PlayHelpLink::BEHIND_CGNAT,
    })
    .context("starting play");

    assert_eq!(PlayHelpLink::for_error(&error), PlayHelpLink::BEHIND_CGNAT);
}

#[test]
fn a_startup_error_without_a_play_error_takes_the_general_link() {
    let error = anyhow::Error::from(std::io::Error::other("bind failed"));
    assert_eq!(PlayHelpLink::for_error(&error), BASE);
}
