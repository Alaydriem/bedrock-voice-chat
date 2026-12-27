use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bvc_client_lib::testkit::PortPool;
use serde_json::json;

#[cfg(debug_assertions)]
use crate::harness::dev_trust::DevTrust;
use crate::harness::ffi::{SendHandle, ServerLibrary};
use crate::harness::insecure_tls::InsecureHttp;
use crate::harness::reported_position::ReportedPosition;

/// A real BVC server booted in-process for integration tests by loading the
/// server's C FFI cdylib (`bvc_server_lib`) with `libloading` — the same
/// embedding path the Java/BDS mod uses. The loaded `ServerLibrary` and the
/// opaque runtime handle are retained so later tasks can drive the server via
/// `bvc_update_positions`, `bvc_audio_play`, and similar FFI calls.
pub struct EmbeddedServer {
    lib: Arc<ServerLibrary>,
    handle: SendHandle,
    rocket_port: u16,
    quic_port: u16,
    certs_path: PathBuf,
    config_json: String,
    server_thread: Option<JoinHandle<()>>,
}

impl EmbeddedServer {
    /// Reserve a TCP port this server will bind.
    ///
    /// The port is held against other test processes for the lifetime of this
    /// one. Sampling an ephemeral port and releasing it instead — which is what
    /// this used to do — leaves the number unowned until the server binds it, and
    /// the operating system hands a just-released port straight back out.
    pub fn free_port_tcp() -> u16 {
        PortPool::tcp()
    }

    /// Reserve a UDP port this server will bind.
    pub fn free_port_udp() -> u16 {
        PortPool::udp()
    }

    /// Build the JSON config string `bvc_server_create` deserializes into
    /// `ApplicationConfig`. Only the fields an in-process test server needs are
    /// set; everything else falls back to the server's serde defaults. The
    /// Rocket serving cert points at the server certificate chain the server
    /// writes at startup (`server.crt`/`server.key`), which carries a ServerAuth
    /// EKU and a `localhost`/`127.0.0.1` SAN. `ca.crt` is the root certificate,
    /// a trust anchor that cannot answer a handshake.
    pub fn config_json(rocket_port: u16, quic_port: u16, data_dir: &Path) -> String {
        Self::config_json_with_relay(rocket_port, quic_port, data_dir, None)
    }

    /// A server that admits at most `connections` concurrent voice sessions.
    ///
    /// Layered over `config_json` rather than threaded through `config_json_inner`, which
    /// five other constructors already share: capacity is the only key involved, and the
    /// alternative is a parameter every one of them passes zero for.
    pub fn config_json_with_capacity(
        rocket_port: u16,
        quic_port: u16,
        data_dir: &Path,
        connections: u32,
    ) -> String {
        let mut config: serde_json::Value =
            serde_json::from_str(&Self::config_json(rocket_port, quic_port, data_dir))
                .expect("the base config is valid JSON");
        config["voice"] = json!({
            "limits": {
                "connections": connections,
            },
        });
        config.to_string()
    }

    /// Binds the wildcard IPv6 address, which serves IPv4 peers as well because
    /// s2n-quic-platform clears IPV6_V6ONLY on the socket it creates. This is the
    /// production default; the other constructors pin `127.0.0.1`, so without this
    /// the dual-stack bind would go entirely untested.
    pub fn config_json_dual_stack(rocket_port: u16, quic_port: u16, data_dir: &Path) -> String {
        Self::config_json_inner(rocket_port, quic_port, data_dir, None, "::", &[])
    }

    /// Advertises a port other than the bound one, which is how a client is steered
    /// through a middlebox: `/api/config` reports the advertised list and the client
    /// dials that, while the server keeps listening on `quic_port`.
    pub fn config_json_advertising(
        rocket_port: u16,
        quic_port: u16,
        data_dir: &Path,
        advertised_quic_ports: &[u16],
    ) -> String {
        Self::config_json_inner(
            rocket_port,
            quic_port,
            data_dir,
            None,
            "127.0.0.1",
            advertised_quic_ports,
        )
    }

    /// A server whose QUIC is unreachable from the client, however hard it tries.
    ///
    /// Advertising a dead port is not enough on its own: `QuicPortSelection::resolve`
    /// appends the scalar `quic_port` after the advertised list, and on loopback that port
    /// always answers — so a client "blocked" that way reaches QUIC on its second candidate
    /// and a fallback test passes having never fallen back.
    ///
    /// Setting the scalar to zero closes that. Zero is how a server that predates port
    /// advertisement reports "not known", and `resolve` drops it, so the advertised list is
    /// the whole candidate set. The listener still binds — the operating system hands it an
    /// ephemeral port — it is simply one no client is ever told about.
    pub fn config_json_quic_unreachable(
        rocket_port: u16,
        data_dir: &Path,
        blackhole_port: u16,
    ) -> String {
        Self::config_json_inner(
            rocket_port,
            0,
            data_dir,
            None,
            "127.0.0.1",
            &[blackhole_port],
        )
    }

    /// Like `config_json` but lowers the cross-server relay cadence so a peer link
    /// converges within a test window. Discovery is decentralized (in-realm `!bvca`
    /// announce); the relay plane builds unconditionally, so the only knobs are the
    /// announce/orchestration cadence (lowered to 1s here from the 60s/5s production
    /// defaults) and `idle_timeout_secs`, which when set lowers the peer-link idle
    /// teardown window so a drop + reconnect is observable (production is 300s).
    pub fn config_json_with_relay(
        rocket_port: u16,
        quic_port: u16,
        data_dir: &Path,
        idle_timeout_secs: Option<u64>,
    ) -> String {
        Self::config_json_inner(
            rocket_port,
            quic_port,
            data_dir,
            idle_timeout_secs,
            "127.0.0.1",
            &[],
        )
    }

    fn config_json_inner(
        rocket_port: u16,
        quic_port: u16,
        data_dir: &Path,
        idle_timeout_secs: Option<u64>,
        listen: &str,
        advertised_quic_ports: &[u16],
    ) -> String {
        let certs_path = data_dir.join("certificates");
        let db_path = data_dir.join("bvc-test.sqlite3");
        let assets_path = data_dir.join("assets");
        let audio_path = data_dir.join("audio");
        let log_path = data_dir.join("logs");
        std::fs::create_dir_all(&audio_path).expect("create audio storage dir");

        let mut relay = json!({
            "announce_interval_secs": 1,
            "orchestration_interval_secs": 1,
        });
        if let Some(secs) = idle_timeout_secs {
            relay["idle_timeout_secs"] = json!(secs);
        }

        let config = json!({
            "database": {
                "scheme": "sqlite3",
                "database": db_path.to_string_lossy(),
            },
            "log": {
                "level": "warn",
                "path": log_path.to_string_lossy(),
            },
            "audio": {
                "file_path": audio_path.to_string_lossy(),
            },
            "permissions": {
                "defaults": {
                    "audio_upload": true,
                    "audio_delete": true,
                },
            },
            "server": {
                "listen": listen,
                "port": rocket_port,
                "quic_port": quic_port,
                "advertised_quic_ports": advertised_quic_ports,
                "peer_port": Self::free_port_udp(),
                "assets_path": assets_path.to_string_lossy(),
                "tls": {
                    "certificate": certs_path.join("server.crt").to_string_lossy(),
                    "key": certs_path.join("server.key").to_string_lossy(),
                    "certs_path": certs_path.to_string_lossy(),
                    "names": ["localhost"],
                    "ips": ["127.0.0.1"],
                },
                "minecraft": {
                    "access_token": "test-token",
                },
                "features": {
                    "code_login": true,
                    "relay": relay,
                },
                "bedrock": {
                    "transfer_port": Self::free_port_udp(),
                },
            },
        });

        config.to_string()
    }

    /// Load the server cdylib from its default location in the server workspace
    /// target dir, caching the handle for the life of the process. The cdylib
    /// must already be built (`cargo build -p bedrock-voice-chat-server` in
    /// `server/`).
    ///
    /// The cache is load-bearing, not an optimization: `bvc_server_destroy`
    /// bounds its tokio shutdown with a timeout, so runtime threads can briefly
    /// outlive destroy. If the last `Arc<ServerLibrary>` dropped during test
    /// teardown, libloading would `FreeLibrary` the DLL and unmap code those
    /// threads are still executing — an intermittent STATUS_ACCESS_VIOLATION
    /// (0xc0000005). Holding the library in a process-lifetime static keeps the
    /// DLL mapped until process exit, which terminates lingering threads before
    /// the loader unmaps anything — the same load-once-never-unload contract
    /// production embedders (JVM/BDS) follow.
    pub fn load_library() -> Arc<ServerLibrary> {
        static LIBRARY: OnceLock<Arc<ServerLibrary>> = OnceLock::new();
        LIBRARY
            .get_or_init(|| {
                Self::constrain_runtime();
                let path = ServerLibrary::default_lib_path();
                ServerLibrary::load(&path).expect("load server cdylib")
            })
            .clone()
    }

    /// Cap each embedded server's tokio pools for the test process. Production /
    /// the Java mod leave these unset and keep tokio's CPU-scaled defaults; the
    /// suite embeds several servers per process and runs many processes in
    /// parallel, so without this the aggregate thread/handle count faults the
    /// native crypto/QUIC deps. Read by `bvc_server_create` in the cdylib.
    pub(crate) fn constrain_runtime() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            // SAFETY: set exactly once, before any server runtime is created and
            // before any thread reads these vars, from the harness entry point.
            unsafe {
                std::env::set_var("BVC_RUNTIME_WORKER_THREADS", "2");
                std::env::set_var("BVC_RUNTIME_MAX_BLOCKING_THREADS", "16");
            }
        });
    }

    /// Boot the server: create the runtime from the JSON config, spawn the
    /// blocking `bvc_server_start` on a dedicated thread, and poll
    /// `/api/config` until it returns 200 or the boot timeout elapses.
    pub async fn start(
        lib: Arc<ServerLibrary>,
        config_json: &str,
        rocket_port: u16,
        quic_port: u16,
        certs_path: &Path,
    ) -> Self {
        let c_config = CString::new(config_json).expect("config json contains no nul byte");

        let handle = unsafe { (lib.create)(c_config.as_ptr()) };
        if handle.is_null() {
            let err = Self::last_error(&lib);
            panic!("bvc_server_create returned null: {err}");
        }
        let handle = SendHandle(handle);

        let start_lib = lib.clone();
        let start_handle = handle;
        let server_thread = std::thread::Builder::new()
            .name(format!("bvc-embedded-server-{rocket_port}"))
            .spawn(move || {
                let handle = start_handle;
                let rc = unsafe { (start_lib.start)(handle.0) };
                if rc != 0 {
                    eprintln!(
                        "bvc_server_start returned {rc}: {}",
                        Self::last_error(&start_lib)
                    );
                }
            })
            .expect("spawn embedded server thread");

        let server = Self {
            lib,
            handle,
            rocket_port,
            quic_port,
            certs_path: certs_path.to_path_buf(),
            config_json: config_json.to_string(),
            server_thread: Some(server_thread),
        };

        server.await_ready().await;
        #[cfg(debug_assertions)]
        DevTrust::register(&server.ca_pem());
        server
    }

    /// Boot a server from `lib` and a config JSON built for it. The ports and the certificate
    /// directory are read back out of the config, so a caller holding only the JSON, such as a
    /// scenario that swaps one release's library for another over the same data directory, does
    /// not carry them separately.
    pub async fn start_with_library(lib: Arc<ServerLibrary>, config_json: String) -> Self {
        let config: serde_json::Value =
            serde_json::from_str(&config_json).expect("the config is valid JSON");
        let rocket_port = config["server"]["port"]
            .as_u64()
            .expect("the config names an HTTPS port") as u16;
        let quic_port = config["server"]["quic_port"]
            .as_u64()
            .expect("the config names a QUIC port") as u16;
        let certs_path = PathBuf::from(
            config["server"]["tls"]["certs_path"]
                .as_str()
                .expect("the config names a certificates directory"),
        );
        Self::start(lib, &config_json, rocket_port, quic_port, &certs_path).await
    }

    /// Stop this server and boot another from the same config: the same data directory,
    /// database and HTTPS port. Everything the first one stored in the database is still
    /// there.
    ///
    /// The QUIC, peer and transfer listeners take new UDP ports. The stopped server's
    /// runtime threads outlive `bvc_server_destroy` and keep those sockets, so rebinding
    /// them fails: a loopback listen has no fallback address. A client reads the new QUIC
    /// port from `/api/config`.
    pub async fn restart(self) -> EmbeddedServer {
        let lib = self.lib.clone();
        let rocket_port = self.rocket_port;
        let quic_port = Self::free_port_udp();
        let certs_path = self.certs_path.clone();
        let mut config: serde_json::Value =
            serde_json::from_str(&self.config_json).expect("the config is valid JSON");
        config["server"]["quic_port"] = json!(quic_port);
        config["server"]["peer_port"] = json!(Self::free_port_udp());
        config["server"]["bedrock"]["transfer_port"] = json!(Self::free_port_udp());
        let config_json = config.to_string();
        drop(self);
        Self::start(lib, &config_json, rocket_port, quic_port, &certs_path).await
    }

    /// The SQLite file this server stores its data in.
    pub fn database_path(&self) -> PathBuf {
        let config: serde_json::Value =
            serde_json::from_str(&self.config_json).expect("the config is valid JSON");
        PathBuf::from(
            config["database"]["database"]
                .as_str()
                .expect("the config names a database file"),
        )
    }

    pub fn rocket_port(&self) -> u16 {
        self.rocket_port
    }

    pub fn quic_port(&self) -> u16 {
        self.quic_port
    }

    /// The loaded library, for tasks that drive the server via further FFI calls.
    pub fn library(&self) -> Arc<ServerLibrary> {
        self.lib.clone()
    }

    /// The opaque runtime handle, for further FFI calls against this server.
    pub fn handle(&self) -> SendHandle {
        self.handle
    }

    /// Provision a Minecraft player (idempotent create) and mint a fresh
    /// single-use login code via `bvc_provision_login_code`, so a client can
    /// later redeem it through the real `code_login` flow. The returned
    /// CString is copied into an owned `String` and freed via `bvc_free_string`.
    pub fn login_code(&self, gamertag: &str) -> String {
        let c_gamertag = CString::new(gamertag).expect("gamertag contains no nul byte");
        let c_game = CString::new("minecraft").expect("game contains no nul byte");

        let ptr = unsafe {
            (self.lib.provision_login_code)(
                self.handle.0,
                c_gamertag.as_ptr(),
                c_game.as_ptr(),
                300,
            )
        };

        if ptr.is_null() {
            let err = Self::last_error(&self.lib);
            panic!("bvc_provision_login_code returned null: {err}");
        }

        let code = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();

        unsafe { (self.lib.free_string)(ptr) };

        code
    }

    /// Returns the `bvc_admin` code, with the library's last error when the code is -1.
    pub fn admin(&self, request_json: &str) -> (i32, Option<String>) {
        let c_request = CString::new(request_json).expect("request contains no nul byte");
        let code = unsafe { (self.lib.admin)(self.handle.0, c_request.as_ptr()) };
        let error = (code == -1).then(|| Self::last_error(&self.lib));
        (code, error)
    }

    /// Mint a single-use WebSocket ticket for a gamertag.
    ///
    /// Provisioned rather than fetched: the HTTP route trades an mTLS identity for a ticket
    /// so reaching it from here would mean reimplementing it to watch a feed. Same seam `login_code` uses, and the ticket itself is no
    /// different from an HTTP-issued one.
    pub fn websocket_ticket(&self, gamertag: &str) -> String {
        let c_gamertag = CString::new(gamertag).expect("gamertag contains no nul byte");
        let c_game = CString::new("minecraft").expect("game contains no nul byte");

        let ptr = unsafe {
            (self.lib.provision_websocket_ticket)(
                self.handle.0,
                c_gamertag.as_ptr(),
                c_game.as_ptr(),
            )
        };

        if ptr.is_null() {
            let err = Self::last_error(&self.lib);
            panic!("bvc_provision_websocket_ticket returned null: {err}");
        }

        let ticket = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();

        unsafe { (self.lib.free_string)(ptr) };

        ticket
    }

    /// Read snapshots from `/api/websocket/positions` for one observer.
    ///
    /// Returns once `wanted` snapshots carrying at least one entry have arrived, or the
    /// deadline passes — whichever comes first. Empty frames are counted but not returned:
    /// an observer the world does not know about yet produces them normally, and a test
    /// waiting on positions wants the ones that say something.
    pub async fn position_snapshots(
        &self,
        gamertag: &str,
        wanted: usize,
        timeout: Duration,
    ) -> Vec<common::structs::position::PositionSnapshot> {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::http::HeaderValue;

        let ticket = self.websocket_ticket(gamertag);
        let url = format!(
            "wss://127.0.0.1:{}/api/websocket/positions",
            self.rocket_port
        );

        let mut request = url.into_client_request().expect("build ws request");
        // The credential travels as a subprotocol rather than a header or a query parameter,
        // because a browser can offer subprotocols and cannot set headers — and a ticket in
        // a URL lands in every access log between here and the server.
        request.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            HeaderValue::from_str(&format!("ticket.{ticket}, bvc.positions.v1"))
                .expect("ticket is header-safe"),
        );

        let connector = tokio_tungstenite::Connector::Rustls(Arc::new(
            crate::harness::insecure_tls::trust_anything(),
        ));
        let (mut socket, _) =
            tokio_tungstenite::connect_async_tls_with_config(request, None, false, Some(connector))
                .await
                .expect("connect position feed");

        let mut out = Vec::new();
        let deadline = Instant::now() + timeout;
        while out.len() < wanted && Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(Some(Ok(message))) = tokio::time::timeout(remaining, socket.next()).await else {
                break;
            };
            if let tokio_tungstenite::tungstenite::Message::Text(body) = message {
                if let Ok(snapshot) =
                    serde_json::from_str::<common::structs::position::PositionSnapshot>(&body)
                {
                    if !snapshot.positions.is_empty() {
                        out.push(snapshot);
                    }
                }
            }
        }
        out
    }

    /// Drive player positions into the server's QUIC fan-out via the
    /// `bvc_update_positions` FFI.  Each entry is `(name, x, y, z)`.  The game
    /// is always `"minecraft"` and non-position fields are defaulted (overworld
    /// dimension, no deafen/spectator, zero orientation).
    ///
    /// The `name` is the bare gamertag (e.g. `"Alice"`, not `"minecraft:Alice"`), because
    /// this is the payload a game mod sends. The server composes the canonical identity from
    /// it and the game before caching, so a bare name here is correct and a prefixed one
    /// would produce `minecraft:minecraft:Alice`.
    pub fn update_positions(&self, players: &[(&str, f32, f32, f32)]) {
        let player_jsons: Vec<serde_json::Value> = players
            .iter()
            .map(|(name, x, y, z)| {
                json!({
                    "name": name,
                    "coordinates": { "x": x, "y": y, "z": z },
                    "orientation": { "x": 0.0, "y": 0.0 },
                    "dimension": "overworld",
                    "deafen": false,
                    "spectator": false
                })
            })
            .collect();

        let payload = json!({
            "game": "minecraft",
            "players": player_jsons,
        });

        let json_str = payload.to_string();
        let c_json = CString::new(json_str).expect("position json contains no nul byte");

        let rc = unsafe { (self.lib.update_positions)(self.handle.0, c_json.as_ptr()) };
        if rc != 0 {
            let err = Self::last_error(&self.lib);
            panic!("bvc_update_positions returned {rc}: {err}");
        }
    }

    /// Drive positions through `bvc_update_positions` with the identity fields a
    /// Floodgate-aware Java mod sends. The shape is otherwise `update_positions`'s.
    pub fn update_reported_positions(&self, players: &[ReportedPosition]) {
        let player_jsons: Vec<serde_json::Value> = players
            .iter()
            .map(|p| {
                let mut player = json!({
                    "name": p.name,
                    "coordinates": { "x": p.x, "y": p.y, "z": p.z },
                    "orientation": { "x": 0.0, "y": 0.0 },
                    "dimension": "overworld",
                    "deafen": false,
                    "spectator": false
                });
                if let Some(alt) = &p.alternative_identity {
                    player["alternative_identity"] = json!(alt);
                }
                if let Some(uuid) = &p.player_uuid {
                    player["player_uuid"] = json!(uuid);
                }
                player
            })
            .collect();

        let payload = json!({ "game": "minecraft", "players": player_jsons });
        let c_json = CString::new(payload.to_string()).expect("position json contains no nul byte");

        let rc = unsafe { (self.lib.update_positions)(self.handle.0, c_json.as_ptr()) };
        if rc != 0 {
            let err = Self::last_error(&self.lib);
            panic!("bvc_update_positions returned {rc}: {err}");
        }
    }

    /// Whether the server holds a record for `gamertag`, without creating one.
    ///
    /// `login_code` provisions the record it codes for, so it cannot tell whether the game
    /// server's roster registered a player. `bvc_admin` revoke only looks the player up:
    /// `1` (nothing to revoke) means the record exists, `2` means it does not.
    pub fn player_exists(&self, gamertag: &str) -> bool {
        let request = json!({ "gamertag": gamertag, "game": "minecraft", "action": "revoke" });
        match self.admin(&request.to_string()) {
            (0 | 1, _) => true,
            (2, _) => false,
            (code, err) => panic!("bvc_admin revoke returned {code}: {err:?}"),
        }
    }

    /// Polls `player_exists` until it holds or `timeout` passes. FFI registration runs in a
    /// background task, so a record appears shortly after the positions that create it.
    pub fn await_player_exists(&self, gamertag: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.player_exists(gamertag) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The generated root CA in PEM form, for clients that pin the server root.
    pub fn ca_pem(&self) -> String {
        let path = self.certs_path.join("ca.crt");
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(pem) = std::fs::read_to_string(&path) {
                return pem;
            }
            if Instant::now() >= deadline {
                panic!("ca.crt never appeared at {}", path.display());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Trigger HTTP-driven jukebox playback at a world position, exactly as the
    /// BDS mod does (`POST /api/audio/event` with `Authorization: Bearer`). The JSON
    /// shape matches the mod's AudioPlayRequest: `game` is the serde(tag="game")
    /// GameAudioContext enum, nested. Returns (event_id, duration_ms).
    pub async fn jukebox_play(&self, audio_file_id: &str, x: f32, y: f32, z: f32) -> (String, u32) {
        let url = format!("https://127.0.0.1:{}/api/audio/event", self.rocket_port);
        let body = serde_json::json!({
            "audio_file_id": audio_file_id,
            "game": {
                "game": "minecraft",
                "coordinates": { "x": x, "y": y, "z": z },
                "dimension": "overworld",
                "world_uuid": "00000000-0000-0000-0000-000000000000",
            },
        });
        let client = InsecureHttp::client();
        let resp = client
            .post(&url)
            .header("Authorization", "Bearer test-token")
            .json(&body)
            .send()
            .await
            .expect("POST /api/audio/event");
        assert!(
            resp.status().is_success(),
            "jukebox play failed: {}",
            resp.status()
        );
        let v: serde_json::Value = resp.json().await.expect("parse AudioEventResponse");
        let event_id = v["event_id"].as_str().expect("event_id").to_string();
        let duration_ms = v["duration_ms"].as_u64().unwrap_or(0) as u32;
        (event_id, duration_ms)
    }

    /// Eject/stop an active jukebox playback (`DELETE /api/audio/event/{id}`).
    pub async fn jukebox_stop(&self, event_id: &str) {
        let url = format!(
            "https://127.0.0.1:{}/api/audio/event/{}",
            self.rocket_port, event_id
        );
        let client = InsecureHttp::client();
        let resp = client
            .delete(&url)
            .header("Authorization", "Bearer test-token")
            .send()
            .await
            .expect("DELETE /api/audio/event");
        assert!(
            resp.status().is_success(),
            "jukebox stop failed: {}",
            resp.status()
        );
    }

    /// Submit a `JoinGroup` over the real HTTP control plane, exactly as a mod does when a
    /// player taps a group or runs the join command. Returns the HTTP status.
    pub async fn post_control_join(&self, gamertag: &str, channel: &str) -> u16 {
        let url = format!("https://127.0.0.1:{}/api/control", self.rocket_port);
        let body = serde_json::json!({
            "id": gamertag,
            "action": { "JoinGroup": { "channel": channel } },
        });
        InsecureHttp::client()
            .post(&url)
            .header("Authorization", "Bearer test-token")
            .json(&body)
            .send()
            .await
            .expect("POST /api/control")
            .status()
            .as_u16()
    }

    /// Submit a self-action over the real HTTP control plane (`POST /api/control`),
    /// exactly as a mod does — actor attributed by `gamertag`, gated by the MC token.
    /// Drives `SetMuted` so the harness can assert the actor's client applied it.
    pub async fn post_control_setmuted(&self, gamertag: &str, muted: bool) {
        let url = format!("https://127.0.0.1:{}/api/control", self.rocket_port);
        let body = serde_json::json!({
            "id": gamertag,
            "action": { "SetMuted": muted },
        });
        let client = InsecureHttp::client();
        let resp = client
            .post(&url)
            .header("Authorization", "Bearer test-token")
            .json(&body)
            .send()
            .await
            .expect("POST /api/control");
        assert!(
            resp.status().is_success(),
            "control setmuted failed: {}",
            resp.status()
        );
    }

    /// Submit a per-player volume preference over the control plane
    /// (`POST /api/control` with a `SetVolume` action), actor attributed by `gamertag`.
    pub async fn post_control_setvolume(&self, gamertag: &str, target: &str, volume: f32) {
        let url = format!("https://127.0.0.1:{}/api/control", self.rocket_port);
        let body = serde_json::json!({
            "id": gamertag,
            "action": { "SetVolume": { "target": target, "volume": volume } },
        });
        let client = InsecureHttp::client();
        let resp = client
            .post(&url)
            .header("Authorization", "Bearer test-token")
            .json(&body)
            .send()
            .await
            .expect("POST /api/control");
        assert!(
            resp.status().is_success(),
            "control setvolume failed: {}",
            resp.status()
        );
    }

    /// Read a player's cached self-state (`GET /api/state?id=`). `None` until the
    /// client's QueryState reporter has seeded the cache.
    pub async fn get_state(&self, gamertag: &str) -> Option<serde_json::Value> {
        let url = format!(
            "https://127.0.0.1:{}/api/state?id={}",
            self.rocket_port, gamertag
        );
        let client = InsecureHttp::client();
        let resp = client
            .get(&url)
            .header("Authorization", "Bearer test-token")
            .send()
            .await
            .expect("GET /api/state");
        assert!(
            resp.status().is_success(),
            "get state failed: {}",
            resp.status()
        );
        let text = resp.text().await.unwrap_or_default();
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(serde_json::Value::Null) | Err(_) => None,
            Ok(v) => Some(v),
        }
    }

    /// Poll `/api/state` until `pred` passes or `timeout` elapses; returns the
    /// matching state, or `None` on timeout.
    pub async fn await_state<F>(
        &self,
        gamertag: &str,
        pred: F,
        timeout: std::time::Duration,
    ) -> Option<serde_json::Value>
    where
        F: Fn(&serde_json::Value) -> bool,
    {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(state) = self.get_state(gamertag).await {
                if pred(&state) {
                    return Some(state);
                }
            }
            if std::time::Instant::now() >= deadline {
                return None;
            }
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
    }

    /// Read the owner's cached per-player preferences scoped to `targets`
    /// (`GET /api/preferences?owner=&targets=`, comma-separated targets).
    ///
    /// Parameters go through `query` rather than into a formatted string so they are
    /// percent-encoded, which the BDS mod does with `encodeURIComponent` on the same request. An
    /// interpolated `#` ends the query as a fragment delimiter and an interpolated space breaks the
    /// URL outright, so a raw format silently drops targets the product sends correctly.
    pub async fn get_preferences(&self, owner: &str, targets: &str) -> Vec<serde_json::Value> {
        let url = format!("https://127.0.0.1:{}/api/preferences", self.rocket_port);
        let client = InsecureHttp::client();
        let resp = client
            .get(&url)
            .query(&[("owner", owner), ("targets", targets)])
            .header("Authorization", "Bearer test-token")
            .send()
            .await
            .expect("GET /api/preferences");
        assert!(
            resp.status().is_success(),
            "get preferences failed: {}",
            resp.status()
        );
        resp.json::<Vec<serde_json::Value>>()
            .await
            .unwrap_or_default()
    }

    /// Poll `/api/preferences` until the owner's preference for `target` passes
    /// `pred` or `timeout` elapses; returns the matching preference.
    pub async fn await_preference<F>(
        &self,
        owner: &str,
        target: &str,
        pred: F,
        timeout: std::time::Duration,
    ) -> Option<serde_json::Value>
    where
        F: Fn(&serde_json::Value) -> bool,
    {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(pref) = self
                .get_preferences(owner, target)
                .await
                .into_iter()
                .find(|p| p["target"] == serde_json::Value::String(target.to_string()))
            {
                if pred(&pref) {
                    return Some(pref);
                }
            }
            if std::time::Instant::now() >= deadline {
                return None;
            }
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
    }

    /// Read the library's thread-local last-error string.
    fn last_error(lib: &ServerLibrary) -> String {
        let ptr = unsafe { (lib.last_error)() };
        if ptr.is_null() {
            return "<no error>".to_string();
        }
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    /// Poll `GET https://127.0.0.1:{rocket_port}/api/config` until it returns a
    /// success status or the boot timeout elapses.
    async fn await_ready(&self) {
        let client = InsecureHttp::client();
        let url = format!("https://127.0.0.1:{}/api/config", self.rocket_port);
        let deadline = Instant::now() + Duration::from_secs(30);

        loop {
            if let Ok(resp) = client.get(&url).send().await {
                if resp.status().is_success() {
                    return;
                }
            }
            if Instant::now() >= deadline {
                panic!(
                    "embedded server did not serve {} within the boot timeout",
                    url
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

impl Drop for EmbeddedServer {
    /// Signal shutdown, join the server thread, then destroy the handle. Order
    /// matters: `bvc_server_destroy` must not run while `bvc_server_start` is
    /// still on the thread, so the join comes first.
    fn drop(&mut self) {
        // Read directly: `ca_pem` waits for the file and panics, which a drop must not do.
        #[cfg(debug_assertions)]
        if let Ok(ca_pem) = std::fs::read_to_string(self.certs_path.join("ca.crt")) {
            DevTrust::unregister(&ca_pem);
        }
        unsafe { (self.lib.stop)(self.handle.0) };

        if let Some(thread) = self.server_thread.take() {
            let _ = thread.join();
        }

        unsafe { (self.lib.destroy)(self.handle.0) };
    }
}
