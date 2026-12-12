use super::Cli;
use bvc_server_lib::BvcServer;
use bvc_server_lib::runtime::StartupFailureReport;
use bvc_server_lib::services::HostKind;

use clap::Parser;
use std::process::exit;

#[derive(Debug, Parser, Clone)]
#[clap(author, version, about, long_about = None)]
pub struct Config {}

impl Config {
    pub async fn run(&self, cfg: &Cli) {
        let mut runtime = match BvcServer::new(cfg.config.clone()) {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("Failed to create server runtime: {}", e);
                exit(1);
            }
        };

        let host = HostKind::from_env();
        runtime.set_host_kind(host);

        if let Err(e) = runtime.start().await {
            eprintln!("{}", StartupFailureReport::render(&e, host));
            exit(1);
        }
    }
}
