use std::process::Command;

use bvc_client_lib::testkit::E2eAppData;

/// Reads the entry names that test clients of this process have in Windows Credential Manager.
///
/// It looks from outside the client, so it shows what the operating system holds and not what
/// the client believes it stored. Names only: `cmdkey` never prints a secret.
pub struct NativeKeychain;

impl NativeKeychain {
    /// The entries under `gamertag`'s namespace.
    ///
    /// Compare with a list taken before the client starts. Windows gives process ids out again,
    /// so an entry that an old run left behind can be in the same namespace.
    pub fn entries(gamertag: &str) -> Vec<String> {
        let output = Command::new("cmdkey")
            .arg("/list")
            .output()
            .expect("run cmdkey /list");
        assert!(output.status.success(), "cmdkey /list failed: {output:?}");

        let namespace = format!("{}-servers/", E2eAppData::namespace(gamertag));
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| line.contains("target=") && line.contains(&namespace))
            .map(|line| line.trim().to_string())
            .collect()
    }
}
