import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { error as logError } from "@charlesportwoodii/tauri-plugin-curia";
import { invokeCalls, mockInvoke } from "../../tauri";

const session = vi.hoisted(() => ({
    running: false,
    start: vi.fn(),
}));

vi.mock("tauri-plugin-audio-permissions", () => ({
    checkPermission: async () => ({ granted: true }),
    startForegroundService: session.start,
    stopForegroundService: async () => ({}),
    updateNotification: async () => ({}),
    isServiceRunning: async () => ({ running: session.running }),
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

const HELD = "Failed to start audio session: Session activation failed";

function onPlatform(name: string): void {
    vi.stubGlobal("__TAURI_OS_PLUGIN_INTERNALS__", { platform: name });
}

/** A signed-in cold start, with any command the test names answered its own way. */
function coldStart(overrides: Record<string, () => unknown> = {}): void {
    const answers: Record<string, (args: never) => unknown> = {
        is_stopped: () => true,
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
        websocket_internal_endpoint: () => {
            throw new Error("push listener not bound");
        },
        ...overrides,
    };

    mockInvoke(
        new Proxy(answers, {
            get: (target, cmd: string) => target[cmd] ?? (() => undefined),
        }),
    );
}

function dialled(): boolean {
    return invokeCalls().some((call) => call.cmd === "change_network_stream");
}

describe("Dashboard start when the system refuses the audio session", () => {
    beforeEach(() => {
        session.running = false;
        session.start.mockReset();
        vi.mocked(logError).mockClear();
        onPlatform("ios");
        coldStart();
    });

    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("says another app holds the audio, and does not dial", async () => {
        session.start.mockRejectedValue(HELD);

        const landing = await new Dashboard().initialize();

        expect(landing).toEqual({ kind: "navigate", href: "/error?code=AUDI04" });
        expect(dialled()).toBe(false);
    });

    it("lands on the background audio screen for any other refusal", async () => {
        session.start.mockRejectedValue("Failed to start audio session: OSStatus error -50");

        const landing = await new Dashboard().initialize();

        expect(landing).toEqual({ kind: "navigate", href: "/error?code=SERV01" });
    });

    it("logs the reason the system gave", async () => {
        session.start.mockRejectedValue(HELD);

        await new Dashboard().initialize();

        expect(logError).toHaveBeenCalledWith(
            expect.any(String),
            expect.objectContaining({ error: HELD }),
        );
    });

    // iOS reports the session as running once its category is set, which a refused start has
    // already done. A retry that believed it would skip the check that failed.
    it("asks iOS again on a retry even when it reports the session as running", async () => {
        session.running = true;
        session.start.mockRejectedValue(HELD);

        const landing = await new Dashboard().initialize();

        expect(landing).toEqual({ kind: "navigate", href: "/error?code=AUDI04" });
    });

    it("leaves a running Android service alone", async () => {
        onPlatform("android");
        session.running = true;

        await new Dashboard().initialize();

        expect(session.start).not.toHaveBeenCalled();
        expect(dialled()).toBe(true);
    });

    it("does not report a held microphone as a missing one", async () => {
        session.start.mockResolvedValue({ started: true });
        coldStart({
            change_audio_device: () => {
                throw "NO_INPUT_DEVICE: Failed to build input stream: OSStatus: 561017449";
            },
        });

        const landing = await new Dashboard().initialize();

        expect(landing).toEqual({ kind: "navigate", href: "/error?code=AUDI04" });
    });
});
