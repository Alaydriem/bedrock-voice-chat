import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import NoServerScreen from "../../components/login/NoServerScreen.svelte";

function props(overrides: Record<string, unknown> = {}) {
    return {
        ondeal: vi.fn(),
        onnodecraftguide: vi.fn(),
        onguide: vi.fn(),
        oncopyinvite: vi.fn(async () => true),
        onback: vi.fn(),
        onsignin: vi.fn(),
        ...overrides,
    };
}

describe("NoServerScreen", () => {
    // Most people who arrive here want a server, not an install guide.
    it("leads with the Nodecraft server", () => {
        render(NoServerScreen, { props: props() });
        expect(screen.getAllByRole("button")[0]).toHaveAccessibleName(
            /get a minecraft server with bvc/i,
        );
    });

    it("opens the referral link from the main button", async () => {
        const ondeal = vi.fn();
        render(NoServerScreen, { props: props({ ondeal }) });
        await userEvent.click(screen.getByRole("button", { name: /get a minecraft server with bvc/i }));
        expect(ondeal).toHaveBeenCalledOnce();
    });

    // A Lite server stops when nobody plays, and BVC stops with it.
    it("says a Pro server is needed", () => {
        render(NoServerScreen, { props: props() });
        expect(screen.getByText(/order a pro server/i)).toBeInTheDocument();
    });

    it("names the dedicated IP in lower case", () => {
        render(NoServerScreen, { props: props() });
        expect(screen.getByText(/Pro plan and its dedicated IP/)).toBeInTheDocument();
    });

    // The last step is where the Nodecraft path ends. Without a way to sign in from it, the
    // screen has only Back and the footbar.
    it("signs in from the last step", async () => {
        const onsignin = vi.fn();
        render(NoServerScreen, { props: props({ onsignin }) });
        await userEvent.click(screen.getByRole("button", { name: /^sign in$/i }));
        expect(onsignin).toHaveBeenCalledOnce();
        expect(screen.getByText(/share it with your friends/i)).toBeInTheDocument();
    });

    // The two other routes are the alternative to the Nodecraft steps. The OR rule sits
    // between the steps and the pair, and the pair sits side by side.
    it("puts OR above the two other routes", () => {
        const { container } = render(NoServerScreen, { props: props() });
        const choices = container.querySelector(".rad-choices")!;
        expect(choices).toHaveClass("rad-choices--split");
        expect(choices.children).toHaveLength(2);
        const rule = choices.previousElementSibling!;
        expect(rule).toHaveAttribute("role", "separator");
        expect(rule).toHaveTextContent(/^or$/i);
    });

    // The pill is the step's action, so it sits at the end of the row, not under the note.
    it("puts the Nodecraft guide pill in its own column of step 2", () => {
        render(NoServerScreen, { props: props() });
        const pill = screen.getByRole("button", { name: /nodecraft guide/i });
        const step = pill.parentElement!;
        expect(step).toHaveClass("rad-step", "rad-step--action");
        expect(step.lastElementChild).toBe(pill);
    });

    it("links the Nodecraft guide", async () => {
        const onnodecraftguide = vi.fn();
        render(NoServerScreen, { props: props({ onnodecraftguide }) });
        await userEvent.click(screen.getByRole("button", { name: /nodecraft guide/i }));
        expect(onnodecraftguide).toHaveBeenCalledOnce();
    });

    it("keeps the install guide for someone hosting it themselves", async () => {
        const onguide = vi.fn();
        render(NoServerScreen, { props: props({ onguide }) });
        await userEvent.click(screen.getByText(/your own server/i));
        expect(onguide).toHaveBeenCalledOnce();
    });

    it("copies an invite when the friend route is taken", async () => {
        const oncopyinvite = vi.fn(async () => true);
        render(NoServerScreen, { props: props({ oncopyinvite }) });
        await userEvent.click(screen.getByText(/a friend runs the server/i));
        expect(oncopyinvite).toHaveBeenCalledOnce();
    });

    // The copy happens out of sight. Without a change on the card, the click looks dead.
    it("shows that the message was copied", async () => {
        render(NoServerScreen, { props: props({ oncopyinvite: vi.fn(async () => true) }) });
        const card = screen.getByText(/a friend runs the server/i).closest("button")!;
        await userEvent.click(card);
        expect(await screen.findByText(/copied ✓/i)).toBeInTheDocument();
        expect(card).toHaveClass("is-done");
    });

    it("says so when the message could not be copied", async () => {
        render(NoServerScreen, { props: props({ oncopyinvite: vi.fn(async () => false) }) });
        await userEvent.click(screen.getByText(/a friend runs the server/i));
        expect(await screen.findByText(/could not copy/i)).toBeInTheDocument();
    });

    it("returns to Copy message after a few seconds", async () => {
        vi.useFakeTimers({ shouldAdvanceTime: true });
        try {
            render(NoServerScreen, { props: props({ oncopyinvite: vi.fn(async () => true) }) });
            await userEvent.click(screen.getByText(/a friend runs the server/i));
            await screen.findByText(/copied ✓/i);
            await vi.advanceTimersByTimeAsync(3000);
            expect(screen.getByText(/copy message →/i)).toBeInTheDocument();
        } finally {
            vi.useRealTimers();
        }
    });

    it("goes back to the server question", async () => {
        const onback = vi.fn();
        render(NoServerScreen, { props: props({ onback }) });
        await userEvent.click(screen.getByRole("button", { name: /^back$/i }));
        expect(onback).toHaveBeenCalledOnce();
    });

    // Someone who got here by mistake, or who found an address meanwhile, must not be
    // stuck.
    it("keeps a way back to sign in", async () => {
        const onsignin = vi.fn();
        render(NoServerScreen, { props: props({ onsignin }) });
        await userEvent.click(screen.getByRole("button", { name: /i have an address/i }));
        expect(onsignin).toHaveBeenCalledOnce();
    });

    it("shows no ring", () => {
        const { container } = render(NoServerScreen, { props: props() });
        expect(container.querySelector("canvas[data-rad-ring]")).toBeNull();
    });
});
