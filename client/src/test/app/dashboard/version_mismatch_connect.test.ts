import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { mockInvoke } from "../../tauri";

vi.mock("tauri-plugin-audio-permissions", () => ({
    checkPermission: async () => ({ granted: true }),
    startForegroundService: async () => ({ started: true }),
    stopForegroundService: async () => ({}),
    updateNotification: async () => ({}),
    isServiceRunning: async () => ({ running: true }),
    PermissionType: { Audio: "audio", Notification: "notification" },
}));

vi.mock("../../../js/app/setup/SetupFlow", () => ({
    default: class {
        async initialize(): Promise<void> {}
        isComplete(): boolean {
            return true;
        }
    },
}));

vi.mock("../../../js/app/services/PublicServerConfig", () => ({
    PublicServerConfig: { read: async () => ({}) },
}));

import Dashboard from "../../../js/app/dashboard";

const SERVER = "https://old.example";

/** A signed-in boot whose dial the backend refuses for the given reason. */
function dialRefused(reason: string): void {
    const answers: Record<string, (args: never) => unknown> = {
        is_stopped: () => false,
        connected_voice_server: () => null,
        get_credentials: () => ({
            gamertag: "Alaydriem",
            certificate: "",
            certificate_key: "",
            certificate_ca: "",
            quic_connect_string: "8443",
        }),
        is_certificate_expired: () => false,
        is_recording: () => false,
        api_get_config: () => ({ config: {} }),
        get_audio_device: () => ({ name: "default" }),
        change_network_stream: () => {
            throw reason;
        },
        websocket_internal_endpoint: () => {
            throw new Error("push listener not bound");
        },
    };

    mockInvoke(
        new Proxy(answers, {
            get: (target, cmd: string) => target[cmd] ?? (() => undefined),
        }),
    );
}

describe("Dashboard dial refused for an incompatible server", () => {
    beforeEach(() => {
        window.history.replaceState({}, "", `/dashboard?server=${encodeURIComponent(SERVER)}`);
    });

    afterEach(() => {
        window.history.replaceState({}, "", "/");
    });

    it("lands on the server update screen for an older server", async () => {
        dialRefused("VERSION_MISMATCH:VER02: server protocol 3.5.0 is incompatible");

        const landing = await new Dashboard().initialize();

        expect(landing).toEqual({ kind: "navigate", href: "/error?code=VER02" });
    });

    it("lands on the client update screen for a newer server", async () => {
        dialRefused("VERSION_MISMATCH:VER01: server protocol 5.0.0 is incompatible");

        const landing = await new Dashboard().initialize();

        expect(landing).toEqual({ kind: "navigate", href: "/error?code=VER01" });
    });
});
