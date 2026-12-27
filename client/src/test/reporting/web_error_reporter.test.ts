import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const sent: { cmd: string; args: unknown }[] = [];
let answer: () => Promise<void>;

// A plain function, not `vi.fn`: a spy handles the promises it returns, which would hide a
// rejection that the reporter leaves unhandled.
vi.mock("@tauri-apps/api/core", () => ({
    invoke: (cmd: string, args: unknown) => {
        sent.push({ cmd, args });
        return answer();
    },
}));

const { WebErrorReporter } = await import("../../js/app/reporting/WebErrorReporter");

function throwUncaught(error: unknown, message = "Uncaught"): void {
    window.dispatchEvent(new ErrorEvent("error", { error, message }));
}

function rejectUnhandled(reason: unknown): void {
    const event = new Event("unhandledrejection");
    Object.defineProperty(event, "reason", { value: reason });
    window.dispatchEvent(event);
}

describe("WebErrorReporter", () => {
    let reporter: InstanceType<typeof WebErrorReporter>;

    beforeEach(() => {
        sent.length = 0;
        answer = () => Promise.resolve();
        reporter = new WebErrorReporter();
        reporter.start();
    });

    afterEach(() => {
        reporter.stop();
        vi.useRealTimers();
    });

    it("an uncaught error is reported once", () => {
        const error = new TypeError("boom");
        throwUncaught(error);

        expect(sent).toEqual([
            {
                cmd: "report_web_error",
                args: { report: { name: "TypeError", message: "boom", stack: error.stack } },
            },
        ]);

        reporter.stop();
        throwUncaught(error);
        expect(sent).toHaveLength(1);
    });

    it("an unhandled rejection is reported", () => {
        rejectUnhandled("device not found");

        expect(sent).toEqual([
            {
                cmd: "report_web_error",
                args: {
                    report: {
                        name: "UnhandledRejection",
                        message: "device not found",
                        stack: null,
                    },
                },
            },
        ]);
    });

    const reported = () => sent.map((s) => (s.args as { report: Record<string, unknown> }).report);

    it("a rejected plain object is reported as its JSON", () => {
        rejectUnhandled({ code: "AUDIO", detail: { device: 2 } });

        expect(reported()[0].message).toBe('{"code":"AUDIO","detail":{"device":2}}');
    });

    it("an object with no JSON form keeps its plain text", () => {
        const loop: Record<string, unknown> = {};
        loop.self = loop;
        rejectUnhandled(loop);

        expect(reported()[0].message).toBe("[object Object]");
    });

    it("name, message and stack are always text", () => {
        const error = new Error("x");
        Object.assign(error, { name: 7, message: { code: 3 }, stack: 12 });
        throwUncaught(error);

        expect(reported()).toEqual([{ name: "7", message: '{"code":3}', stack: null }]);
    });

    it("a failed report does not throw", async () => {
        const unhandled: unknown[] = [];
        const listener = (reason: unknown): void => void unhandled.push(reason);
        process.on("unhandledRejection", listener);

        answer = () => Promise.reject(new Error("no backend"));
        throwUncaught(new Error("first"));
        answer = () => {
            throw new Error("no bridge");
        };
        expect(() => throwUncaught(new Error("second"))).not.toThrow();
        // A reason that cannot be turned into text.
        expect(() => rejectUnhandled(Object.create(null))).not.toThrow();
        await new Promise((resolve) => setTimeout(resolve, 10));
        process.off("unhandledRejection", listener);

        expect(unhandled).toEqual([]);
        expect(sent).toHaveLength(3);
    });

    it("a browser notice is not sent and does not count toward the limit", () => {
        for (let i = 0; i < 25; i++) {
            throwUncaught(null, "ResizeObserver loop completed with undelivered notifications.");
            throwUncaught(null, "Script error.");
            rejectUnhandled(new Error("Java exception was raised during method invocation"));
        }
        expect(sent).toHaveLength(0);

        for (let i = 0; i < 20; i++) throwUncaught(new Error(`error ${i}`));
        expect(sent).toHaveLength(20);
    });

    it("a real error with similar words is sent", () => {
        throwUncaught(new Error("Script error. The audio worklet did not load"));
        throwUncaught(new Error("ResizeObserver loop failed in the roster"));

        expect(sent).toHaveLength(2);
    });

    it("the 21st report in a minute is dropped", () => {
        vi.useFakeTimers();
        for (let i = 0; i < 21; i++) throwUncaught(new Error(`error ${i}`));
        expect(sent).toHaveLength(20);

        vi.advanceTimersByTime(60_000);
        throwUncaught(new Error("later"));
        expect(sent).toHaveLength(21);
    });
});
