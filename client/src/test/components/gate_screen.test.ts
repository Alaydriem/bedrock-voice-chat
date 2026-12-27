import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import GateScreen from "../../components/login/GateScreen.svelte";
import InviteMessage from "../../js/app/login/InviteMessage";

const base = { onintro: vi.fn(), appVersion: "1.0.0" };

describe("GateScreen", () => {
    // The one question #222 exists to ask, and both answers must lead somewhere.
    it("asks whether a server already exists", () => {
        render(GateScreen, { props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() } });
        expect(screen.getByText(/is a bvc server already set up/i)).toBeInTheDocument();
    });

    it("says what BVC needs before asking", () => {
        const { container } = render(GateScreen, {
            props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        expect(container.textContent).toMatch(
            /Minecraft server or a Realm, plus BVC server\. Bedrock Voice Chat does not run on local worlds\./,
        );
        expect(container.textContent).not.toMatch(/supported/i);
        expect(screen.getAllByRole("button")).toHaveLength(3);
    });

    it("routes someone with an address to sign in", async () => {
        const onhaveserver = vi.fn();
        render(GateScreen, { props: { ...base, onhaveserver, onnoserver: vi.fn() } });
        await userEvent.click(screen.getByText(/someone already set it up/i));
        expect(onhaveserver).toHaveBeenCalledOnce();
    });

    it("routes someone with nothing somewhere rather than nowhere", async () => {
        const onnoserver = vi.fn();
        render(GateScreen, { props: { ...base, onhaveserver: vi.fn(), onnoserver } });
        await userEvent.click(screen.getByText(/nobody has set it up yet/i));
        expect(onnoserver).toHaveBeenCalledOnce();
    });

    // Two answers and "What is BVC?". Nothing else to press.
    it("offers both answers and no dead end", () => {
        render(GateScreen, { props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() } });
        expect(screen.getAllByRole("button")).toHaveLength(3);
    });

    it("tells someone with no server where to get one", () => {
        render(GateScreen, { props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() } });
        expect(screen.getByText(/run bvc on nodecraft/i)).toBeInTheDocument();
        expect(screen.getByText(/get a server →/i)).toBeInTheDocument();
    });

    it("opens the introduction from What is BVC?", async () => {
        const onintro = vi.fn();
        render(GateScreen, {
            props: { ...base, onintro, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        await userEvent.click(screen.getByRole("button", { name: /what is bvc\?/i }));
        expect(onintro).toHaveBeenCalledOnce();
    });

    // A 360x640 phone has about 520px between the bars. The heading takes its phone size
    // from a class, which an inline font-size would override.
    it("sizes its heading with a class that has a phone size", () => {
        const { container } = render(GateScreen, {
            props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        const heading = container.querySelector("h2")!;
        expect(heading).toHaveClass("rad-display--gate");
        expect(heading.getAttribute("style") ?? "").not.toMatch(/font-size/);
    });

    // The "Yes" note repeats the question's note. The "No" note is the Nodecraft offer.
    it("drops only the Yes note on phones", () => {
        render(GateScreen, { props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() } });
        expect(screen.getByText(/sign in with the microsoft account/i)).toHaveClass(
            "rad-choice__note--desktop-only",
        );
        expect(screen.getByText(/run bvc on nodecraft/i)).not.toHaveClass(
            "rad-choice__note--desktop-only",
        );
    });

    // On a phone the ring pane stacks above the answers and pushes "No" below the fold.
    it("marks its ring pane to be hidden on phones", () => {
        const { container } = render(GateScreen, {
            props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        expect(container.querySelector(".rad-split")).toHaveClass("rad-split--no-visual-on-phone");
    });

    // The ring previews the answer being considered, which is the only feedback either
    // option gives. `lock` while the question is still open.
    it("holds the ring neutral until an answer is considered", () => {
        const { container } = render(GateScreen, {
            props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        expect(container.querySelector("canvas[data-rad-ring]")).toHaveAttribute(
            "data-rad-ring",
            "lock",
        );
    });

    it("brings the ring to life over the answer that has a server", async () => {
        const { container } = render(GateScreen, {
            props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        await userEvent.hover(screen.getByText(/someone already set it up/i));
        await waitFor(() =>
            expect(container.querySelector("canvas[data-rad-ring]")).toHaveAttribute(
                "data-rad-ring",
                "live",
            ),
        );
    });

    // A count of dots means nothing before sign-in. The caption says what the answer leads to.
    it("says your friends are waiting over the answer that has a server", async () => {
        render(GateScreen, { props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() } });
        await userEvent.hover(screen.getByText(/someone already set it up/i));
        expect(screen.getByText(/your friends are waiting/i)).toBeInTheDocument();
        expect(screen.queryByText(/in earshot/i)).toBeNull();
    });

    it("says set up your own over the answer that has no server", async () => {
        render(GateScreen, { props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() } });
        await userEvent.hover(screen.getByText(/nobody has set it up yet/i));
        expect(screen.getByText(/^set up your own$/i)).toBeInTheDocument();
        expect(screen.queryByText(/nobody in range/i)).toBeNull();
    });

    // Polled rather than asserted immediately: the ring decays into `empty` over
    // several frames instead of cutting, so the state arrives a moment after the
    // pointer does. Asserting on the next tick would pass or fail on timing.
    it("decays the ring to empty over the answer that has none", async () => {
        const { container } = render(GateScreen, {
            props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        await userEvent.hover(screen.getByText(/nobody has set it up yet/i));
        await waitFor(() =>
            expect(container.querySelector("canvas[data-rad-ring]")).toHaveAttribute(
                "data-rad-ring",
                "empty",
            ),
        );
    });

    // Hover is not available to a keyboard user, and the ring is the feedback.
    it("previews the answer on focus as well as hover", async () => {
        const { container } = render(GateScreen, {
            props: { ...base, onhaveserver: vi.fn(), onnoserver: vi.fn() },
        });
        await userEvent.tab();
        await waitFor(() =>
            expect(container.querySelector("canvas[data-rad-ring]")).toHaveAttribute(
                "data-rad-ring",
                "live",
            ),
        );
    });
});

describe("InviteMessage", () => {
    // A bare link gets ignored. This is written to be forwarded verbatim to someone
    // who has never heard of BVC.
    it("says what is being asked for, how long it takes, and what to send back", () => {
        expect(InviteMessage.TEXT).toMatch(/proximity voice chat/i);
        expect(InviteMessage.TEXT).toMatch(/fifteen minutes/i);
        expect(InviteMessage.TEXT).toMatch(/bedrockvoicechat\.com\/wiki/);
        expect(InviteMessage.TEXT).toMatch(/send me the server address/i);
    });

    // The friend who runs the server may not have one yet either.
    it("offers the Nodecraft referral link", () => {
        expect(InviteMessage.TEXT).toMatch(/nodecraft\.com\/r\/alaydriem/);
    });
});
