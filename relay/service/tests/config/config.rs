use std::collections::HashMap;

use bvc_relay_service::config::RelayConfig;

const INTERPOLATED: &str = r#"
listen = "0.0.0.0:28285"
node_dir = "/var/lib/bvc-relay"
database_url = "sqlite::memory:"
zone = "bedrockvc.stream"

discord {
    guild_id = "1234"
    bot_token = "${env.BVC_RELAY_DISCORD_BOT_TOKEN}"
    client_id = "client-id"
    client_secret = "client-secret"
    qualifying_role_ids = ["role-a"]
}

cloudflare {
    api_token = "${env.BVC_RELAY_CLOUDFLARE_TOKEN}"
    zone_id = "zone-id"
}

"#;

const SAMPLE: &str = r#"
listen = "0.0.0.0:28285"
node_dir = "/var/lib/bvc-relay"
database_url = "sqlite::memory:"
zone = "bedrockvc.stream"

discord {
    guild_id = "1234"
    bot_token = "bot-token"
    client_id = "client-id"
    client_secret = "client-secret"
    qualifying_role_ids = ["role-a", "role-b"]
}

cloudflare {
    api_token = "cf-token"
    zone_id = "zone-id"
}

"#;

// A member holding any configured role qualifies. The set is configuration, not a
// tier model, so this is the whole of the entitlement decision.
#[test]
fn a_member_holding_any_configured_role_qualifies() {
    let config = RelayConfig::from_hcl(SAMPLE).expect("sample config parses");

    assert!(config.discord.qualifies(&["role-b".to_string()]));
}

#[test]
fn a_member_holding_no_configured_role_does_not_qualify() {
    let config = RelayConfig::from_hcl(SAMPLE).expect("sample config parses");

    assert!(!config.discord.qualifies(&["role-z".to_string()]));
}

// An empty configured set must refuse everyone rather than admit everyone. A
// misconfigured relay that hands out names to any guild member is worse than one
// that hands out none.
#[test]
fn an_empty_configured_role_set_refuses_everyone() {
    let config = RelayConfig::from_hcl(
        SAMPLE
            .replace(
                r#"qualifying_role_ids = ["role-a", "role-b"]"#,
                "qualifying_role_ids = []",
            )
            .as_str(),
    )
    .expect("config with an empty role set parses");

    assert!(!config.discord.qualifies(&["role-a".to_string()]));
}

// Secrets arrive through the environment rather than living in the file. The
// Cloudflare token can rewrite every operator's address; the bot token reads guild
// membership. Neither belongs in a document an operator copies between hosts.
#[test]
fn env_references_are_interpolated() {
    let mut env = HashMap::new();
    env.insert(
        "BVC_RELAY_DISCORD_BOT_TOKEN".to_string(),
        "bot-secret".to_string(),
    );
    env.insert(
        "BVC_RELAY_CLOUDFLARE_TOKEN".to_string(),
        "cf-secret".to_string(),
    );

    let config = RelayConfig::from_hcl_with_env(INTERPOLATED, &env).expect("interpolates");

    assert_eq!(config.discord.bot_token, "bot-secret");
    assert_eq!(config.cloudflare.api_token, "cf-secret");
}

// An unset variable is a hard error, never a silent empty string. A relay that
// started with an empty Cloudflare token would authenticate against nothing and
// report it only at the first challenge, hours into a deployment.
#[test]
fn an_unset_env_reference_is_refused() {
    let env = HashMap::new();

    assert!(RelayConfig::from_hcl_with_env(INTERPOLATED, &env).is_err());
}

const WITH_HTTP: &str = r#"
listen = "0.0.0.0:28285"
node_dir = "/var/lib/bvc-relay"
database_url = "sqlite::memory:"
zone = "bedrockvc.stream"

discord {
    guild_id = "1234"
    bot_token = "bot-token"
    client_id = "client-id"
    client_secret = "client-secret"
    qualifying_role_ids = ["role-a"]
}

cloudflare {
    api_token = "cf-token"
    zone_id = "zone-id"
}

http {
    hostname = "registry.bedrockvoicechat.com"
    page_origin = "https://bedrockvoicechat.com"
    cert_dir = "/var/lib/bvc-relay/certs"

    acme "cloudflare" {
        email = "ops@example.com"
        api_token = "cf-multi-zone-token"
    }
}
"#;

// The redirect URI is registered with Discord and must match byte for byte. Building
// it from the hostname rather than configuring it separately removes the way those
// two drift apart, which fails as an opaque OAuth error rather than a config one.
#[test]
fn the_redirect_uri_is_derived_from_the_hostname() {
    let config = RelayConfig::from_hcl(WITH_HTTP).expect("parses");

    assert_eq!(
        config.http.redirect_uri(),
        "https://registry.bedrockvoicechat.com/oauth/callback"
    );
}

// A labelled block, so the label names the provider. A second provider becomes an
// additional label rather than a breaking change to this one.
#[test]
fn the_acme_provider_is_named_by_its_block_label() {
    let config = RelayConfig::from_hcl(WITH_HTTP).expect("parses");

    let acme = config.http.cloudflare().expect("a cloudflare block");
    assert_eq!(acme.email, "ops@example.com");
    assert_eq!(acme.api_token, "cf-multi-zone-token");
}

// Production by default. A registry that quietly ordered from staging would serve a
// certificate no browser trusts, and the symptom is a TLS warning rather than
// anything naming the directory.
#[test]
fn the_acme_directory_defaults_to_production() {
    let config = RelayConfig::from_hcl(WITH_HTTP).expect("parses");

    assert_eq!(
        config
            .http
            .cloudflare()
            .expect("a cloudflare block")
            .directory,
        "https://acme-v02.api.letsencrypt.org/directory"
    );
}

// iroh and its transport log heavily below `info` and bury every line an operator
// needs. A bare level would silence the registry too, or drown it — the directives are
// what keep `debug` usable for chasing an enrollment.
#[test]
fn a_verbose_level_still_holds_the_transport_down() {
    let logger = bvc_relay_service::config::LoggerConfig {
        level: "debug".to_string(),
        path: "/tmp/logs".to_string(),
    };

    let directives = logger.directives();
    assert!(directives.starts_with("debug"));
    assert!(directives.contains("iroh=info"));
}

// hickory-server logs per packet: every answer at `info`, and a spoofed source it cannot
// answer at `warn`. At either level a packet flood would become a log flood.
#[test]
fn the_info_and_warn_levels_hold_hickory_per_packet_lines_down() {
    for level in ["info", "warn"] {
        let logger = bvc_relay_service::config::LoggerConfig {
            level: level.to_string(),
            path: "/tmp/logs".to_string(),
        };

        assert!(logger.directives().contains("hickory_server=error"), "{level}");
    }
}

// An unrecognised level reads as `info` rather than as silence. A typo that turned
// logging off would be discovered only when something needed diagnosing.
#[test]
fn an_unknown_level_falls_back_to_info() {
    let logger = bvc_relay_service::config::LoggerConfig {
        level: "chatty".to_string(),
        path: "/tmp/logs".to_string(),
    };

    assert!(logger.directives().starts_with("info"));
}

// Console is unconditional and the file is configured. A config with no logger block
// still logs, because a registry that came up silent is one nobody can diagnose.
#[test]
fn a_config_without_a_logger_block_still_has_a_level_and_a_path() {
    let config = RelayConfig::from_hcl(WITH_HTTP).expect("parses");

    assert_eq!(config.logger.level, "info");
    assert!(!config.logger.path.is_empty());
}

fn with_advertise(value: &str) -> RelayConfig {
    RelayConfig::from_hcl(&format!("{SAMPLE}\nadvertise_address = \"{value}\"\n"))
        .expect("parses")
}

// A bare IP is the common case: the port Docker publishes is the port the endpoint binds.
#[test]
fn an_advertised_ip_takes_the_enroll_port() {
    let config = with_advertise("165.245.164.210");

    assert_eq!(
        config.advertised_address().expect("valid"),
        Some("165.245.164.210:28286".parse().expect("socket"))
    );
}

// A published port that differs from the bound one is named explicitly and kept as given.
#[test]
fn an_advertised_ip_and_port_is_kept_as_given() {
    let config = with_advertise("[2604:a880:6:7::1264:7000]:443");

    assert_eq!(
        config.advertised_address().expect("valid"),
        Some("[2604:a880:6:7::1264:7000]:443".parse().expect("socket"))
    );
}

// Compose maps an unset variable to an empty string, so empty has to mean "none" rather
// than refuse to start a host-networked registry that needs no address.
#[test]
fn an_empty_advertised_address_is_none() {
    assert_eq!(with_advertise("  ").advertised_address().expect("valid"), None);
    assert_eq!(
        RelayConfig::from_hcl(SAMPLE)
            .expect("parses")
            .advertised_address()
            .expect("valid"),
        None
    );
}

// A typo is refused at startup. Accepting it would log a link servers bake and cannot dial.
#[test]
fn an_unparseable_advertised_address_is_refused() {
    assert!(
        with_advertise("registry.example.com")
            .advertised_address()
            .is_err()
    );
}

const PLAY_CA: &str = r#"
    ca {
        intermediate_cert = "/etc/play/intermediate.crt"
        intermediate_key = "/etc/play/intermediate.key"
    }
"#;

fn with_play(dns: &str) -> String {
    format!("{SAMPLE}\nplay {{\n{dns}\n{PLAY_CA}\n}}\n")
}

const PLAY_DNS_BODY: &str = r#"
        nameservers = ["ns1.bedrockvc.stream."]
        primary = "ns1.bedrockvc.stream."
        hostmaster = "hostmaster.bedrockvc.stream."
"#;

// No wildcard default: a wildcard bind collides with the host's stub resolver, and the
// operator must name the address on purpose.
#[test]
fn a_play_block_without_dns_bind_fails_to_parse() {
    let source = with_play(&format!("dns {{\n{PLAY_DNS_BODY}\n}}"));

    assert!(RelayConfig::from_hcl(&source).is_err());
}

#[test]
fn secondaries_without_tsig_fail_to_parse() {
    let source = with_play(&format!(
        r#"dns {{
        bind = ["127.0.0.1:53"]
        {PLAY_DNS_BODY}
        secondaries = [{{ transfer_from = ["192.0.2.10"], notify = "192.0.2.10:53" }}]
    }}"#
    ));

    assert!(RelayConfig::from_hcl(&source).is_err());
}

#[test]
fn secondaries_with_tsig_parse_and_take_the_documented_defaults() {
    let source = with_play(&format!(
        r#"dns {{
        bind = ["127.0.0.1:53"]
        {PLAY_DNS_BODY}
        secondaries = [{{ transfer_from = ["192.0.2.10"], notify = "192.0.2.10:53" }}]
        tsig {{
            name = "transfer"
            secret = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY="
        }}
    }}"#
    ));

    let play = RelayConfig::from_hcl(&source)
        .expect("parses")
        .play
        .expect("a play block");

    assert_eq!(play.zone, "play.bedrockvc.stream");
    assert_eq!(play.claims_per_address_per_day, 3);
    assert_eq!(play.claims_per_hour, 200);
    assert_eq!(play.release_after_days, 30);
    assert_eq!(play.dns.ttl, 60);
    assert_eq!(play.dns.notify_delay_secs, 5);
}

fn play_with_dns(body: &str) -> String {
    with_play(&format!("dns {{\n{PLAY_DNS_BODY}\n{body}\n}}"))
}

// A registry that bound nothing would run without DNS behind a healthy-looking process.
#[test]
fn an_empty_dns_bind_list_is_refused() {
    assert!(RelayConfig::from_hcl(&play_with_dns("bind = []")).is_err());
}

#[test]
fn an_empty_nameserver_list_is_refused() {
    let source = with_play(
        r#"dns {
        bind = ["127.0.0.1:53"]
        nameservers = []
        primary = "ns1.bedrockvc.stream."
        hostmaster = "hostmaster.bedrockvc.stream."
    }"#,
    );

    assert!(RelayConfig::from_hcl(&source).is_err());
}

#[test]
fn a_tsig_secret_shorter_than_32_bytes_is_refused() {
    let source = play_with_dns(
        r#"bind = ["127.0.0.1:53"]
        tsig {
            name = "transfer"
            secret = "c2VjcmV0"
        }"#,
    );

    assert!(RelayConfig::from_hcl(&source).is_err());
}

// An operator who upgrades without changing the config gets a startup error, not a
// registry that issues nothing.
#[test]
fn a_step_ca_play_block_fails_to_parse() {
    let valid = play_with_dns(r#"bind = ["127.0.0.1:53"]"#);
    assert!(RelayConfig::from_hcl(&valid).is_ok());

    let old_block = r#"
    ca {
        url = "https://ca.play.bedrockvc.stream:9000"
        connect = "127.0.0.1:9000"
        provisioner = "registry"
        provisioner_kid = "kid"
        provisioner_key = "key"
        root = "/etc/play/root.pem"
    }
"#;
    let old = valid.replace(PLAY_CA, old_block);

    assert_ne!(old, valid);
    assert!(RelayConfig::from_hcl(&old).is_err());
}

// The play roots and the play CA's name constraints are fixed to one zone, so a
// registry that hands out names elsewhere would fail every issuance with no clear cause.
#[test]
fn a_play_zone_other_than_the_fixed_one_is_refused() {
    let valid = play_with_dns(r#"bind = ["127.0.0.1:53"]"#);

    let other_zone = valid.replace("play {\n", "play {\nzone = \"play.example.net\"\n");

    assert_ne!(other_zone, valid);
    assert!(RelayConfig::from_hcl(&other_zone).is_err());
}

// A stray `{:?}` must not write the TSIG secret into a log.
#[test]
fn the_debug_form_of_the_play_config_redacts_the_tsig_secret() {
    let source = play_with_dns(
        r#"bind = ["127.0.0.1:53"]
        tsig {
            name = "transfer"
            secret = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY="
        }"#,
    );
    let config = RelayConfig::from_hcl(&source).expect("parses");

    let debug = format!("{:?}", config.play.expect("a play block"));

    assert!(!debug.contains("MDEyMzQ1"));
}

fn rate_limit(body: &str) -> Result<RelayConfig, bvc_relay_service::config::ConfigError> {
    RelayConfig::from_hcl(&play_with_dns(&format!(
        "bind = [\"127.0.0.1:53\"]\nrate_limit {{\n{body}\n}}"
    )))
}

// An absent block is a limiter that is on, not one that is off.
#[test]
fn an_absent_rate_limit_block_takes_the_documented_defaults() {
    let play = RelayConfig::from_hcl(&play_with_dns(r#"bind = ["127.0.0.1:53"]"#))
        .expect("parses")
        .play
        .expect("a play block");
    let limit = play.dns.rate_limit;

    assert!(limit.enabled);
    assert_eq!(limit.responses_per_second, 20);
    assert_eq!(limit.nxdomains_per_second, 10);
    assert_eq!(limit.errors_per_second, 5);
    assert_eq!(limit.all_per_second, 100);
    assert_eq!(limit.slip, 2);
    assert_eq!(limit.ipv4_prefix_bits, 24);
    assert_eq!(limit.ipv6_prefix_bits, 56);
}

// The default is true, so an explicit false must not be read as "not given".
#[test]
fn enabled_false_survives_parsing() {
    let play = rate_limit("enabled = false").expect("parses").play.expect("a play block");

    assert!(!play.dns.rate_limit.enabled);
}

#[test]
fn an_ipv4_prefix_over_32_is_refused() {
    assert!(rate_limit("ipv4_prefix_bits = 33").is_err());
}

#[test]
fn an_ipv6_prefix_over_128_is_refused() {
    assert!(rate_limit("ipv6_prefix_bits = 129").is_err());
}

#[test]
fn a_zero_prefix_is_refused() {
    assert!(rate_limit("ipv4_prefix_bits = 0").is_err());
    assert!(rate_limit("ipv6_prefix_bits = 0").is_err());
}

#[test]
fn a_zero_rate_on_an_enabled_limiter_is_refused() {
    assert!(rate_limit("errors_per_second = 0").is_err());
    assert!(rate_limit("enabled = false\nerrors_per_second = 0").is_ok());
}

fn tcp_limits(body: &str) -> Result<RelayConfig, bvc_relay_service::config::ConfigError> {
    RelayConfig::from_hcl(&play_with_dns(&format!(
        "bind = [\"127.0.0.1:53\"]\ntcp {{\n{body}\n}}"
    )))
}

#[test]
fn a_zero_tcp_cap_is_refused() {
    assert!(tcp_limits("max_connections = 0").is_err());
    assert!(tcp_limits("max_connections_per_source = 0").is_err());
}

#[test]
fn a_per_source_tcp_cap_above_the_total_is_refused() {
    assert!(tcp_limits("max_connections = 4\nmax_connections_per_source = 5").is_err());
    assert!(tcp_limits("max_connections = 4\nmax_connections_per_source = 4").is_ok());
}

#[test]
fn a_config_without_a_play_block_has_no_play_plane() {
    assert!(RelayConfig::from_hcl(SAMPLE).expect("parses").play.is_none());
}
