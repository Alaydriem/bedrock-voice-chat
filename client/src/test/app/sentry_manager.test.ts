import { afterEach, describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../tauri";

const init = vi.fn();
vi.mock("@sentry/browser", () => ({
    init,
    setTags: vi.fn(),
    setUser: vi.fn(),
    setContext: vi.fn(),
    captureException: vi.fn(),
}));

const { SentryManager } = await import("../../js/sentry");

// The flag lasts as long as the module, so these run in order: unset first.
describe("SentryManager.isAvailable", () => {
    afterEach(() => vi.unstubAllEnvs());

    it("is false before initialize", () => {
        expect(SentryManager.isAvailable()).toBe(false);
    });

    it("stays false with no DSN", () => {
        vi.stubEnv("SENTRY_DSN", "");
        SentryManager.initialize();

        expect(init).not.toHaveBeenCalled();
        expect(SentryManager.isAvailable()).toBe(false);
    });

    it("is true after initialize with a DSN", () => {
        mockInvoke({
            get_app_info: () => ({ app_version: "1.0.0", build_number: "0" }),
            get_platform_id: () => "test",
            get_device_info: () => null,
        });
        vi.stubEnv("SENTRY_DSN", "http://fake@127.0.0.1:9/1");
        SentryManager.initialize();

        expect(SentryManager.isAvailable()).toBe(true);
    });
});
