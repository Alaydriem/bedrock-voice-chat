use serde::{Deserialize, Serialize};

// Commands the orchestrator sends to the e2e client over stdin. Each is framed
// as a u32 big-endian length prefix followed by a serde_json body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InMsg {
    InputPcm {
        samples: Vec<f32>,
    },
    TriggerJukebox {
        audio_id: String,
        x: f32,
        y: f32,
        z: f32,
    },
    StartProxy {
        upstream_host: String,
        upstream_port: u16,
        listen_port: u16,
        // Absent resolves the same way a real connect does, which is what every
        // scenario written before this field wanted.
        #[serde(default)]
        addon_mode: Option<common::structs::bedrock::AddonMode>,
    },
    InjectPresence {
        token: String,
    },
    // Bind the operator-facing command WebSocket the Stream Deck plugin speaks, so a
    // scenario can drive the real command dispatch rather than the action layer beneath
    // it. `port` is a preference: a conflict moves the listener, and the bin answers with
    // the port it actually bound.
    StartCommandWebSocket {
        port: u16,
        key: String,
    },
    // Request a snapshot of the transport-fidelity counters. The bin responds
    // with OutMsg::Stats immediately.
    RequestStats,
    // Request the live link diagnostics. The bin responds with
    // OutMsg::Diagnostics immediately, or with stalled=false and connected=false
    // when no connection is up.
    RequestDiagnostics,
    // Gracefully tear down the QUIC connection (the production server-switch
    // path) without exiting the process. The bin responds with
    // OutMsg::Disconnected once the network stream has been reset, so the server
    // observes a clean CONNECTION_CLOSE and fires its disconnect cleanup.
    Disconnect,
    // Explicit channel-membership operations over the real HTTP channel-event
    // API, targeting an already-known channel id. These drive the production
    // `api_channel_event` path the UI uses, so the harness exercises the same
    // server-side membership keying.
    LeaveChannel {
        channel_id: String,
    },
    RejoinChannel {
        channel_id: String,
    },
    DeleteChannel {
        channel_id: String,
    },
    // Upload an audio file to the server's library via the real client encode +
    // upload path. `wav_path` is a file the orchestrator wrote; the bin decodes
    // + Opus-muxes + POSTs it. Replies with OutMsg::AudioUploaded.
    UploadAudio {
        wav_path: String,
        game: String,
    },
    // Record the crouch-to-whisper choice through the same path the settings pane's command
    // takes, so the reporter carries it to the server. Fire and forget: the scenario observes
    // the server's preference cache, which is the claim under test.
    SetCrouchWhisper {
        enabled: bool,
    },
    // Create a group, join it, and protect it while alone, through the production path. Replies
    // with OutMsg::ChannelJoined.
    CreateProtected,
    // Protect a group this client created. Replies with ChannelOpDone or ChannelOpFailed under
    // "protect"; the failure carries the server's refusal code.
    ProtectGroup {
        channel_id: String,
    },
    // Ask to join a protected group. The outcome arrives as `protected-group:*` UI events.
    JoinProtected {
        channel_id: String,
    },
    // A member presses "Check code" on a request card. Op "admission_check".
    AdmissionCheck {
        joiner_socket: u64,
    },
    // A member presses Admit or Deny on the card showing `check_id`. Op "admission_decide".
    AdmissionDecide {
        joiner_socket: u64,
        check_id: String,
        allow: bool,
    },
    // The joiner presses "It matches" or "No match". Op "admission_confirm".
    AdmissionConfirm {
        check_id: String,
        matches: bool,
    },
    // Take everything this client has sent the server since the last request. The bin
    // responds with OutMsg::WireCapture and starts a fresh record.
    RequestWireCapture,
    // Replace the stored credentials with the given root, certificate and key, and rebuild the
    // API client from them, the way a client that last logged in on an earlier release holds
    // them. Replies with OutMsg::ChannelOpDone or ChannelOpFailed under "seed_credentials".
    SeedCredentials {
        certificate_ca: String,
        certificate: String,
        certificate_key: String,
        // Replaces the stored QUIC port, which the client dials when the config fetch fails.
        #[serde(default)]
        quic_port: Option<u16>,
    },
    // Ask the server for its state through the production `refresh_server_state` command.
    // Replies with OutMsg::ServerStateRefreshed, or ChannelOpFailed under "refresh_server_state".
    RefreshServerState,
    // Connect the voice stream again from the stored credentials. Replies with
    // OutMsg::Reconnected.
    Reconnect,
    // Replace the stored login with the plain per-field keyring entries a beta.27 client wrote,
    // carrying the given root, certificate and key, and no vault. Replies with
    // OutMsg::ChannelOpDone or ChannelOpFailed under "seed_legacy_keyring".
    SeedLegacyKeyring {
        certificate_ca: String,
        certificate: String,
        certificate_key: String,
    },
    // Read the stored login from the keyring or the vault, not from memory. Replies with
    // OutMsg::CredentialsRead, or ChannelOpFailed under "read_credentials".
    ReadCredentials,
    Shutdown,
}
