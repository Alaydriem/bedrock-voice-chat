import { invoke } from "@tauri-apps/api/core";
import type { WebErrorReport } from "../../bindings/WebErrorReport";

/**
 * Hands every error that nothing caught to the Rust side.
 *
 * Never throws, and never reports its own failure: that would raise the next report.
 */
export class WebErrorReporter {
    private static readonly LIMIT = 20;
    private static readonly WINDOW_MS = 60_000;
    // Notices that the browser raises as errors and nobody can act on. The Sentry SDK
    // skips these by default, so both services hear the same errors.
    private static readonly NOTICES: readonly RegExp[] = [
        /^Script error\.?$/,
        /^ResizeObserver loop completed with undelivered notifications.$/,
        // Android WebView.
        /^Java exception was raised during method invocation$/,
    ];

    private sentAt: number[] = [];

    private readonly onError = (event: ErrorEvent): void => {
        this.report(event.error ?? event.message, "Error");
    };

    private readonly onRejection = (event: PromiseRejectionEvent): void => {
        this.report(event.reason, "UnhandledRejection");
    };

    start(): void {
        window.addEventListener("error", this.onError);
        window.addEventListener("unhandledrejection", this.onRejection);
    }

    stop(): void {
        window.removeEventListener("error", this.onError);
        window.removeEventListener("unhandledrejection", this.onRejection);
    }

    private report(thrown: unknown, fallbackName: string): void {
        try {
            const report = WebErrorReporter.describe(thrown, fallbackName);
            if (WebErrorReporter.isNotice(report) || !this.admit()) return;

            void invoke("report_web_error", { report }).catch(() => {});
        } catch {
            return;
        }
    }

    private static isNotice(report: WebErrorReport): boolean {
        return WebErrorReporter.NOTICES.some((notice) => notice.test(report.message));
    }

    // At most `LIMIT` in any window, so that an error in a loop cannot flood the queue.
    private admit(): boolean {
        const now = Date.now();
        this.sentAt = this.sentAt.filter((at) => now - at < WebErrorReporter.WINDOW_MS);
        if (this.sentAt.length >= WebErrorReporter.LIMIT) return false;

        this.sentAt.push(now);
        return true;
    }

    // Name and message are always strings: the command refuses a report with another type.
    private static describe(thrown: unknown, fallbackName: string): WebErrorReport {
        if (thrown instanceof Error) {
            return {
                name: WebErrorReporter.text(thrown.name),
                message: WebErrorReporter.text(thrown.message),
                stack: typeof thrown.stack === "string" ? thrown.stack : null,
            };
        }

        return { name: fallbackName, message: WebErrorReporter.text(thrown), stack: null };
    }

    // An object is written as JSON, because its plain text names no more than its type.
    private static text(value: unknown): string {
        if (typeof value === "object" && value !== null) {
            try {
                const json = JSON.stringify(value);
                if (typeof json === "string") return json;
            } catch {
                // A cycle or a value JSON cannot hold: the plain text below is used.
            }
        }

        try {
            return String(value);
        } catch {
            return "a value with no text form";
        }
    }
}
