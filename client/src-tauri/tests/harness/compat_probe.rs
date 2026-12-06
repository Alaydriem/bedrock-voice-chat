use std::path::PathBuf;

/// What one probe run reported. `exit_code` is 0 for success, 1 for a handled failure and
/// 101 when the previous release's code panicked.
pub struct CompatProbeResult {
    pub exit_code: i32,
    pub ok: bool,
    pub detail: String,
}

/// The probe built from the v1.0.0-beta.27 tree by `mise run compat-beta27`.
pub struct CompatProbe;

impl CompatProbe {
    pub fn binary() -> PathBuf {
        let root = std::env::var("BVC_COMPAT_BETA27_ROOT")
            .expect("BVC_COMPAT_BETA27_ROOT is not set: run `mise run test-compat-beta27`");
        let name = if cfg!(windows) {
            "bvc-compat-probe.exe"
        } else {
            "bvc-compat-probe"
        };
        let binary = PathBuf::from(root).join("target").join("release").join(name);
        assert!(
            binary.exists(),
            "the beta.27 probe is missing at {}: run `mise run test-compat-beta27`",
            binary.display()
        );
        binary
    }

    pub async fn run(args: &[&str]) -> CompatProbeResult {
        let output = tokio::process::Command::new(Self::binary())
            .args(args)
            .output()
            .await
            .expect("the probe starts");

        let exit_code = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        let parsed = stdout
            .lines()
            .rev()
            .find_map(|line| serde_json::from_str::<serde_json::Value>(line).ok());

        match parsed {
            Some(value) => CompatProbeResult {
                exit_code,
                ok: value["ok"].as_bool().unwrap_or(false),
                detail: value["detail"].as_str().unwrap_or_default().to_string(),
            },
            None => CompatProbeResult {
                exit_code,
                ok: false,
                detail: format!("no probe report. stdout: {stdout} stderr: {stderr}"),
            },
        }
    }
}
