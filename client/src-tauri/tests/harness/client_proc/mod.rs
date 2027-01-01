use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bvc_client_lib::testkit::E2eAppData;
use bvc_client_lib::testkit::bridge::{Frame, InMsg, OutMsg};
use bvc_client_lib::testkit::{PeerStat, WireCapture};
use common::structs::bedrock::AddonMode;

mod shared_state;
mod transport;

pub use transport::Transport;

use shared_state::SharedState;

/// Drives the `bvc_client_e2e` bin as a child process over the framed
/// stdin/stdout protocol from `bvc_client_lib::testkit::bridge`. Sends `InMsg`
/// commands down stdin and folds the bin's `OutMsg` events into shared state on
/// a background reader thread.
///
/// The e2e harness must be PRE-BUILT before tests spawn a `ClientProc`:
/// `cargo build -p bvc-client-e2e`
/// (it lands in the ROOT workspace target dir, `target/debug/`, since the harness
/// crate belongs to the root workspace).
pub struct ClientProc {
    child: Child,
    stdin: ChildStdin,
    state: Arc<Mutex<SharedState>>,
    reader: Option<JoinHandle<()>>,
}

impl ClientProc {
    /// Makes the keyring plugin keep a client's credentials in the memory of that client.
    ///
    /// Every client gets it except those from `spawn_with_native_keychain`. A suite starts many
    /// clients at once, and Windows Credential Manager lost some of their concurrent writes and
    /// deletes: a stored login was missing, and deleted ones stayed on the machine for good.
    const MOCK_KEYCHAIN: &'static str = "KEYRING_USE_MOCK";

    /// Where this client's redb settings file lives.
    ///
    /// Every harness process shares one app identifier and would otherwise resolve one path;
    /// redb takes an exclusive lock, so exactly one client in a scenario would get a real
    /// store and the rest would fall back to memory, nondeterministically and silently.
    ///
    /// Per gamertag rather than per process, so a client that is shut down and respawned
    /// inside one scenario keeps its rows — which is what production does, and what any future
    /// test asserting "a mute survives a reconnect" would need. The root is a `OnceLock`, and
    /// nextest runs one process per test, so it is per test run for free. The `TempDir` is held
    /// in the static deliberately: dropping it would delete the tree under live clients.
    fn player_settings_path(gamertag: &str) -> std::path::PathBuf {
        static ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        let root = ROOT.get_or_init(|| tempfile::tempdir().expect("player settings temp root"));

        // One scenario spawns a client with an empty gamertag, which would otherwise collapse
        // to the root directory itself.
        let safe: String = gamertag
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let name = if safe.is_empty() { "anonymous" } else { &safe };
        root.path().join(name).join("player_settings.redb")
    }

    fn reclaim_own_app_data_once() {
        static RECLAIM: std::sync::Once = std::sync::Once::new();
        RECLAIM.call_once(E2eAppData::reclaim_own);
    }
}

impl ClientProc {
    /// Platform-specific bin file name produced by the e2e bin target.
    fn bin_file_name() -> &'static str {
        if cfg!(windows) {
            "bvc_client_e2e.exe"
        } else {
            "bvc_client_e2e"
        }
    }

    /// Resolve the e2e bin path. The client crate lives in the ROOT workspace
    /// (`client/src-tauri`), so its artifacts land in the root `target/debug`,
    /// two levels up from this crate's manifest dir.
    pub fn bin_path() -> PathBuf {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        PathBuf::from(manifest_dir)
            .join("..")
            .join("..")
            .join("target")
            .join("debug")
            .join(Self::bin_file_name())
    }

    /// Spawn the e2e bin with the `BVC_E2E_*` env populated and stdin/stdout
    /// piped. A background thread immediately starts draining framed `OutMsg`
    /// from stdout into shared state.
    pub fn spawn(gamertag: &str, login_code: &str, server_url: &str, channel: &str) -> ClientProc {
        Self::spawn_inner(
            Self::bin_path(),
            gamertag,
            login_code,
            server_url,
            channel,
            None,
            Transport::Quic,
        )
    }

    /// `spawn` with the operating system's own keychain in place of the mock.
    ///
    /// For the one scenario that proves a login fits in it. Add no others: see `MOCK_KEYCHAIN`.
    pub fn spawn_with_native_keychain(
        gamertag: &str,
        login_code: &str,
        server_url: &str,
        channel: &str,
    ) -> ClientProc {
        let mut cmd = Self::command(
            Self::bin_path(),
            gamertag,
            login_code,
            server_url,
            channel,
            None,
            Transport::Quic,
        );
        cmd.env_remove(Self::MOCK_KEYCHAIN);
        Self::start(cmd)
    }

    /// Where the e2e bin of another source tree lands, given that tree's root. The harness
    /// crate belongs to that tree's root workspace, so the path has the same shape as
    /// `bin_path`.
    pub fn bin_path_in(tree_root: &std::path::Path) -> PathBuf {
        tree_root
            .join("target")
            .join("debug")
            .join(Self::bin_file_name())
    }

    /// `spawn` with an e2e bin other than the one built from this tree, such as the bin of
    /// an earlier release.
    pub fn spawn_with_bin(
        bin: PathBuf,
        gamertag: &str,
        login_code: &str,
        server_url: &str,
        channel: &str,
    ) -> ClientProc {
        Self::spawn_inner(
            bin,
            gamertag,
            login_code,
            server_url,
            channel,
            None,
            Transport::Quic,
        )
    }

    /// The process exit code when the bin has already exited, `None` while it runs.
    pub fn exit_code(&mut self) -> Option<i32> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(status.code().unwrap_or(-1)),
            _ => None,
        }
    }

    /// Spawns a client that runs its voice session over the WebSocket transport.
    ///
    /// Transport is otherwise a property of the server's advertised configuration, which
    /// every client against one server shares — so this is the only way to express a
    /// channel whose members are split across both transports. The client still chooses
    /// for itself: it is handed the verdict a real client reaches once QUIC has degraded
    /// on a host, and takes the ordinary demoted branch from there.
    pub fn spawn_websocket(
        gamertag: &str,
        login_code: &str,
        server_url: &str,
        channel: &str,
    ) -> ClientProc {
        Self::spawn_inner(
            Self::bin_path(),
            gamertag,
            login_code,
            server_url,
            channel,
            None,
            Transport::WebSocket,
        )
    }

    /// `spawn_websocket` against an already-created channel.
    pub fn spawn_websocket_with_channel_id(
        gamertag: &str,
        login_code: &str,
        server_url: &str,
        channel: &str,
        channel_id: Option<&str>,
    ) -> ClientProc {
        Self::spawn_inner(
            Self::bin_path(),
            gamertag,
            login_code,
            server_url,
            channel,
            channel_id,
            Transport::WebSocket,
        )
    }

    /// Like `spawn` but accepts a pre-existing channel id. When `channel_id` is
    /// `Some`, the bin skips channel creation and joins the supplied id directly.
    /// Use this when two clients must share an already-created channel.
    pub fn spawn_with_channel_id(
        gamertag: &str,
        login_code: &str,
        server_url: &str,
        channel: &str,
        channel_id: Option<&str>,
    ) -> ClientProc {
        Self::spawn_inner(
            Self::bin_path(),
            gamertag,
            login_code,
            server_url,
            channel,
            channel_id,
            Transport::Quic,
        )
    }

    fn spawn_inner(
        bin: PathBuf,
        gamertag: &str,
        login_code: &str,
        server_url: &str,
        channel: &str,
        channel_id: Option<&str>,
        transport: Transport,
    ) -> ClientProc {
        Self::start(Self::command(
            bin, gamertag, login_code, server_url, channel, channel_id, transport,
        ))
    }

    fn command(
        bin: PathBuf,
        gamertag: &str,
        login_code: &str,
        server_url: &str,
        channel: &str,
        channel_id: Option<&str>,
        transport: Transport,
    ) -> Command {
        assert!(
            bin.exists(),
            "e2e harness not found at {}; build it first with \
             `cargo build -p bvc-client-e2e`",
            bin.display()
        );

        // Collects the namespaces this process left behind last time its id was in
        // use. Scoped to this process's own id — a run-wide delete here is what
        // used to kill other tests' clients mid-startup.
        Self::reclaim_own_app_data_once();

        let mut cmd = Command::new(&bin);
        cmd.env("BVC_E2E_SERVER", server_url)
            .env("BVC_E2E_GAMERTAG", gamertag)
            .env("BVC_E2E_CODE", login_code)
            .env("BVC_E2E_CHANNEL", channel)
            .env(E2eAppData::ENV_VAR, E2eAppData::namespace(gamertag))
            .env(Self::MOCK_KEYCHAIN, "1");
        if let Some(id) = channel_id {
            cmd.env("BVC_E2E_CHANNEL_ID", id);
        }
        if matches!(transport, Transport::WebSocket) {
            cmd.env("BVC_E2E_FORCE_WEBSOCKET", "1");
        }
        cmd.env(
            "BVC_PLAYER_SETTINGS_PATH",
            Self::player_settings_path(gamertag),
        );
        cmd
    }

    fn start(mut cmd: Command) -> ClientProc {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap_or_else(|e| panic!("spawn e2e bin {:?}: {e}", cmd.get_program()));

        let stdin = child.stdin.take().expect("child stdin piped");
        let mut stdout = child.stdout.take().expect("child stdout piped");

        let state = Arc::new(Mutex::new(SharedState::default()));
        let reader_state = state.clone();
        let reader = std::thread::Builder::new()
            .name("client-proc-stdout".to_string())
            .spawn(move || {
                loop {
                    match Frame::read::<_, OutMsg>(&mut stdout) {
                        Ok(OutMsg::Ready) => reader_state.lock().unwrap().ready = true,
                        Ok(OutMsg::Connected) => reader_state.lock().unwrap().connected = true,
                        Ok(OutMsg::Disconnected) => {
                            reader_state.lock().unwrap().disconnected = true
                        }
                        Ok(OutMsg::ChannelJoined { channel_id }) => {
                            reader_state.lock().unwrap().channel_id = Some(channel_id);
                        }
                        Ok(OutMsg::ChannelOpDone { op }) => {
                            reader_state.lock().unwrap().last_channel_op = Some(op);
                        }
                        Ok(OutMsg::ChannelOpFailed { op, error }) => {
                            reader_state.lock().unwrap().last_channel_failure = Some((op, error));
                        }
                        Ok(OutMsg::AudioUploaded {
                            audio_file_id,
                            duration_ms,
                        }) => {
                            reader_state.lock().unwrap().last_upload =
                                Some((audio_file_id, duration_ms));
                        }
                        Ok(OutMsg::ProxyStarted { listen_port }) => {
                            reader_state.lock().unwrap().proxy_listen = Some(listen_port);
                        }
                        Ok(OutMsg::CommandWebSocketStarted { port }) => {
                            reader_state.lock().unwrap().command_ws_port = Some(port);
                        }
                        Ok(OutMsg::CapturedPcm { samples }) => {
                            reader_state
                                .lock()
                                .unwrap()
                                .captured
                                .extend_from_slice(&samples);
                        }
                        Ok(OutMsg::Log { line }) => {
                            eprintln!("[bvc_client_e2e] {line}");
                        }
                        Ok(OutMsg::Diagnostics {
                            connected,
                            stalled,
                            uptime_secs,
                            peers,
                            peer_stats,
                            downlink_loss_pct,
                            transport,
                            ..
                        }) => {
                            let mut guard = reader_state.lock().unwrap();
                            guard.diagnostics = Some((connected, stalled, uptime_secs));
                            guard.diagnostic_peers = peers;
                            guard.diagnostic_peer_stats = peer_stats;
                            guard.diagnostic_downlink_loss = Some(downlink_loss_pct);
                            guard.diagnostic_transport = Some(transport);
                        }
                        Ok(OutMsg::Stats {
                            frames_sent,
                            frames_from_quic,
                            frames_into_jitter_buffer,
                        }) => {
                            reader_state.lock().unwrap().stats =
                                Some((frames_sent, frames_from_quic, frames_into_jitter_buffer));
                        }
                        Ok(OutMsg::UiEvent { event, payload }) => {
                            reader_state
                                .lock()
                                .unwrap()
                                .ui_events
                                .push((event, payload));
                        }
                        Ok(OutMsg::GainStoreUpdated { store_json }) => {
                            if let Ok(v) = serde_json::from_str(&store_json) {
                                reader_state.lock().unwrap().gain_store = Some(v);
                            }
                        }
                        Ok(OutMsg::State {
                            muted,
                            deafened,
                            recording,
                        }) => {
                            reader_state.lock().unwrap().control_state =
                                Some((muted, deafened, recording));
                        }
                        Ok(OutMsg::WireCapture(capture)) => {
                            reader_state.lock().unwrap().wire_capture = Some(capture);
                        }
                        Ok(OutMsg::ServerStateRefreshed {
                            certificate_ca,
                            certificate,
                        }) => {
                            reader_state.lock().unwrap().refreshed =
                                Some((certificate_ca, certificate));
                        }
                        Ok(OutMsg::CredentialsRead {
                            certificate_ca,
                            certificate,
                            vault_file,
                            legacy_entries,
                        }) => {
                            reader_state.lock().unwrap().credentials =
                                Some((certificate_ca, certificate, vault_file, legacy_entries));
                        }
                        Ok(OutMsg::Reconnected { ok, error }) => {
                            reader_state.lock().unwrap().reconnected = Some((ok, error));
                        }
                        Err(_) => break,
                    }
                }
            })
            .expect("spawn client-proc stdout reader");

        ClientProc {
            child,
            stdin,
            state,
            reader: Some(reader),
        }
    }

    /// Block until the bin has emitted `Ready` or `timeout` elapses.
    pub fn await_ready(&self, timeout: Duration) -> Result<(), String> {
        self.await_flag(timeout, |s| s.ready, "Ready")
    }

    /// Block until the bin has emitted `Connected` or `timeout` elapses.
    pub fn await_connected(&self, timeout: Duration) -> Result<(), String> {
        self.await_flag(timeout, |s| s.connected, "Connected")
    }

    /// Block until the bin reports `(muted, deafened)` equal to `want`, or `timeout` elapses.
    ///
    /// Both halves together rather than one at a time: deafen moves the pair, and asserting
    /// them separately passes on a client that reached only the one asked about second.
    pub fn await_mute_pair(&self, want: (bool, bool), timeout: Duration) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        let mut last = None;
        loop {
            if let Some((muted, deafened, _)) = self.state.lock().unwrap().control_state {
                if (muted, deafened) == want {
                    return Ok(());
                }
                last = Some((muted, deafened));
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for (muted, deafened)=={want:?} after {timeout:?}; last saw {last:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Block until the bin reports its input-mute state equals `want` (via
    /// `OutMsg::State`), or `timeout` elapses.
    pub fn await_muted(&self, want: bool, timeout: Duration) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some((muted, _, _)) = self.state.lock().unwrap().control_state {
                if muted == want {
                    return Ok(());
                }
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for muted=={want} after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Block until the persisted `player_gain_store` snapshot carried by the
    /// card-render event (`OutMsg::GainStoreUpdated`) satisfies `pred`, or
    /// `timeout` elapses. Never satisfied if the event never fires — this is
    /// the render-trigger assertion, not a store poll.
    pub fn await_gain_store<F>(
        &self,
        pred: F,
        timeout: Duration,
    ) -> Result<serde_json::Value, String>
    where
        F: Fn(&serde_json::Value) -> bool,
    {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(store) = self.state.lock().unwrap().gain_store.clone() {
                if pred(&store) {
                    return Ok(store);
                }
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for a matching gain-store event after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Block until the bin has observed frontend-facing Tauri event `event`
    /// with a payload satisfying `pred`, or `timeout` elapses. Returns the
    /// matching payload. This asserts the RENDER TRIGGER the webview consumes,
    /// at the boundary — not the DOM it produces.
    pub fn await_ui_event<F>(
        &self,
        event: &str,
        pred: F,
        timeout: Duration,
    ) -> Result<String, String>
    where
        F: Fn(&str) -> bool,
    {
        let deadline = Instant::now() + timeout;
        loop {
            {
                let state = self.state.lock().unwrap();
                if let Some((_, payload)) = state
                    .ui_events
                    .iter()
                    .find(|(name, payload)| name == event && pred(payload))
                {
                    return Ok(payload.clone());
                }
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for ui event {event} after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Gracefully tear down the QUIC connection (without exiting the process)
    /// and block until the bin confirms with `Disconnected`. This drives the
    /// production server-switch path so the server sees a clean CONNECTION_CLOSE
    /// and runs its disconnect cleanup promptly.
    pub fn disconnect(&self, timeout: Duration) -> Result<(), String> {
        self.send(&InMsg::Disconnect);
        self.await_flag(timeout, |s| s.disconnected, "Disconnected")
    }

    /// Record the crouch-to-whisper choice the way the settings pane does.
    pub fn set_crouch_whisper(&self, enabled: bool) {
        self.send(&InMsg::SetCrouchWhisper { enabled });
    }

    /// Block until the bin reports the channel id it joined during connect, or
    /// `timeout` elapses.
    pub fn await_channel_id(&self, timeout: Duration) -> Result<String, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(id) = self.state.lock().unwrap().channel_id.clone() {
                return Ok(id);
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for ChannelJoined after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Explicitly leave the given channel over the real HTTP channel-event API
    /// and block until the bin acknowledges.
    pub fn leave_channel(&self, channel_id: &str, timeout: Duration) -> Result<(), String> {
        self.channel_op(
            InMsg::LeaveChannel {
                channel_id: channel_id.to_string(),
            },
            "leave",
            timeout,
        )
    }

    /// Re-join the given channel over the real HTTP channel-event API and block
    /// until the bin acknowledges.
    pub fn rejoin_channel(&self, channel_id: &str, timeout: Duration) -> Result<(), String> {
        self.channel_op(
            InMsg::RejoinChannel {
                channel_id: channel_id.to_string(),
            },
            "rejoin",
            timeout,
        )
    }

    /// Disband (delete) the given channel over the real HTTP channel-event API
    /// and block until the bin acknowledges.
    pub fn delete_channel(&self, channel_id: &str, timeout: Duration) -> Result<(), String> {
        self.channel_op(
            InMsg::DeleteChannel {
                channel_id: channel_id.to_string(),
            },
            "delete",
            timeout,
        )
    }

    /// Upload a WAV through the client's real encode+upload path; block until the
    /// bin reports the server-assigned id. Returns (audio_file_id, duration_ms).
    pub fn upload_audio(
        &self,
        wav_path: &str,
        game: &str,
        timeout: Duration,
    ) -> Result<(String, u32), String> {
        self.state.lock().unwrap().last_upload = None;
        self.send(&InMsg::UploadAudio {
            wav_path: wav_path.to_string(),
            game: game.to_string(),
        });
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(u) = self.state.lock().unwrap().last_upload.clone() {
                return Ok(u);
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for AudioUploaded after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Tell the bin to start its Bedrock proxy pointed at `upstream_host:upstream_port`
    /// and listening on `listen_port`, then block until the bin confirms with
    /// `ProxyStarted` or `timeout` elapses. Returns `Ok(())` once the proxy is up.
    pub fn start_proxy(
        &self,
        upstream_host: &str,
        upstream_port: u16,
        listen_port: u16,
        addon_mode: Option<AddonMode>,
        timeout: Duration,
    ) -> Result<(), String> {
        self.state.lock().unwrap().proxy_listen = None;
        self.send(&InMsg::StartProxy {
            upstream_host: upstream_host.to_string(),
            upstream_port,
            listen_port,
            addon_mode,
        });
        let deadline = Instant::now() + timeout;
        loop {
            if self.state.lock().unwrap().proxy_listen == Some(listen_port) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("timed out waiting for ProxyStarted".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Bind the bin's operator-facing command WebSocket and block until it reports the port
    /// it reached. Returns the `ws://127.0.0.1:{port}` address a controller would dial.
    ///
    /// The port comes back from the bin rather than being assumed: a conflict moves the
    /// listener, and a scenario that dialled the requested port would hang against nothing.
    pub fn start_command_websocket(
        &self,
        key: &str,
        timeout: Duration,
    ) -> Result<String, String> {
        self.state.lock().unwrap().command_ws_port = None;
        self.send(&InMsg::StartCommandWebSocket {
            port: 0,
            key: key.to_string(),
        });
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(port) = self.state.lock().unwrap().command_ws_port {
                return Ok(format!("ws://127.0.0.1:{port}"));
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for CommandWebSocketStarted after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Replace the stored credentials with the given ones and rebuild the API client from them.
    pub fn seed_credentials(
        &self,
        certificate_ca: &str,
        certificate: &str,
        certificate_key: &str,
        quic_port: Option<u16>,
        timeout: Duration,
    ) -> Result<(), String> {
        self.channel_op(
            InMsg::SeedCredentials {
                certificate_ca: certificate_ca.to_string(),
                certificate: certificate.to_string(),
                certificate_key: certificate_key.to_string(),
                quic_port,
            },
            "seed_credentials",
            timeout,
        )
    }

    /// Ask the server for its state and return the (root, certificate) the keyring holds after
    /// the client applied it.
    pub fn refresh_server_state(&self, timeout: Duration) -> Result<(String, String), String> {
        {
            let mut state = self.state.lock().unwrap();
            state.refreshed = None;
            state.last_channel_failure = None;
        }
        self.send(&InMsg::RefreshServerState);

        let deadline = Instant::now() + timeout;
        loop {
            {
                let state = self.state.lock().unwrap();
                if let Some(refreshed) = &state.refreshed {
                    return Ok(refreshed.clone());
                }
                if let Some((failed, error)) = &state.last_channel_failure
                    && failed == "refresh_server_state"
                {
                    return Err(error.clone());
                }
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for the state refresh after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Replace the stored login with the plain per-field keyring entries a beta.27 client wrote.
    pub fn seed_legacy_keyring(
        &self,
        certificate_ca: &str,
        certificate: &str,
        certificate_key: &str,
        timeout: Duration,
    ) -> Result<(), String> {
        self.channel_op(
            InMsg::SeedLegacyKeyring {
                certificate_ca: certificate_ca.to_string(),
                certificate: certificate.to_string(),
                certificate_key: certificate_key.to_string(),
            },
            "seed_legacy_keyring",
            timeout,
        )
    }

    /// Read the stored login from the keyring or the vault, not from memory. Returns the root,
    /// the certificate, whether a vault file exists and whether any plain entry is left.
    pub fn read_credentials(
        &self,
        timeout: Duration,
    ) -> Result<(String, String, bool, bool), String> {
        {
            let mut state = self.state.lock().unwrap();
            state.credentials = None;
            state.last_channel_failure = None;
        }
        self.send(&InMsg::ReadCredentials);

        let deadline = Instant::now() + timeout;
        loop {
            {
                let state = self.state.lock().unwrap();
                if let Some(credentials) = &state.credentials {
                    return Ok(credentials.clone());
                }
                if let Some((failed, error)) = &state.last_channel_failure
                    && failed == "read_credentials"
                {
                    return Err(error.clone());
                }
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for the credentials after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Connect the voice stream again from the stored credentials. `Ok(())` means the connect
    /// succeeded; `Err` carries the production connect error.
    pub fn reconnect(&self, timeout: Duration) -> Result<(), String> {
        self.state.lock().unwrap().reconnected = None;
        self.send(&InMsg::Reconnect);

        let deadline = Instant::now() + timeout;
        loop {
            if let Some((ok, error)) = self.state.lock().unwrap().reconnected.clone() {
                return if ok {
                    Ok(())
                } else {
                    Err(error.unwrap_or_default())
                };
            }
            if Instant::now() >= deadline {
                return Err(format!("timed out waiting for Reconnected after {timeout:?}"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Create a group, join it, and protect it while alone, through the production group
    /// service. Returns the server-assigned channel id.
    pub fn create_protected(&self, timeout: Duration) -> Result<String, String> {
        self.state.lock().unwrap().channel_id = None;
        self.send(&InMsg::CreateProtected);
        self.await_channel_id(timeout)
    }

    /// Protect a group this client created. `Err` carries the refusal, e.g. `not_alone`.
    pub fn protect(&self, channel_id: &str, timeout: Duration) -> Result<(), String> {
        self.channel_op(
            InMsg::ProtectGroup {
                channel_id: channel_id.to_string(),
            },
            "protect",
            timeout,
        )
    }

    /// Ask to join a protected group. Blocks until the bin has opened the key socket; the
    /// outcome of admission arrives later as `protected-group:*` UI events.
    pub fn join_protected(&self, channel_id: &str, timeout: Duration) -> Result<(), String> {
        self.channel_op(
            InMsg::JoinProtected {
                channel_id: channel_id.to_string(),
            },
            "join_protected",
            timeout,
        )
    }

    /// A member presses "Check code" on the card for `joiner_socket`.
    pub fn admission_check(&self, joiner_socket: u64, timeout: Duration) -> Result<(), String> {
        self.channel_op(
            InMsg::AdmissionCheck { joiner_socket },
            "admission_check",
            timeout,
        )
    }

    /// A member presses Admit (`allow`) or Deny on the card showing `check_id`.
    pub fn admission_decide(
        &self,
        joiner_socket: u64,
        check_id: &str,
        allow: bool,
        timeout: Duration,
    ) -> Result<(), String> {
        self.channel_op(
            InMsg::AdmissionDecide {
                joiner_socket,
                check_id: check_id.to_string(),
                allow,
            },
            "admission_decide",
            timeout,
        )
    }

    /// The joiner presses "It matches" (`matches`) or "No match".
    pub fn admission_confirm(
        &self,
        check_id: &str,
        matches: bool,
        timeout: Duration,
    ) -> Result<(), String> {
        self.channel_op(
            InMsg::AdmissionConfirm {
                check_id: check_id.to_string(),
                matches,
            },
            "admission_confirm",
            timeout,
        )
    }

    /// Send one command and block until the bin echoes a matching `ChannelOpDone`, or a
    /// `ChannelOpFailed` whose error becomes the `Err`. Both latches are cleared first so a prior
    /// op's answer is never mistaken for this one.
    fn channel_op(&self, msg: InMsg, op: &str, timeout: Duration) -> Result<(), String> {
        {
            let mut state = self.state.lock().unwrap();
            state.last_channel_op = None;
            state.last_channel_failure = None;
        }
        self.send(&msg);

        let deadline = Instant::now() + timeout;
        loop {
            {
                let state = self.state.lock().unwrap();
                if state.last_channel_op.as_deref() == Some(op) {
                    return Ok(());
                }
                if let Some((failed, error)) = &state.last_channel_failure
                    && failed == op
                {
                    return Err(error.clone());
                }
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "timed out waiting for channel op '{op}' after {timeout:?}"
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Poll the shared state until `pred` holds or the deadline passes.
    fn await_flag(
        &self,
        timeout: Duration,
        pred: impl Fn(&SharedState) -> bool,
        label: &str,
    ) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        loop {
            if pred(&self.state.lock().unwrap()) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(format!("timed out waiting for {label} after {timeout:?}"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Deliver the full probe `pcm` to the bin promptly as ~20 ms `InputPcm`
    /// frames with NO wall-clock sleep between sends. The orchestrator no longer
    /// paces delivery: the fake input source on the bin side clocks PCM out to
    /// the DSP at an accurate 20 ms cadence (like a real microphone), so the
    /// whole clip is enqueued in milliseconds here and the bin's FrameClock
    /// governs real-time pacing into the QUIC send path.
    pub fn feed_tone(&self, pcm: &[f32], sample_rate: u32) {
        let frame = (sample_rate / 50).max(1) as usize;
        for chunk in pcm.chunks(frame) {
            self.send(&InMsg::InputPcm {
                samples: chunk.to_vec(),
            });
        }
    }

    /// Request a transport-counter snapshot from the bin and block until it
    /// arrives (or the 5 s deadline passes). Returns `(frames_sent,
    /// frames_from_quic, frames_into_jitter_buffer)` as recorded by the atomic
    /// counters in the real audio path.
    /// Everything this client sent the server since the previous call, then starts a fresh record.
    pub fn wire_capture(&self) -> WireCapture {
        self.state.lock().unwrap().wire_capture = None;
        self.send(&InMsg::RequestWireCapture);

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(capture) = self.state.lock().unwrap().wire_capture.take() {
                return capture;
            }
            if Instant::now() >= deadline {
                panic!("the client never answered RequestWireCapture");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn stats(&self) -> (u64, u64, u64) {
        // Clear any stale snapshot before requesting a fresh one.
        self.state.lock().unwrap().stats = None;
        self.send(&InMsg::RequestStats);

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(s) = self.state.lock().unwrap().stats {
                return s;
            }
            if Instant::now() >= deadline {
                return (0, 0, 0);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Blocks until this client has taken `expected` frames off the transport, or
    /// `timeout` passes, then returns the final counters.
    ///
    /// A scenario that reads `stats()` the instant a fixed collection window
    /// closes is not measuring delivery, it is measuring whether the sender's
    /// 20 ms pacing held under whatever else the machine was doing. Paced sends
    /// slip a little under load, and 150 frames of small slips consume the whole
    /// margin, so the tail is still in flight when the counter is read. That reads
    /// as "the transport dropped frames" — including over WebSocket, which is TCP
    /// and cannot drop any.
    ///
    /// Returning the reading rather than asserting keeps the failure message with
    /// the scenario: a genuine loss still fails, and now says so for a real reason.
    pub fn await_transport_frames(&self, expected: u64, timeout: Duration) -> (u64, u64, u64) {
        let deadline = Instant::now() + timeout;

        loop {
            let stats = self.stats();
            if stats.1 >= expected {
                return stats;
            }
            if Instant::now() >= deadline {
                return stats;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Blocks until this client has passed `expected` frames into the jitter buffer, or
    /// `timeout` passes, then returns the final counters.
    ///
    /// A separate wait from `await_transport_frames` because the two counters sit either
    /// side of the router: a frame is counted off the transport before the router decides
    /// whether it can attribute it to a speaker, and dropped frames never reach the second
    /// counter at all. Waiting on the first and reading the second cannot tell a frame
    /// still in flight from one the router discarded.
    pub fn await_jitter_buffer_frames(&self, expected: u64, timeout: Duration) -> (u64, u64, u64) {
        let deadline = Instant::now() + timeout;

        loop {
            let stats = self.stats();
            if stats.2 >= expected {
                return stats;
            }
            if Instant::now() >= deadline {
                return stats;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Request a link-diagnostics reading from the bin and block until it arrives (or the 5 s
    /// deadline passes). Returns `(connected, stalled, uptime_secs)`.
    ///
    /// The bin reads the real service, so this observes the same derivation a player's status
    /// panel and copyable report would show.
    /// Which transport the client reports carrying its session, as a stable label.
    ///
    /// Asserted rather than inferred: a scenario that only checks audio arrived cannot
    /// tell QUIC from WebSocket, and a fallback test that quietly ran on QUIC would pass
    /// while proving nothing about the fallback.
    pub fn transport(&self) -> Option<String> {
        {
            let mut guard = self.state.lock().unwrap();
            guard.diagnostic_transport = None;
        }
        self.send(&InMsg::RequestDiagnostics);

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(reading) = self.state.lock().unwrap().diagnostic_transport.clone() {
                return reading;
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn diagnostics(&self) -> (bool, bool, u64) {
        {
            let mut guard = self.state.lock().unwrap();
            guard.diagnostics = None;
            guard.diagnostic_downlink_loss = None;
        }
        self.send(&InMsg::RequestDiagnostics);

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(d) = self.state.lock().unwrap().diagnostics {
                return d;
            }
            if Instant::now() >= deadline {
                return (false, false, 0);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Derived downlink loss as of the last `diagnostics()` call.
    ///
    /// The outer `Option` distinguishes "no reading arrived" from the inner one, which is the client
    /// reporting the figure unmeasured because no stamped envelope has been seen.
    pub fn diagnostic_downlink_loss(&self) -> Option<Option<f32>> {
        self.state.lock().unwrap().diagnostic_downlink_loss
    }

    /// Speaker names in the per-peer diagnostics table as of the last `diagnostics()` call.
    pub fn diagnostic_peers(&self) -> Vec<String> {
        self.state.lock().unwrap().diagnostic_peers.clone()
    }

    /// Per-speaker counters as of the last `diagnostics()` call.
    pub fn diagnostic_peer_stats(&self) -> Vec<PeerStat> {
        self.state.lock().unwrap().diagnostic_peer_stats.clone()
    }

    /// Polls `diagnostics()` until the named speaker's counters satisfy `pred`.
    pub fn await_peer_stat<F>(
        &self,
        name: &str,
        pred: F,
        timeout: Duration,
    ) -> Result<PeerStat, String>
    where
        F: Fn(&PeerStat) -> bool,
    {
        let deadline = Instant::now() + timeout;
        let mut last: Option<PeerStat> = None;
        while Instant::now() < deadline {
            self.diagnostics();
            if let Some(stat) = self
                .diagnostic_peer_stats()
                .into_iter()
                .find(|s| s.name == name)
            {
                if pred(&stat) {
                    return Ok(stat);
                }
                last = Some(stat);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Err(format!("peer stat predicate for {name} never held; last {last:?}"))
    }

    /// Polls until the derived downlink loss satisfies `pred`, returning the value that matched.
    ///
    /// Loss is a windowed figure recomputed on the service's own tick, so a scenario has to sample
    /// repeatedly rather than read once — an immediate read after arming loss would observe the
    /// window before it.
    pub fn await_diagnostics_downlink_loss<F>(
        &self,
        pred: F,
        timeout: Duration,
    ) -> Result<f32, String>
    where
        F: Fn(Option<f32>) -> bool,
    {
        let deadline = Instant::now() + timeout;
        let mut last: Option<Option<f32>> = None;
        while Instant::now() < deadline {
            let _ = self.diagnostics();
            let reading = self.diagnostic_downlink_loss().flatten();
            last = Some(self.diagnostic_downlink_loss().flatten());
            if pred(reading) {
                return reading
                    .ok_or_else(|| "predicate matched an unmeasured reading".to_string());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(format!(
            "downlink loss predicate never held; last reading {last:?}"
        ))
    }

    /// Polls diagnostics until `pred` holds or the deadline passes. The service derives a stall
    /// across consecutive samples, so a scenario has to sample repeatedly rather than once.
    pub fn await_diagnostics<F>(
        &self,
        pred: F,
        timeout: Duration,
    ) -> Result<(bool, bool, u64), String>
    where
        F: Fn(&(bool, bool, u64)) -> bool,
    {
        let deadline = Instant::now() + timeout;
        let mut last = (false, false, 0);
        while Instant::now() < deadline {
            last = self.diagnostics();
            if pred(&last) {
                return Ok(last);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(format!(
            "diagnostics predicate never held; last reading {last:?}"
        ))
    }

    /// Drain captured samples accumulated over `dur`. Sleeps the full window so
    /// the reader thread has time to fold in late-arriving `CapturedPcm`, then
    /// snapshots and clears the buffer.
    pub fn collect_captured(&self, dur: Duration) -> Vec<f32> {
        std::thread::sleep(dur);
        let mut state = self.state.lock().unwrap();
        std::mem::take(&mut state.captured)
    }

    /// Snapshot and clear the accumulated captured samples without sleeping.
    /// Use when the caller controls the sleep externally (e.g. concurrent
    /// multi-player capture where a single shared sleep window covers all procs).
    pub fn drain_captured(&self) -> Vec<f32> {
        let mut state = self.state.lock().unwrap();
        std::mem::take(&mut state.captured)
    }

    /// How long a drop waits for the bin to forget its credentials and exit before killing it.
    const FORGET_GRACE: Duration = Duration::from_secs(5);

    /// Signal the bin to exit, then wait for the process and reader thread.
    pub fn shutdown(mut self) {
        self.send(&InMsg::Shutdown);
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }

    /// Write one framed `InMsg` to the child's stdin. Frame errors are swallowed
    /// so a dead child doesn't panic the orchestrator mid-test.
    fn send(&self, msg: &InMsg) {
        let mut stdin = &self.stdin;
        if Frame::write(&mut stdin, msg).is_ok() {
            let _ = stdin.flush();
        }
    }
}

impl Drop for ClientProc {
    /// Best-effort cleanup if `shutdown` was never called. The bin is asked to shut down first,
    /// because its shutdown path deletes the login it wrote to the keyring; a killed child that
    /// used the native keychain leaves that entry behind for every later run. It is killed only
    /// if it does not exit within `FORGET_GRACE`, and the reader is joined so no orphaned process
    /// or thread survives the test.
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.send(&InMsg::Shutdown);
            let deadline = Instant::now() + Self::FORGET_GRACE;
            while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(25));
            }
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}
