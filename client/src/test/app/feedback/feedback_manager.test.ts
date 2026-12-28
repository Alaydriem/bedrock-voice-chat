import { beforeEach, describe, expect, it, vi } from "vitest";

const sendFeedback = vi.fn();
vi.mock("@sentry/browser", () => ({ sendFeedback }));

const { FeedbackManager } = await import("../../../js/app/feedback/FeedbackManager");
const { SentryManager } = await import("../../../js/sentry");

describe("FeedbackManager", () => {
    beforeEach(() => {
        sendFeedback.mockReset();
        sendFeedback.mockResolvedValue("abc");
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(true);
        window.history.replaceState({}, "", "/dashboard?server=secret.example.com#frag");
    });

    it("sends the kind and error code as tags", async () => {
        await expect(new FeedbackManager().send("idea", "  More groups  ", "CONN01")).resolves.toBe(true);

        expect(sendFeedback).toHaveBeenCalledTimes(1);
        const [params, hint] = sendFeedback.mock.calls[0];
        expect(params).toEqual({ message: "More groups", url: "/dashboard" });
        expect(hint).toEqual({
            includeReplay: false,
            captureContext: { tags: { feedback_kind: "idea", error_code: "CONN01" } },
        });
    });

    it("sends no error code tag when there is no code", async () => {
        await new FeedbackManager().send("working", "Great");

        expect(sendFeedback.mock.calls[0][1].captureContext.tags).toEqual({ feedback_kind: "working" });
    });

    it("returns false when the send is rejected", async () => {
        sendFeedback.mockRejectedValue("Unable to send feedback.");

        await expect(new FeedbackManager().send("problem", "Broken")).resolves.toBe(false);
    });

    it("sends nothing for blank text", async () => {
        await expect(new FeedbackManager().send("problem", "   ")).resolves.toBe(false);
        expect(sendFeedback).not.toHaveBeenCalled();
    });

    it("sends nothing when error reporting is not set up", async () => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(false);

        await expect(new FeedbackManager().send("problem", "Broken")).resolves.toBe(false);
        expect(sendFeedback).not.toHaveBeenCalled();
    });
});

describe("SentryManager.isAvailable", () => {
    it("is false until a DSN is set and initialize has run", () => {
        vi.stubEnv("SENTRY_DSN", "");
        SentryManager.initialize();

        expect(SentryManager.isAvailable()).toBe(false);
        vi.unstubAllEnvs();
    });
});
