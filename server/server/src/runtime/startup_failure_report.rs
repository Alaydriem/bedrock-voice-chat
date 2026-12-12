use crate::services::HostKind;
use crate::services::acme::AcmeError;

const HEADLINE: &str = "Bedrock Voice Chat did not start.";
const EMBEDDED_PREFIX: &str = "embedded-config.";

/// The message an operator reads when the server cannot start.
///
/// One problem, the settings to change, and one fix. Setting paths carry the prefix of
/// the host's own configuration file, so the standalone server and the mods name the
/// same key the way each operator sees it.
pub struct StartupFailureReport;

impl StartupFailureReport {
    pub fn render(error: &anyhow::Error, host: HostKind) -> String {
        let Some(acme) = error
            .chain()
            .find_map(|cause| cause.downcast_ref::<AcmeError>())
        else {
            return format!("{HEADLINE}\nProblem: {error:#}");
        };

        let advice = acme.advice();
        let prefix = Self::prefix(host);
        let mut lines = vec![HEADLINE.to_string(), format!("Problem: {acme}")];
        let paths: Vec<String> = advice
            .settings
            .iter()
            .map(|setting| format!("{prefix}server.{setting}"))
            .collect();
        match paths.len() {
            0 => {}
            1 => lines.push(format!("Setting: {}", paths[0])),
            _ => lines.push(format!("Settings: {}", paths.join(", "))),
        }
        lines.push(format!("Fix:     {}", advice.fix));
        lines.join("\n")
    }

    fn prefix(host: HostKind) -> &'static str {
        match host {
            HostKind::Paper | HostKind::Fabric | HostKind::PowerNukkitX => EMBEDDED_PREFIX,
            HostKind::Standalone | HostKind::Docker | HostKind::Unknown => "",
        }
    }
}
