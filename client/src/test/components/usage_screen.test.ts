import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { openUrl } from "@tauri-apps/plugin-opener";
import UsageScreen from "../../components/setup/UsageScreen.svelte";
import HelpLinks from "../../js/app/HelpLinks";
import { invokeCalls, mockInvoke } from "../tauri";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(async () => {}) }));

function show() {
    const oncontinue = vi.fn();
    render(UsageScreen, { props: { step: 1, total: 4, oncontinue } });
    return {
        oncontinue,
        toggle: screen.getByRole("switch", { name: "Send anonymous usage" }),
        next: screen.getByRole("button", { name: /continue/i }),
    };
}

describe("UsageScreen", () => {
    it("the toggle starts selected", () => {
        const { toggle } = show();
        expect(toggle).toHaveAttribute("aria-checked", "true");
        expect(screen.getByText("SHARING IS ON")).toBeInTheDocument();
        expect(screen.getByText("01 / 04")).toBeInTheDocument();
    });

    it("Continue without a change turns usage on", async () => {
        mockInvoke({ set_telemetry: () => null });
        const { next, oncontinue } = show();
        await userEvent.click(next);
        expect(invokeCalls()).toEqual([{ cmd: "set_telemetry", args: { value: true } }]);
        expect(oncontinue).toHaveBeenCalledOnce();
    });

    it("Continue with the toggle off turns usage off", async () => {
        mockInvoke({ set_telemetry: () => null });
        const { toggle, next, oncontinue } = show();
        await userEvent.click(toggle);
        expect(screen.getByText("SHARING IS OFF")).toBeInTheDocument();
        await userEvent.click(next);
        expect(invokeCalls()).toEqual([{ cmd: "set_telemetry", args: { value: false } }]);
        expect(oncontinue).toHaveBeenCalledOnce();
    });

    it("a press on the card text changes the toggle once", async () => {
        const { toggle } = show();
        await userEvent.click(screen.getByText("Send anonymous usage"));
        expect(toggle).toHaveAttribute("aria-checked", "false");
    });

    it("says when the choice is not saved, keeps the toggle and tries again", async () => {
        mockInvoke({
            set_telemetry: () => {
                throw new Error("disk full");
            },
        });
        const { toggle, next, oncontinue } = show();
        await userEvent.click(toggle);
        await userEvent.click(next);

        expect(screen.getByRole("alert")).toHaveTextContent("Your choice could not be saved.");
        expect(toggle).toHaveAttribute("aria-checked", "false");
        expect(oncontinue).not.toHaveBeenCalled();

        mockInvoke({ set_telemetry: () => null });
        await userEvent.click(next);
        expect(oncontinue).toHaveBeenCalledOnce();
    });

    it("opens the privacy notice in the browser", async () => {
        show();
        await userEvent.click(screen.getByRole("button", { name: "Privacy notice" }));
        expect(openUrl).toHaveBeenCalledWith(HelpLinks.PRIVACY);
    });
});
