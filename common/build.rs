fn main() {
    dotenvy::from_path("../.env.local").ok();
    println!("cargo:rerun-if-changed=../.env.local");
    println!("cargo:rerun-if-env-changed=BVC_PSEUDONYM_KEY");
    if let Ok(key) = std::env::var("BVC_PSEUDONYM_KEY") {
        if !key.is_empty() {
            println!("cargo:rustc-env=BVC_PSEUDONYM_KEY_BAKED={key}");
        }
    }
}
