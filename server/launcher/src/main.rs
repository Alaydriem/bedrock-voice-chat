use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

use bvc_launcher::Launcher;
use bvc_launcher::release::ReleaseSources;

fn main() {
    common::rustls::Tls13Provider::install_default();
    // The directory holding the launcher is the BDS directory, wherever the panel starts it from.
    let root = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let args: Vec<OsString> = env::args_os().skip(1).collect();

    // `prepare [bds-dir]` runs the setup steps only. BDS itself takes no positional argument, so
    // the word cannot collide with an argument a panel passes through.
    if args.first().is_some_and(|arg| arg == "prepare") {
        let root = args.get(1).map(PathBuf::from).unwrap_or(root);
        std::process::exit(Launcher::new(root, Vec::new(), ReleaseSources::default()).prepare());
    }

    std::process::exit(Launcher::new(root, args, ReleaseSources::default()).run());
}
