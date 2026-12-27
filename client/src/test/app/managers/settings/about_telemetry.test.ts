import { get } from "svelte/store";
import { describe, expect, it } from "vitest";
import { AboutManager } from "../../../../js/app/managers/settings/AboutManager";
import { invokeCalls, mockInvoke } from "../../../tauri";

const fail = () => {
    throw new Error("disk full");
};

// A manager whose switch has been read from the backend.
async function manager(stored: boolean): Promise<AboutManager> {
    mockInvoke({ get_telemetry: () => stored, set_telemetry: () => null, track_event: () => null });
    const about = new AboutManager();
    if (stored) await about.handleTelemetryToggle();
    return about;
}

function tracked(): unknown[] {
    return invokeCalls()
        .filter((call) => call.cmd === "track_event")
        .map((call) => (call.args as { data: unknown }).data);
}

describe("AboutManager usage switch", () => {
    it.each([true, false])(
        "shows the real value %s and a message when the save fails",
        async (real) => {
            const about = await manager(!real);
            mockInvoke({ set_telemetry: fail, get_telemetry: () => real, track_event: () => null });

            await about.handleTelemetryToggle();

            expect(get(about.telemetry)).toBe(real);
            expect(get(about.telemetryError)).toBe("Your choice could not be saved. Try again.");
        },
    );

    it("goes back to the value from before the press when it cannot be read", async () => {
        const about = await manager(true);
        mockInvoke({ set_telemetry: fail, get_telemetry: fail, track_event: () => null });

        await about.handleTelemetryToggle();

        expect(get(about.telemetry)).toBe(true);
    });

    it("drops the message at the next try", async () => {
        const about = await manager(false);
        mockInvoke({ set_telemetry: fail, get_telemetry: () => false, track_event: () => null });
        await about.handleTelemetryToggle();

        mockInvoke({ set_telemetry: () => null, track_event: () => null });
        await about.handleTelemetryToggle();

        expect(get(about.telemetryError)).toBe("");
        expect(get(about.telemetry)).toBe(true);
    });

    it("counts turning on, and sends no event for turning off", async () => {
        const about = await manager(false);

        await about.handleTelemetryToggle();
        expect(tracked()).toEqual([{ enabled: 1 }]);

        mockInvoke({ set_telemetry: () => null, track_event: () => null });
        await about.handleTelemetryToggle();
        expect(tracked()).toEqual([]);
    });
});
