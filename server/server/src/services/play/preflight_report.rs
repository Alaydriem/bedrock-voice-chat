use common::curia;
use common::structs::relay::enroll::PlayPreflightOutcome;

use super::{PlayAddressProblem, PlayHelpLink};

/// Says what a preflight found, in sentences an operator can act on.
pub struct PlayPreflightReport;

impl PlayPreflightReport {
    // The registry saw this server at an address that is not public, and none was declared.
    pub const OBSERVED_NOT_PUBLIC: &'static str = "Play preflight failed: the registry saw this server at a private address. The registry and this server share a private network, or the registry is behind NAT that hides the server's address. Set server.tls.play.address to this server's public IP.";

    // An address the operator declared is not public.
    pub const DECLARED_NOT_PUBLIC: &'static str = "Play preflight failed: the address is not a public IP address. Players on the internet cannot reach it. Remove server.tls.play.address, or set it to this server's public IP.";

    pub const TIMED_OUT: &'static str = "Play preflight failed: the registry could not reach this server at the address and ports below. On a home network, forward the TCP port and the UDP port below on the router to this machine, and allow both in the firewall. If the router's WAN address is in 100.64.0.0/10, the network uses CGNAT and port forwarding cannot work. If the address below is not this server's public IP, set server.tls.play.address to the correct one.";

    pub const REFUSED: &'static str = "Play preflight failed: nothing accepted the connection on the TCP port below. Check that the router forwards that port to this machine and that no other program uses it. If the router's WAN address is in 100.64.0.0/10, the network uses CGNAT and port forwarding cannot work. If the address below is not this server's public IP, set server.tls.play.address to the correct one.";

    pub const CGNAT: &'static str = "Play preflight failed: the address is behind carrier-grade NAT (CGNAT), so port forwarding cannot work. Host the server on a machine with a public IP, or use an entitled name for LAN play.";

    pub const WRONG_SERVICE: &'static str = "Play preflight failed: another service answered on the TCP port below. The router forwards that port to a different machine or program.";

    pub const PASSED: &'static str = "Play preflight passed";

    pub const DEFERRED: &'static str = "Play preflight deferred by the registry";

    /// The sentence for an outcome. `declared` is whether the request named an address.
    pub fn sentence(outcome: &PlayPreflightOutcome, declared: bool) -> &'static str {
        match outcome {
            PlayPreflightOutcome::Reachable { .. } => Self::PASSED,
            PlayPreflightOutcome::AddressNotPublic { .. } => Self::not_public_message(declared),
            PlayPreflightOutcome::AddressCgnat { .. } => Self::CGNAT,
            PlayPreflightOutcome::TimedOut { .. } => Self::TIMED_OUT,
            PlayPreflightOutcome::Refused { .. } => Self::REFUSED,
            PlayPreflightOutcome::WrongService { .. } => Self::WRONG_SERVICE,
            PlayPreflightOutcome::RateLimited { .. } => Self::DEFERRED,
        }
    }

    /// The message for an address the registry refused, by whether the operator declared it.
    pub fn not_public_message(declared: bool) -> &'static str {
        if declared {
            Self::DECLARED_NOT_PUBLIC
        } else {
            Self::OBSERVED_NOT_PUBLIC
        }
    }

    /// `declared` is whether the request named an address.
    pub fn log_outcome(outcome: &PlayPreflightOutcome, quic_port: u16, declared: bool) {
        let sentence = Self::sentence(outcome, declared);
        match outcome {
            PlayPreflightOutcome::Reachable { address, port } => {
                curia::info!(sentence, { "address": address.clone(), "port": *port });
            }
            PlayPreflightOutcome::AddressNotPublic { address }
            | PlayPreflightOutcome::AddressCgnat { address } => {
                curia::error!(sentence, { "address": address.clone() });
            }
            PlayPreflightOutcome::TimedOut { address, port } => {
                curia::error!(sentence, { "address": address.clone(), "tcp_port": *port, "udp_port": quic_port });
            }
            PlayPreflightOutcome::Refused { address, port }
            | PlayPreflightOutcome::WrongService { address, port } => {
                curia::error!(sentence, { "address": address.clone(), "tcp_port": *port });
            }
            PlayPreflightOutcome::RateLimited { retry_after_secs } => {
                curia::info!(sentence, { "retry_in": *retry_after_secs });
            }
        }
    }

    pub const CONFIGURED_NOT_PUBLIC: &'static str = "Play mode cannot start: server.tls.play.address is not a public address. Players on the internet cannot reach it. Remove the setting to use the public address the registry sees, or set it to this server's public IP.";

    pub const CGNAT_ADVISORY: &'static str = "This server's default route is in 100.64.0.0/10. A home network behind carrier-grade NAT (CGNAT) cannot take a port forward, while a hosting platform or VPN in that range can. Play mode continues to the registry's preflight, which decides. If the preflight fails, set server.tls.play.address to this server's public IP.";

    pub fn problem_sentence(problem: &PlayAddressProblem) -> &'static str {
        match problem {
            PlayAddressProblem::ConfiguredNotPublic { .. } => Self::CONFIGURED_NOT_PUBLIC,
            PlayAddressProblem::BehindCgnat { .. } => Self::CGNAT_ADVISORY,
        }
    }

    pub fn problem_help(problem: &PlayAddressProblem) -> &'static str {
        match problem {
            PlayAddressProblem::ConfiguredNotPublic { .. } => PlayHelpLink::ADDRESS_PRIVATE,
            PlayAddressProblem::BehindCgnat { .. } => PlayHelpLink::BEHIND_CGNAT,
        }
    }

    pub fn log_problem(problem: &PlayAddressProblem) {
        let sentence = Self::problem_sentence(problem);
        match problem {
            PlayAddressProblem::ConfiguredNotPublic { address, class } => {
                curia::error!(sentence, { "address": address.to_string(), "class": format!("{class:?}") });
            }
            PlayAddressProblem::BehindCgnat { interface } => {
                curia::warn!(sentence, { "interface": interface.to_string() });
            }
        }
    }
}
