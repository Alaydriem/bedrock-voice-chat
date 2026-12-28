import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../tauri";

vi.mock("../../../js/app/services/AppStore", () => ({
    AppStore: {
        load: async () => ({
            get: async () => null,
            set: async () => {},
            delete: async () => {},
            save: async () => {},
            onKeyChange: async () => () => {},
        }),
    },
}));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "1.0.0" }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: async () => {} }));
vi.mock("@tauri-apps/plugin-os", () => ({
    platform: () => "windows",
    type: () => "windows",
    locale: async () => "en-US",
}));

import ErrorPage from "../../../routes/error/+page.svelte";
import { SentryManager } from "../../../js/sentry";

const pill = () => screen.queryByRole("button", { name: /send feedback/i });

async function show(query: string): Promise<void> {
    window.history.replaceState({}, "", `/error?${query}`);
    render(ErrorPage);
    await screen.findByText("1.0.0", { exact: false });
}

describe("error route", () => {
    beforeEach(() => {
        mockInvoke({
            get_platform_id: () => "test",
            stop_audio_device: () => null,
            stop_network_stream: () => null,
        });
    });

    afterEach(() => vi.restoreAllMocks());

    it("an error screen passes its code to the form", async () => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(true);
        await show("code=TEST-0000");
        expect(screen.queryByRole("dialog")).toBeNull();

        await userEvent.click(await screen.findByRole("button", { name: /send feedback/i }));

        expect(screen.getByRole("dialog")).toHaveTextContent(
            "The error code TEST-0000 goes with it.",
        );
    });

    it("keeps the draft when the form is closed and opened again", async () => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(true);
        await show("code=TEST-0000");
        await userEvent.click(await screen.findByRole("button", { name: /send feedback/i }));
        await userEvent.type(screen.getByRole("textbox"), "half a thought");
        await userEvent.click(screen.getByRole("button", { name: /^cancel$/i }));

        await userEvent.click(pill()!);

        expect(screen.getByRole("textbox")).toHaveValue("half a thought");
    });

    it("offers feedback when error reporting starts just after the screen mounts", async () => {
        const available = vi.spyOn(SentryManager, "isAvailable").mockReturnValue(false);
        window.history.replaceState({}, "", "/error?code=TEST-0000");
        render(ErrorPage);
        available.mockReturnValue(true);

        await waitFor(() => expect(pill()).not.toBeNull());
    });

    it("no Sentry key hides the error screen entry", async () => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(false);
        await show("code=TEST-0000");
        await screen.findByText("Still stuck?");

        expect(pill()).toBeNull();
    });

    it.each([
        ["code=UPD01&version=9.9.9", "Update Available"],
        ["code=VER01", "Client Update Required"],
    ])("the update screen %s has no feedback entry", async (query, title) => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(true);
        mockInvoke({
            get_platform_id: () => "test",
            stop_audio_device: () => null,
            stop_network_stream: () => null,
            check_for_updates: () => null,
        });
        await show(query);
        await screen.findByText(title);

        expect(pill()).toBeNull();
    });

    // Until the code is read the screen shows the catch-all, which may not be where it ends.
    it("offers nothing before the error code is known", async () => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(true);
        mockInvoke({ get_platform_id: () => new Promise(() => {}) });
        await show("code=UPD01&version=9.9.9");

        expect(pill()).toBeNull();
    });
});
