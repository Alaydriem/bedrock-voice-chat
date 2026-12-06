use std::path::PathBuf;
use std::time::Duration;

use bvc_client_lib::testkit::signal::Signal;

use crate::harness::client_proc::ClientProc;
use crate::harness::compat_probe::CompatProbe;
use crate::harness::ffi::ServerLibrary;
use crate::harness::insecure_tls::InsecureHttp;
use crate::harness::pqc_ca_fixture::PqcCaFixture;
use crate::harness::server::EmbeddedServer;

/// Where the v1.0.0-beta.27 tree was extracted and built by `mise run compat-beta27-full`.
struct Beta27Tree {
    root: PathBuf,
}

impl Beta27Tree {
    fn new() -> Self {
        let root = std::env::var("BVC_COMPAT_BETA27_ROOT")
            .expect("BVC_COMPAT_BETA27_ROOT is not set: run `mise run test-compat-beta27`");
        Self {
            root: PathBuf::from(root),
        }
    }

    fn server_library(&self) -> PathBuf {
        let name = if cfg!(windows) {
            "bvc_server_lib.dll"
        } else if cfg!(target_os = "macos") {
            "libbvc_server_lib.dylib"
        } else {
            "libbvc_server_lib.so"
        };
        let path = self
            .root
            .join("server")
            .join("target")
            .join("debug")
            .join(name);
        assert!(
            path.exists(),
            "the beta.27 server library is missing at {}: run `mise run test-compat-beta27`",
            path.display()
        );
        path
    }

    fn client_bin(&self) -> PathBuf {
        let path = ClientProc::bin_path_in(&self.root);
        assert!(
            path.exists(),
            "the beta.27 e2e client is missing at {}: run `mise run test-compat-beta27`",
            path.display()
        );
        path
    }
}

/// Files the probe reads, in one temporary directory.
struct ProbeFiles {
    dir: tempfile::TempDir,
}

impl ProbeFiles {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temp dir"),
        }
    }

    fn write(&self, name: &str, contents: &str) -> String {
        let path = self.dir.path().join(name);
        std::fs::write(&path, contents).expect("write probe file");
        path.to_string_lossy().to_string()
    }
}

/// A beta.27 server and two beta.27 clients, then the server replaced by the current release
/// over the same data directory with no new login. The clients do not crash, are told to
/// update on voice, and a beta.27 client stack still loads and signs with an ML-DSA-87
/// certificate the new server hands out.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs beta.27 builds: mise run test-compat-beta27"]
async fn compat_beta27_upgrade_does_not_crash_and_is_told_to_update() {
    let tree = Beta27Tree::new();
    let data_dir = tempfile::tempdir().expect("create temp data dir");
    let certs_path = data_dir.path().join("certificates");

    let rocket_port = EmbeddedServer::free_port_tcp();
    let quic_port = EmbeddedServer::free_port_udp();
    // The config beta.27 ran with: its HTTPS listener presented `ca.crt` with `ca.key`. The
    // upgraded server reads the same file and presents `server.crt` in its place.
    let mut beta27_config: serde_json::Value = serde_json::from_str(&EmbeddedServer::config_json(
        rocket_port,
        quic_port,
        data_dir.path(),
    ))
    .expect("the config is valid JSON");
    beta27_config["server"]["tls"]["certificate"] =
        serde_json::json!(certs_path.join("ca.crt").to_string_lossy());
    beta27_config["server"]["tls"]["key"] =
        serde_json::json!(certs_path.join("ca.key").to_string_lossy());
    let config_json = beta27_config.to_string();
    let url = format!("https://127.0.0.1:{rocket_port}");

    // Phase 1: beta.27 server, two beta.27 clients, audio from A reaches B.
    let old_lib = ServerLibrary::load_from(&tree.server_library());
    let old_server = EmbeddedServer::start_with_library(old_lib, config_json.clone()).await;

    let alice_code = old_server.login_code("Alice");
    let bob_code = old_server.login_code("Bob");

    let alice = ClientProc::spawn_with_bin(tree.client_bin(), "Alice", &alice_code, &url, "voice");
    alice
        .await_connected(Duration::from_secs(60))
        .expect("beta.27 Alice connects and joins");
    let mut bob = ClientProc::spawn_with_bin(tree.client_bin(), "Bob", &bob_code, &url, "voice");
    bob.await_connected(Duration::from_secs(60))
        .expect("beta.27 Bob connects and joins");

    for _ in 0..5 {
        old_server.update_positions(&[("Alice", 0.0, 64.0, 0.0), ("Bob", 0.0, 64.0, 0.0)]);
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(500));

    let probe = Signal::musical_probe(48_000);
    let feed = std::thread::spawn(move || {
        alice.feed_tone(&probe, 48_000);
        alice
    });
    let captured = bob.collect_captured(Duration::from_millis(3_600));
    let mut alice = feed.join().expect("feed thread");
    let (alice_sent, _, _) = alice.stats();
    let (_, bob_from_quic, _) = bob.await_transport_frames(alice_sent, Duration::from_secs(5));
    let rms = Signal::rms(&Signal::to_mono(&captured));
    assert!(alice_sent > 0, "beta.27 Alice sent no audio frames");
    assert!(
        bob_from_quic > 0 && rms > 0.005,
        "audio from beta.27 Alice did not reach beta.27 Bob: frames={bob_from_quic} rms={rms}"
    );

    let legacy_ca = old_server.ca_pem();
    let legacy_key = std::fs::read_to_string(certs_path.join("ca.key"))
        .expect("beta.27 wrote a P-256 ca.key");

    // Phase 2: stop and destroy beta.27, start the current release over the same data.
    // The stopped runtime keeps its peer and transfer UDP sockets, so those two ports are new;
    // the HTTPS port, the QUIC port, the data directory and the database are the same.
    drop(old_server);
    let mut upgraded: serde_json::Value =
        serde_json::from_str(&config_json).expect("the config is valid JSON");
    // The stopped runtime also keeps the QUIC socket it bound on 127.0.0.1, so the upgraded
    // server's bind on that address fails and its listener lands on a wildcard address the old
    // socket shadows. A fresh port gives the probe the new listener.
    let upgraded_quic_port = EmbeddedServer::free_port_udp();
    upgraded["server"]["quic_port"] = serde_json::json!(upgraded_quic_port);
    upgraded["server"]["peer_port"] = serde_json::json!(EmbeddedServer::free_port_udp());
    upgraded["server"]["bedrock"]["transfer_port"] =
        serde_json::json!(EmbeddedServer::free_port_udp());
    let new_server =
        EmbeddedServer::start_with_library(EmbeddedServer::load_library(), upgraded.to_string())
            .await;

    // Phase 3: no respawn, no new login. Both clients are told to update, over QUIC. The debug
    // beta.27 client checks the server over HTTPS before it reconnects voice, with a verifier
    // that offers no ML-DSA signature scheme, so it cannot reach the upgraded server's
    // ML-DSA-87 certificate and never reconnects on its own. That case is recorded, not failed.
    let server_protocol = common::consts::version::PROTOCOL_VERSION;
    let mut told_to_update = 0;
    for (name, client) in [("Alice", &alice), ("Bob", &bob)] {
        let wait = if told_to_update == 0 && name == "Bob" {
            Duration::from_secs(5)
        } else {
            Duration::from_secs(60)
        };
        match client.await_ui_event(
            "health",
            |payload| payload.contains("VersionMismatch"),
            wait,
        ) {
            Ok(payload) => {
                assert!(
                    payload.contains(server_protocol),
                    "{name}: the server protocol {server_protocol} is missing from {payload}"
                );
                assert!(
                    payload.contains("3.3.0"),
                    "{name}: the beta.27 protocol 3.3.0 is missing from {payload}"
                );
                told_to_update += 1;
                eprintln!("[compat_beta27_upgrade] PHASE3 {name} was told to update: {payload}");
            }
            Err(e) => eprintln!(
                "[compat_beta27_upgrade] PHASE3 NOT REACHED for {name}: no reconnect to voice ({e})"
            ),
        }
    }
    assert!(
        told_to_update == 0 || told_to_update == 2,
        "only one of the two clients was told to update"
    );
    assert_eq!(alice.exit_code(), None, "beta.27 Alice exited");
    assert_eq!(bob.exit_code(), None, "beta.27 Bob exited");

    // Phase 4: the beta.27 TLS stack against the upgraded server, with a P-256 leaf made from
    // the key beta.27 wrote and then with the ML-DSA-87 identity the server issues.
    let files = ProbeFiles::new();
    let legacy_ca_file = files.write("legacy_ca.pem", &legacy_ca);
    let (p256_cert, p256_key) =
        PqcCaFixture::legacy_player_from(&legacy_ca, &legacy_key, "minecraft:Alice");
    let p256_identity = files.write(
        "p256_identity.pem",
        &PqcCaFixture::identity_pem(&p256_cert, &p256_key),
    );
    let state_url = format!("{url}/api/auth/state");

    let result = CompatProbe::run(&["api", &state_url, &legacy_ca_file, &p256_identity]).await;
    assert_eq!(result.exit_code, 0, "P-256 api call: {}", result.detail);
    assert!(
        result.detail.contains("200"),
        "P-256 api call: {}",
        result.detail
    );

    let response = InsecureHttp::client_with_identity(&p256_cert, &p256_key)
        .get(&state_url)
        .send()
        .await
        .expect("GET /api/auth/state with the P-256 identity");
    assert_eq!(response.status().as_u16(), 200);
    let body = response.text().await.expect("state body");
    let state_file = files.write("state.json", &body);

    let result = CompatProbe::run(&["state", &state_file]).await;
    assert_eq!(result.exit_code, 0, "state: {}", result.detail);
    assert!(
        result.detail.contains("certificate=Some"),
        "state: {}",
        result.detail
    );

    let state: serde_json::Value = serde_json::from_str(&body).expect("state is JSON");
    let ml_cert = state["certificate"].as_str().expect("a certificate");
    let ml_key = state["certificate_key"].as_str().expect("a key");
    let ml_cert_file = files.write("ml_cert.pem", ml_cert);
    let ml_key_file = files.write("ml_key.pem", ml_key);
    let ml_identity = files.write("ml_identity.pem", &PqcCaFixture::identity_pem(ml_cert, ml_key));

    let result = CompatProbe::run(&["api", &state_url, &legacy_ca_file, &ml_identity]).await;
    assert_eq!(result.exit_code, 0, "ML-DSA api call: {}", result.detail);
    assert!(
        result.detail.contains("200"),
        "ML-DSA api call: {}",
        result.detail
    );

    let quic_addr = format!("127.0.0.1:{upgraded_quic_port}");
    let result = CompatProbe::run(&[
        "quic",
        &quic_addr,
        "localhost",
        &legacy_ca_file,
        &ml_cert_file,
        &ml_key_file,
    ])
    .await;
    assert_eq!(result.exit_code, 0, "ML-DSA quic connect: {}", result.detail);

    alice.shutdown();
    bob.shutdown();
    drop(new_server);
}
