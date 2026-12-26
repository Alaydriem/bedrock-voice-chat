import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, waitFor } from "@testing-library/svelte";
import { error as logError } from "@charlesportwoodii/tauri-plugin-curia";

import { mockInvoke } from "../../tauri";

const boot = vi.hoisted(() => ({ initialize: vi.fn(), showPreloader: vi.fn() }));

vi.mock("../../../js/app/dashboard.ts", () => ({
    default: class {
        initialize = boot.initialize;
        showPreloader = boot.showPreloader;
        async cleanup(): Promise<void> {}
    },
}));

import DashboardLayout from "../../../routes/dashboard/+layout.svelte";

describe("dashboard start that throws", () => {
    let replace: ReturnType<typeof vi.spyOn>;

    beforeEach(() => {
        boot.initialize.mockReset();
        boot.showPreloader.mockReset();
        vi.mocked(logError).mockClear();
        mockInvoke(new Proxy({}, { get: () => () => undefined }));
        replace = vi.spyOn(window.location, "replace").mockImplementation(() => {});
    });

    afterEach(() => {
        replace.mockRestore();
    });

    it("goes to an error screen and leaves the overlay up over the redirect", async () => {
        boot.initialize.mockRejectedValue(new Error("reset_asm refused"));

        render(DashboardLayout);

        await waitFor(() => expect(replace).toHaveBeenCalledWith("/error?code=BOOT01"));
        expect(boot.showPreloader).not.toHaveBeenCalled();
    });

    it("logs the cause", async () => {
        boot.initialize.mockRejectedValue(new Error("reset_asm refused"));

        render(DashboardLayout);

        await waitFor(() =>
            expect(logError).toHaveBeenCalledWith(
                "dashboard failed to start",
                expect.objectContaining({ error: "Error: reset_asm refused" }),
            ),
        );
    });
});
