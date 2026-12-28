import type * as Browser from "@sentry/browser";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../tauri";

const init = vi.fn();
const captureMessage = vi.fn();
vi.mock("@sentry/browser", () => ({
    init,
    captureMessage,
    setTags: vi.fn(),
    setUser: vi.fn(),
    setContext: vi.fn(),
    captureException: vi.fn(),
}));

const { SentryManager } = await import("../../js/sentry");

describe("SentryManager.warning follows the usage switch", () => {
    beforeEach(() => captureMessage.mockClear());

    it("sends while the switch is on", async () => {
        mockInvoke({ get_telemetry: () => true });
        await SentryManager.warning("stalled");

        expect(captureMessage).toHaveBeenCalledWith("stalled", "warning");
    });

    it("sends nothing while the switch is off", async () => {
        mockInvoke({ get_telemetry: () => false });
        await SentryManager.warning("stalled");

        expect(captureMessage).not.toHaveBeenCalled();
    });

    it("sends nothing when the switch cannot be read", async () => {
        mockInvoke({
            get_telemetry: () => {
                throw new Error("no backend");
            },
        });
        await SentryManager.warning("stalled");

        expect(captureMessage).not.toHaveBeenCalled();
    });
});

describe("SentryManager.initialize", () => {
    it("drops the session integration and keeps the other defaults", async () => {
        mockInvoke({
            get_app_info: () => ({ app_version: "1.0.0", build_number: "0" }),
            get_platform_id: () => "test",
            get_device_info: () => null,
        });
        vi.stubEnv("SENTRY_DSN", "http://fake@127.0.0.1:9/1");
        SentryManager.initialize();
        vi.unstubAllEnvs();

        const { getDefaultIntegrations } =
            await vi.importActual<typeof Browser>("@sentry/browser");
        const defaults = getDefaultIntegrations({});
        const kept = init.mock.calls[0][0].integrations(defaults) as { name: string }[];

        const names = defaults.map((i) => i.name);
        expect(names).toContain("BrowserSession");
        expect(kept.map((i) => i.name)).toEqual(names.filter((n) => n !== "BrowserSession"));
    });

    it("keeps page changes and requests in the trail, and no clicks or console lines", async () => {
        mockInvoke({
            get_app_info: () => ({ app_version: "1.0.0", build_number: "0" }),
            get_platform_id: () => "test",
            get_device_info: () => null,
        });
        vi.stubEnv("SENTRY_DSN", "http://fake@127.0.0.1:9/1");
        init.mockClear();
        SentryManager.initialize();
        vi.unstubAllEnvs();

        const { beforeBreadcrumb } = init.mock.calls[0][0];

        for (const category of ["ui.click", "ui.input", "console"]) {
            expect(beforeBreadcrumb({ category, message: "Adjust Steve" })).toBeNull();
        }
        for (const category of ["navigation", "fetch", "xhr"]) {
            const entry = { category };
            expect(beforeBreadcrumb(entry)).toBe(entry);
        }
    });
});
