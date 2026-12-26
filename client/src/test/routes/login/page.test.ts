import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { mockInvoke } from "../../tauri";

const values = new Map<string, unknown>();

vi.mock("../../../js/app/services/AppStore", () => ({
    AppStore: {
        load: async () => ({
            get: async (key: string) => values.get(key),
            set: async (key: string, value: unknown) => void values.set(key, value),
            delete: async (key: string) => void values.delete(key),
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
vi.mock("../../../js/app/analytics", () => ({ default: { track: vi.fn() } }));

import LoginPage from "../../../routes/login/+page.svelte";

const failedCheck = () => ({
    state: "Failed",
    failure: { kind: "NotBvc" },
    detail: "no BVC configuration at that address",
});

describe("login route with no saved server", () => {
    beforeEach(() => {
        values.clear();
        window.history.replaceState({}, "", "/login");
        mockInvoke({
            get_platform_id: () => "test",
            reset_asm: () => null,
            check_server: failedCheck,
        });
    });

    async function answerYes(): Promise<void> {
        await userEvent.click(await screen.findByRole("button", { name: /yes · i have an address/i }));
        await screen.findByLabelText("Server address");
    }

    // "Yes" is easy to press by mistake, and a restart must not be the only way to undo it.
    it("returns to the server check from sign-in", async () => {
        render(LoginPage);
        await answerYes();

        await userEvent.click(screen.getByRole("button", { name: /^back$/i }));

        expect(
            await screen.findByRole("button", { name: /no · or i am not sure/i }),
        ).toBeInTheDocument();
    });

    it("says why sign-in failed, and still offers the way back", async () => {
        render(LoginPage);
        await answerYes();
        await userEvent.type(screen.getByLabelText("Server address"), "play.example.com");
        await userEvent.click(screen.getByRole("button", { name: /sign in with microsoft/i }));

        expect(await screen.findByText(/it is not a BVC server/i)).toBeInTheDocument();
        expect(screen.getByRole("button", { name: /^back$/i })).toBeInTheDocument();
    });

    // A failed sign-in that cold-started the app skips the server check, so the page has to
    // offer the check itself.
    it("shows a stored sign-in failure with the way back to the server check", async () => {
        values.set("login_error", "You are not on this server's list");
        render(LoginPage);

        expect(await screen.findByText(/you are not on this server's list/i)).toBeInTheDocument();
        await userEvent.click(await screen.findByRole("button", { name: /^back$/i }));
        expect(
            await screen.findByRole("button", { name: /yes · i have an address/i }),
        ).toBeInTheDocument();
    });

    it("offers no server check to someone with a saved server", async () => {
        values.set("server_list", [{ server: "https://bvc.example.com", player: "p" }]);
        render(LoginPage);

        await waitFor(() => expect(screen.getByText("v1.0.0")).toBeInTheDocument());
        expect(screen.queryByRole("button", { name: /^back$/i })).not.toBeInTheDocument();
    });
});
