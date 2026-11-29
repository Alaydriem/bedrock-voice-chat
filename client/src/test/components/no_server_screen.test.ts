import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import NoServerScreen from "../../components/login/NoServerScreen.svelte";

function props(overrides: Record<string, unknown> = {}) {
    return {
        ondeal: vi.fn(),
        onnodecraftguide: vi.fn(),
        onguide: vi.fn(),
        oncopyinvite: vi.fn(),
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
        const oncopyinvite = vi.fn();
        render(NoServerScreen, { props: props({ oncopyinvite }) });
        await userEvent.click(screen.getByText(/a friend runs the server/i));
        expect(oncopyinvite).toHaveBeenCalledOnce();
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
