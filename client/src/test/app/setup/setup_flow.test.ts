import type { Store } from "@tauri-apps/plugin-store";
import { describe, expect, it, vi } from "vitest";
import SetupFlow from "../../../js/app/setup/SetupFlow";
import Analytics from "../../../js/app/analytics";

describe("SetupFlow.nextScreen", () => {
    it("starts at the microphone once the choice is made", () => {
        const flow = new SetupFlow();
        flow.hydrate({ usage: true, microphone: false, notifications: false, devices: false });
        expect(flow.nextScreen()).toBe("microphone");
    });

    // Quitting part-way through has to return to where it stopped, not to the start.
    it("resumes at the first incomplete screen", () => {
        const flow = new SetupFlow();
        flow.hydrate({ usage: true, microphone: true, notifications: false, devices: false });
        expect(flow.nextScreen()).toBe("notifications");
    });

    it("skips a completed screen in the middle", () => {
        const flow = new SetupFlow();
        flow.hydrate({ usage: true, microphone: true, notifications: true, devices: false });
        expect(flow.nextScreen()).toBe("devices");
    });

    it("returns null once every screen is done", () => {
        const flow = new SetupFlow();
        flow.hydrate({ usage: true, microphone: true, notifications: true, devices: true });
        expect(flow.nextScreen()).toBeNull();
        expect(flow.isComplete()).toBe(true);
    });

    it("hands back a copy, so a caller cannot mutate its state", () => {
        const flow = new SetupFlow();
        flow.hydrate({ usage: true, microphone: true, notifications: false, devices: false });
        const snapshot = flow.currentState();
        snapshot.notifications = true;
        expect(flow.nextScreen()).toBe("notifications");
    });

    // An install carried forward from a build that predates the rename has no
    // setup_state. It runs setup again, which is cheap because every screen
    // re-checks the OS on arrival.
    it("treats an absent state as nothing completed", () => {
        const flow = new SetupFlow();
        expect(flow.nextScreen()).toBe("usage");
        expect(flow.isComplete()).toBe(false);
    });
});

function storeWith(values: Record<string, unknown>): Store {
    const held = new Map(Object.entries(values));
    return {
        get: async (key: string) => held.get(key),
        set: async (key: string, value: unknown) => void held.set(key, value),
        save: async () => {},
    } as unknown as Store;
}

// The state an install holds when it finished setup with no usage step.
const FINISHED = { microphone: true, notifications: true, devices: true };

describe("SetupFlow usage step", () => {
    it("usage is asked first", async () => {
        const flow = new SetupFlow(storeWith({}));
        await flow.initialize();
        expect(flow.nextScreen()).toBe("usage");
    });

    it("an install with no usage step is asked once", async () => {
        const store = storeWith({ [SetupFlow.STORE_KEY]: FINISHED });
        const flow = new SetupFlow(store);
        await flow.initialize();
        expect(flow.nextScreen()).toBe("usage");

        await flow.completeStep("usage");
        expect(flow.nextScreen()).toBeNull();

        const again = new SetupFlow(store);
        await again.initialize();
        expect(again.nextScreen()).toBeNull();
    });

    it.each([true, false])("does not ask a person whose stored choice is %s", async (choice) => {
        const flow = new SetupFlow(
            storeWith({ [SetupFlow.STORE_KEY]: FINISHED, telemetry: choice }),
        );
        await flow.initialize();
        expect(flow.nextScreen()).toBeNull();
        expect(flow.currentState().usage).toBe(true);
    });
});

describe("SetupFlow completion report", () => {
    async function run(store: Store, steps: ("usage" | "microphone" | "notifications" | "devices")[]) {
        const track = vi.spyOn(Analytics, "track").mockImplementation(() => {});
        const flow = new SetupFlow(store);
        await flow.initialize();
        for (const step of steps) await flow.completeStep(step);
        flow.reportCompletion();
        const calls = track.mock.calls.map((call) => call[0]);
        track.mockRestore();
        return calls;
    }

    it("a new desktop install reports it once", async () => {
        const calls = await run(storeWith({}), [
            "usage",
            "microphone",
            "notifications",
            "devices",
        ]);
        expect(calls).toEqual(["OnboardingCompleted"]);
    });

    // A phone clears the device step on arrival, before the choice.
    it("a new mobile install reports it once", async () => {
        const calls = await run(storeWith({}), [
            "devices",
            "usage",
            "microphone",
            "notifications",
        ]);
        expect(calls).toEqual(["OnboardingCompleted"]);
    });

    it("an install that only had to answer the usage step does not report it again", async () => {
        const calls = await run(storeWith({ [SetupFlow.STORE_KEY]: FINISHED }), ["usage"]);
        expect(calls).toEqual([]);
    });
});
