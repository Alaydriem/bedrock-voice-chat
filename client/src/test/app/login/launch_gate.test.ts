import { describe, expect, it, vi } from "vitest";
import LaunchGate from "../../../js/app/login/LaunchGate";

const none = new URLSearchParams("");

describe("LaunchGate.resolveEntry", () => {
    // Someone with no saved server does not have an address yet, as far as the app knows.
    // Sending them to the address field is what filled the support queue.
    it("asks the server question on a launch with no saved server", () => {
        expect(LaunchGate.resolveEntry(false, none)).toBe("gate");
    });

    it("goes straight to sign in when a server is saved", () => {
        expect(LaunchGate.resolveEntry(true, none)).toBe("login");
    });

    // Signing out of every server empties the list. The question costs one tap, and the
    // introduction is not part of signing back in.
    it("asks again after a logout emptied the server list", () => {
        expect(LaunchGate.resolveEntry(false, new URLSearchParams("logout=true"))).toBe("gate");
    });

    // A sign-in that failed while the app was cold-started returns here with its error
    // saved and no server yet. The error is on the sign-in screen; the question would hide it.
    it("goes to sign in when a failed sign-in is waiting to be shown", () => {
        expect(LaunchGate.resolveEntry(false, none, true)).toBe("login");
    });

    // A launch that names a server is mid-task: the dashboard and the server list both
    // land here that way, and so does a deep link.
    it.each(["addserver", "reauth=true", "server=bvc.example.com"])(
        "goes to sign in when the launch carries %s, even with no saved server",
        (q) => expect(LaunchGate.resolveEntry(false, new URLSearchParams(q))).toBe("login"),
    );
});

function fakeStore(seed: Record<string, unknown> = {}) {
    const data = new Map<string, unknown>(Object.entries(seed));
    return {
        get: vi.fn(async (key: string) => data.get(key)),
        set: vi.fn(async (key: string, value: unknown) => void data.set(key, value)),
        save: vi.fn(async () => {}),
        read: () => data,
    };
}

let store = fakeStore();
// The shared handle is what LaunchGate asks, so that is what is stood in for. Mocking the
// plugin underneath leaves AppStore's process-wide cache in the way, handing every case the
// store the first one built.
vi.mock("../../../js/app/services/AppStore", () => ({
    AppStore: { load: vi.fn(async () => store) },
}));

function gate(servers: string[], seed: Record<string, unknown> = {}) {
    store = fakeStore(seed);
    const serverListStore = {
        getServerList: vi.fn(async () => servers.map((server) => ({ server, player: "p" }))),
    };
    return new LaunchGate(serverListStore as never);
}

describe("whether a server is saved", () => {
    it("has none on a fresh install", async () => {
        expect(await gate([]).hasServers()).toBe(false);
    });

    // The intro marker records reading, not having an address.
    it("has none when only the intro marker is set", async () => {
        expect(await gate([], { onboarding_seen: true }).hasServers()).toBe(false);
    });

    it("has one once a server is in the list", async () => {
        expect(await gate(["bvc.example.com"]).hasServers()).toBe(true);
    });
});

describe("LaunchGate.resolve", () => {
    // The escape-hatch logout runs before this read. When it removed the last server, the
    // list is empty here and the launch asks the question.
    it("asks the server question when the list is empty at the time of the read", async () => {
        expect(await gate([]).resolve(none)).toBe("gate");
    });

    it("goes to sign in when a server is saved", async () => {
        expect(await gate(["bvc.example.com"]).resolve(none)).toBe("login");
    });

    // An unreadable list is not evidence of having no server.
    it("goes to sign in when the server list cannot be read", async () => {
        store = fakeStore();
        const broken = new LaunchGate({
            getServerList: vi.fn(async () => {
                throw new Error("store unavailable");
            }),
        } as never);
        expect(await broken.resolve(none)).toBe("login");
    });

    it("goes to sign in when a failed sign-in is waiting, with no saved server", async () => {
        expect(await gate([]).resolve(none, true)).toBe("login");
    });
});

describe("recording that the introduction was read", () => {
    it("records having been read", async () => {
        const fresh = gate([]);
        await fresh.markSeen();
        expect(store.read().get("onboarding_seen")).toBe(true);
        expect(store.save).toHaveBeenCalled();
    });

    /**
     * Losing this costs one repeat of the introduction. Throwing out of the handler that calls
     * it would cost the button press that was leaving the introduction.
     */
    it("does not fail the flow when it cannot be recorded", async () => {
        const fresh = gate([]);
        store.set = vi.fn(async () => {
            throw new Error("store is read-only");
        });
        await expect(fresh.markSeen()).resolves.toBeUndefined();
    });
});
