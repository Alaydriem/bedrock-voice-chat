mod api_probe;
mod quic_probe;
mod state_probe;

use api_probe::ApiProbe;
use quic_probe::QuicProbe;
use state_probe::StateProbe;

// Prints the one-line result a mode reports. Every mode goes through here so the
// harness reads a single JSON shape.
struct ProbeReport;

impl ProbeReport {
    fn emit(result: anyhow::Result<String>) -> i32 {
        match result {
            Ok(detail) => {
                println!("{}", serde_json::json!({ "ok": true, "detail": detail }));
                0
            }
            Err(e) => {
                println!(
                    "{}",
                    serde_json::json!({ "ok": false, "detail": format!("{e:#}") })
                );
                1
            }
        }
    }
}

#[tokio::main]
async fn main() {
    // beta.27 installs the aws-lc-rs process default first, in run().
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("");
    let rest = args.get(1..).unwrap_or(&[]);

    let code = match mode {
        "api" => ProbeReport::emit(ApiProbe::run(rest).await),
        "quic" => ProbeReport::emit(QuicProbe::run(rest).await),
        "state" => ProbeReport::emit(StateProbe::run(rest)),
        other => ProbeReport::emit(Err(anyhow::anyhow!("unknown mode {other:?}"))),
    };
    std::process::exit(code);
}
