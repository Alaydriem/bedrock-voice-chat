import { sendFeedback } from "@sentry/browser";
import { SentryManager } from "../../sentry";
import type { FeedbackKind } from "../../bindings/FeedbackKind";

export class FeedbackManager {
    /**
     * Resolves true once the report has been accepted, and false for anything else: blank
     * text, no error reporting in this build, a refusal, no network or no answer.
     */
    async send(kind: FeedbackKind, message: string, errorCode?: string): Promise<boolean> {
        const text = message.trim();
        if (!text || !SentryManager.isAvailable()) return false;

        const tags: Record<string, string> = { feedback_kind: kind };
        if (errorCode) tags.error_code = errorCode;

        try {
            // The tags travel in the capture context, which applies to this event only. The
            // URL is the path alone, because a query string can name the server.
            await sendFeedback(
                { message: text, url: window.location.pathname },
                { includeReplay: false, captureContext: { tags } },
            );
            return true;
        } catch {
            return false;
        }
    }
}
