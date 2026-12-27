import { fireEvent, render, waitFor } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

const sendFeedback = vi.fn();
vi.mock("@sentry/browser", () => ({ sendFeedback }));

const { default: FeedbackDialog } = await import("../../components/feedback/FeedbackDialog.svelte");
const { SentryManager } = await import("../../js/sentry");

function mount(props: Record<string, unknown> = {}) {
    const onclose = vi.fn();
    const host = document.createElement("div");
    document.body.append(host);
    const rendered = render(FeedbackDialog as never, {
        target: host,
        props: { open: true, onclose, ...props },
    } as never);
    const button = (label: string) =>
        [...host.querySelectorAll<HTMLButtonElement>("button")].find(
            (b) => b.textContent?.trim() === label,
        );
    const box = () => host.querySelector("textarea")!;
    return {
        host,
        rendered,
        onclose,
        button,
        box,
        text: () => host.textContent ?? "",
        type: (value: string) => fireEvent.input(box(), { target: { value } }),
    };
}

describe("FeedbackDialog", () => {
    beforeEach(() => {
        document.body.innerHTML = "";
        sendFeedback.mockReset();
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(true);
    });

    it("disables Send for blank text", async () => {
        const view = mount();
        expect(view.button("Send")!.disabled).toBe(true);

        await view.type("   ");
        expect(view.button("Send")!.disabled).toBe(true);

        await view.type("It broke");
        expect(view.button("Send")!.disabled).toBe(false);
    });

    it("limits the message to 2,000 characters", () => {
        expect(mount().box().maxLength).toBe(2000);
    });

    it("keeps the text after a failure", async () => {
        sendFeedback.mockRejectedValue("offline");
        const view = mount();
        await view.type("It broke");

        await fireEvent.click(view.button("Send")!);

        await waitFor(() =>
            expect(view.host.querySelector('[role="alert"]')?.textContent).toContain("That didn't send."),
        );
        expect(view.box().value).toBe("It broke");
        expect(view.button("Send")!.disabled).toBe(false);
    });

    it("ignores a second press while sending", async () => {
        let finish: (id: string) => void = () => {};
        sendFeedback.mockReturnValue(new Promise<string>((resolve) => (finish = resolve)));
        const view = mount();
        await view.type("It broke");

        const send = view.button("Send")!;
        await fireEvent.click(send);
        await fireEvent.click(send);
        expect(sendFeedback).toHaveBeenCalledTimes(1);

        finish("abc");
        await waitFor(() => expect(view.text()).toContain("Thank you for your feedback."));
    });

    it("says it is sending and keeps focus in the dialog while it waits", async () => {
        let finish: (id: string) => void = () => {};
        sendFeedback.mockReturnValue(new Promise<string>((resolve) => (finish = resolve)));
        const view = mount();
        await view.type("It broke");
        const send = view.button("Send")!;

        await fireEvent.click(send);

        expect(send.textContent?.trim()).toBe("Sending");
        expect(view.host.querySelector('[role="status"]')?.textContent).toContain("Sending");
        expect(send.disabled).toBe(false);
        expect(send.getAttribute("aria-disabled")).toBe("true");
        expect(document.activeElement).toBe(send);

        finish("abc");
        await waitFor(() => expect(view.text()).toContain("Thank you for your feedback."));
    });

    it.each(["Cancel", "Escape"])(
        "gives focus back to the control that opened it, on %s",
        async (how) => {
            const opener = document.createElement("button");
            document.body.append(opener);
            opener.focus();
            const view = mount({ open: false });
            await view.rendered.rerender({ open: true } as never);
            await waitFor(() => expect(document.activeElement).toBe(view.box()));

            if (how === "Cancel") await fireEvent.click(view.button("Cancel")!);
            else await fireEvent.keyDown(window, { key: "Escape" });

            expect(document.activeElement).toBe(opener);
        },
    );

    it("announces a thank you and offers only Done", async () => {
        sendFeedback.mockResolvedValue("abc");
        const view = mount();
        await view.type("It broke");

        await fireEvent.click(view.button("Send")!);

        await waitFor(() =>
            expect(view.host.querySelector('[role="status"]')?.textContent?.trim()).toBe(
                "Thank you for your feedback.",
            ),
        );
        expect([...view.host.querySelectorAll("button")].map((b) => b.textContent?.trim())).toEqual(
            ["Done"],
        );
    });

    it("closes on Escape and from its close button, keeping a draft", async () => {
        const view = mount();
        await view.type("Half written");

        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        await fireEvent.click(view.button("Cancel")!);
        expect(view.onclose).toHaveBeenCalledTimes(2);

        await view.rendered.rerender({ open: false } as never);
        await view.rendered.rerender({ open: true } as never);
        expect(view.box().value).toBe("Half written");
    });

    it("moves focus into itself when it opens", async () => {
        const view = mount({ open: false });
        await view.rendered.rerender({ open: true } as never);

        await waitFor(() => expect(document.activeElement).toBe(view.box()));
    });

    it("names the error code that goes with the message", () => {
        expect(mount({ errorCode: "CONN01" }).text()).toContain("CONN01");
    });

    it("never offers a rating or store link", async () => {
        sendFeedback.mockResolvedValue("abc");
        const view = mount();
        const clean = () => {
            expect(view.text()).not.toMatch(/\b(rate|rating|stars?|app store|play store)\b/i);
            expect(view.host.querySelector("a, input[type='email']")).toBeNull();
        };
        clean();

        await view.type("Love it");
        await fireEvent.click(view.button("Send")!);
        await waitFor(() => expect(view.text()).toContain("Thank you for your feedback."));
        clean();
    });
});
