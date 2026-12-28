fn main() {
    // Tests that must open a wildcard address are ignored in a local Windows run, which
    // would raise a firewall prompt for each newly built test program. CI runs them.
    println!("cargo::rustc-check-cfg=cfg(ci_build)");
    println!("cargo:rerun-if-env-changed=CI");
    if matches!(std::env::var("CI").as_deref(), Ok("true" | "1")) {
        println!("cargo:rustc-cfg=ci_build");
    }
}
