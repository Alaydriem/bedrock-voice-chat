mod commands;
mod global_allocator;
mod identity;

#[cfg_attr(
    all(feature = "dial9", target_os = "linux"),
    dial9::main(config = dial9::recorder_from_env)
)]
#[cfg_attr(not(all(feature = "dial9", target_os = "linux")), tokio::main)]
async fn main() {
    commands::Cli::run().await;
}
