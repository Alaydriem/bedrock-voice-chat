import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { info, warn } from "@charlesportwoodii/tauri-plugin-curia";
import { invokeCalls, mockInvoke } from "../../tauri";

/** Every socket the feed has opened, in order, so a redial is observable. */
const sockets: FakeSocket[] = [];

class FakeSocket {
    onopen: (() => void) | null = null;
    onmessage: ((event: { data: string }) => void) | null = null;
    onclose: (() => void) | null = null;
    onerror: ((reason: string) => void) | null = null;
    closed = false;

    constructor(
        readonly url: string,
        readonly protocols: string[],
    ) {
        sockets.push(this);
    }

    close(): void {
        this.closed = true;
    }
}

// The feed's socket is opened by Rust; the test stands in for it. The factory runs when the
// feed is imported below, after FakeSocket exists.
vi.mock("../../../js/app/dashboard/RustWebSocket", () => ({ RustWebSocket: FakeSocket }));

const { PositionFeed } = await import("../../../js/app/dashboard/PositionFeed");

/** Runs the feed up to its first socket, which takes a ticket round trip to reach. */
async function started(): Promise<InstanceType<typeof PositionFeed>> {
    const feed = new PositionFeed("https://voice.example.com", () => {});
    const starting = feed.start();
    await vi.advanceTimersByTimeAsync(0);
    await starting;
    return feed;
}

/**
 * Long enough for any scheduled retry to fire.
 *
 * The delay carries jitter, so a test that waits exactly one backoff is a coin flip.
 */
async function pastRetry(backoffMs: number): Promise<void> {
    await vi.advanceTimersByTimeAsync(backoffMs + PositionFeed.BACKOFF_MIN_MS + 100);
}

/**
 * Drives a run of failed redials, following the delay the feed is waiting on.
 *
 * The delay is tracked rather than overshot: advancing well past it would run the replacement
 * socket into its own open timeout, turning one failure into several and making the counts
 * these tests assert on meaningless.
 */
async function failAttempts(
    count: number,
    from: number = PositionFeed.BACKOFF_MIN_MS,
): Promise<void> {
    let backoff = from;
    for (let i = 0; i < count; i++) {
        sockets[sockets.length - 1].onclose!();
        await pastRetry(backoff);
        backoff = Math.min(backoff * 2, PositionFeed.BACKOFF_MAX_MS);
    }
}

let served = 0;

/** Delivers one frame, which is what counts as a socket working; an open event alone does not. */
function serve(socket: FakeSocket): void {
    served += 1;
    socket.onmessage!({ data: JSON.stringify({ seq: served, positions: [] }) });
}

/** The warn calls with one message, so a count is not thrown off by the feed's other warns. */
function warned(message: string): unknown[][] {
    return vi.mocked(warn).mock.calls.filter(([m]) => m === message);
}

describe("PositionFeed", () => {
    beforeEach(() => {
        vi.useFakeTimers();
        sockets.length = 0;
        mockInvoke({
            api_websocket_ticket: () => ({ ticket: "abc", expires_in: 60 }),
            server_websocket_url: () => "wss://bvc.example.com:443/api/websocket/positions",
            position_feed_reset: () => null,
        });
        vi.mocked(warn).mockClear();
        vi.mocked(info).mockClear();
    });

    afterEach(() => {
        vi.useRealTimers();
    });

    /**
     * A failed socket reports `error` and `close`, but the two are not guaranteed to both
     * arrive — and retrying from `close` alone left the feed holding a socket nothing would
     * ever replace, because `connect` declines to open a second one.
     */
    it("redials after a socket error, without waiting for a close that may not come", async () => {
        const feed = await started();
        expect(sockets).toHaveLength(1);

        sockets[0].onerror!("connection refused");
        await pastRetry(PositionFeed.BACKOFF_MIN_MS);

        expect(sockets).toHaveLength(2);
        feed.stop();
    });

    /**
     * The shape of a link lost mid-session rather than refused: the connection is discarded in
     * flight, so the socket sits in CONNECTING and reports nothing at all. Nothing here can
     * distinguish that from a slow server, so it is timed out rather than waited on.
     */
    it("abandons a socket that never opens", async () => {
        const feed = await started();

        await vi.advanceTimersByTimeAsync(PositionFeed.OPEN_TIMEOUT_MS + 100);
        expect(sockets[0].closed).toBe(true);

        await pastRetry(PositionFeed.BACKOFF_MIN_MS);
        expect(sockets).toHaveLength(2);
        feed.stop();
    });

    it("backs off, so a server that is down is not redialled at a fixed rate", async () => {
        const feed = await started();

        sockets[0].onclose!();
        await pastRetry(PositionFeed.BACKOFF_MIN_MS);
        expect(sockets).toHaveLength(2);

        sockets[1].onclose!();
        // Only as far as the first delay: the second must be longer than it, or nothing is
        // backing off.
        await vi.advanceTimersByTimeAsync(PositionFeed.BACKOFF_MIN_MS);
        expect(sockets).toHaveLength(2);

        await pastRetry(PositionFeed.BACKOFF_MIN_MS * 2);
        expect(sockets).toHaveLength(3);
        feed.stop();
    });

    /**
     * A feed that reconnected once and dropped again is not in the state its last outage left
     * it in, and inheriting that outage's delay would make a brief second drop take a minute
     * to recover from.
     */
    it("returns to the shortest delay once a socket serves a frame", async () => {
        const feed = await started();

        sockets[0].onclose!();
        await pastRetry(PositionFeed.BACKOFF_MIN_MS);
        sockets[1].onclose!();
        await pastRetry(PositionFeed.BACKOFF_MIN_MS * 2);
        expect(sockets).toHaveLength(3);

        serve(sockets[2]);
        sockets[2].onclose!();
        await pastRetry(PositionFeed.BACKOFF_MIN_MS);

        expect(sockets).toHaveLength(4);
        feed.stop();
    });

    /**
     * A drop that the next redial repairs is the feed working. Warning about it spends the
     * breadcrumb budget that a genuine error would have been read through.
     */
    it("keeps a repaired drop out of warn but logs its reason", async () => {
        const feed = await started();

        await failAttempts(1);
        serve(sockets[1]);

        expect(vi.mocked(warn)).not.toHaveBeenCalled();
        expect(vi.mocked(info)).toHaveBeenCalledTimes(1);
        expect(vi.mocked(info)).toHaveBeenCalledWith(
            "PositionFeed: attempt failed",
            expect.objectContaining({ attempts: 1, error: "socket closed" }),
        );
        feed.stop();
    });

    it("carries the failure reason into the outage warning", async () => {
        const feed = await started();

        let backoff = PositionFeed.BACKOFF_MIN_MS;
        for (let i = 0; i < PositionFeed.FAILURE_THRESHOLD; i++) {
            sockets[sockets.length - 1].onerror!("tls: handshake failed");
            await pastRetry(backoff);
            backoff = Math.min(backoff * 2, PositionFeed.BACKOFF_MAX_MS);
        }

        expect(warned("PositionFeed: down, still retrying")).toHaveLength(1);
        expect(vi.mocked(warn)).toHaveBeenCalledWith(
            "PositionFeed: down, still retrying",
            expect.objectContaining({
                attempts: 3,
                error: expect.stringContaining("tls: handshake failed"),
            }),
        );
        feed.stop();
    });

    it("carries a ticket failure into the outage warning", async () => {
        mockInvoke({
            api_websocket_ticket: () => {
                throw "ticket refused";
            },
            server_websocket_url: () => "wss://bvc.example.com:443/api/websocket/positions",
        });
        const feed = await started();

        await vi.advanceTimersByTimeAsync(20_000);

        expect(vi.mocked(warn)).toHaveBeenCalledWith(
            "PositionFeed: down, still retrying",
            expect.objectContaining({ error: expect.stringContaining("ticket refused") }),
        );
        feed.stop();
    });

    it("announces a sustained outage once, not once per attempt", async () => {
        const feed = await started();

        await failAttempts(PositionFeed.FAILURE_THRESHOLD + 3);

        expect(warned("PositionFeed: down, still retrying")).toHaveLength(1);
        feed.stop();
    });

    /**
     * The half that was missing: without it a reader cannot tell a feed that came back from
     * one that is still down and has merely stopped complaining about it.
     */
    it("reports the reconnection that ends an announced outage", async () => {
        const feed = await started();

        await failAttempts(PositionFeed.FAILURE_THRESHOLD);
        expect(warned("PositionFeed: down, still retrying")).toHaveLength(1);

        serve(sockets[sockets.length - 1]);

        const reconnected = warned("PositionFeed: reconnected");
        expect(reconnected).toHaveLength(1);
        const [, fields] = reconnected[0];
        expect(fields).toEqual(expect.objectContaining({ attempts: 3 }));
        expect(typeof (fields as { down_ms: unknown }).down_ms).toBe("number");
        feed.stop();
    });

    /** A second outage is its own event, so the pair must arm again after a recovery. */
    it("announces a later outage after recovering from an earlier one", async () => {
        const feed = await started();

        await failAttempts(PositionFeed.FAILURE_THRESHOLD);
        serve(sockets[sockets.length - 1]);
        await failAttempts(PositionFeed.FAILURE_THRESHOLD);

        expect(warned("PositionFeed: down, still retrying")).toHaveLength(2);
        feed.stop();
    });

    describe("stall watchdog", () => {
        let seq = 0;
        const frame = (): { data: string } => {
            seq += 1;
            return { data: JSON.stringify({ seq, positions: [] }) };
        };

        it("redials a socket that opened but went silent", async () => {
            const feed = await started();
            sockets[0].onopen!();

            await vi.advanceTimersByTimeAsync(PositionFeed.STALL_MS + 100);
            expect(sockets[0].closed).toBe(true);

            await pastRetry(PositionFeed.BACKOFF_MIN_MS);
            expect(sockets).toHaveLength(2);
            feed.stop();
        });

        it("keeps a socket that is delivering frames", async () => {
            const feed = await started();
            sockets[0].onopen!();

            for (let i = 0; i < 12; i++) {
                await vi.advanceTimersByTimeAsync(1_000);
                sockets[0].onmessage!(frame());
            }

            expect(sockets).toHaveLength(1);
            expect(sockets[0].closed).toBe(false);
            expect(vi.mocked(warn)).not.toHaveBeenCalled();
            feed.stop();
        });

        it("warns when a socket stalls", async () => {
            const feed = await started();
            sockets[0].onopen!();

            await vi.advanceTimersByTimeAsync(PositionFeed.STALL_MS + 100);

            expect(vi.mocked(warn)).toHaveBeenCalledWith(
                "PositionFeed: stalled, redialling",
                expect.objectContaining({ silent_ms: 5000 }),
            );
            feed.stop();
        });

        it("watches a socket that delivers frames without an open event", async () => {
            const feed = await started();
            sockets[0].onmessage!(frame());

            await vi.advanceTimersByTimeAsync(PositionFeed.STALL_MS + 100);

            expect(sockets[0].closed).toBe(true);
            feed.stop();
        });

        it("stops watching for a stall once stopped", async () => {
            const feed = await started();
            sockets[0].onopen!();
            feed.stop();

            await vi.advanceTimersByTimeAsync(PositionFeed.STALL_MS * 2);

            expect(vi.mocked(warn)).not.toHaveBeenCalled();
            expect(sockets).toHaveLength(1);
        });
    });

    describe("connection reset", () => {
        const resets = () => invokeCalls().filter((c) => c.cmd === "position_feed_reset");

        it("resets the connection after a run of failed attempts", async () => {
            const feed = await started();

            await failAttempts(PositionFeed.FAILURE_THRESHOLD);

            expect(resets()).toHaveLength(1);
            expect(resets()[0].args).toEqual({ server: "https://voice.example.com" });
            expect(sockets).toHaveLength(4);
            expect(vi.mocked(warn)).toHaveBeenCalledWith(
                "PositionFeed: resetting the connection",
                expect.objectContaining({ attempts: 3, error: "socket closed" }),
            );

            // The backoff is not reset by a reset, so the next run continues from where the
            // first one left it: three doublings of the minimum.
            await failAttempts(PositionFeed.FAILURE_THRESHOLD, PositionFeed.BACKOFF_MIN_MS * 8);

            expect(resets()).toHaveLength(2);
            feed.stop();
        });

        /**
         * A socket that upgrades and then never delivers must count as a failure each time, or
         * a feed stuck that way redials forever without slowing down, warning, or resetting.
         */
        it("resets the connection after sockets that open and then stall", async () => {
            const feed = await started();

            let backoff = PositionFeed.BACKOFF_MIN_MS;
            for (let i = 0; i < PositionFeed.FAILURE_THRESHOLD; i++) {
                sockets[sockets.length - 1].onopen!();
                await vi.advanceTimersByTimeAsync(PositionFeed.STALL_MS + 100);
                await pastRetry(backoff);
                backoff = Math.min(backoff * 2, PositionFeed.BACKOFF_MAX_MS);
            }

            expect(resets()).toHaveLength(1);
            expect(warned("PositionFeed: down, still retrying")).toHaveLength(1);
            feed.stop();
        });

        it("redials after a reset that never answers", async () => {
            mockInvoke({
                api_websocket_ticket: () => ({ ticket: "abc", expires_in: 60 }),
                server_websocket_url: () => "wss://bvc.example.com:443/api/websocket/positions",
                position_feed_reset: () => new Promise(() => {}),
            });
            const feed = await started();

            await failAttempts(PositionFeed.FAILURE_THRESHOLD - 1);
            sockets[sockets.length - 1].onclose!();
            await vi.advanceTimersByTimeAsync(
                PositionFeed.BACKOFF_MIN_MS * 4 + PositionFeed.BACKOFF_MIN_MS + 100,
            );
            expect(sockets).toHaveLength(PositionFeed.FAILURE_THRESHOLD);

            await vi.advanceTimersByTimeAsync(PositionFeed.REQUEST_TIMEOUT_MS);

            expect(sockets).toHaveLength(PositionFeed.FAILURE_THRESHOLD + 1);
            expect(vi.mocked(info)).toHaveBeenCalledWith(
                "PositionFeed: reset failed",
                expect.objectContaining({ error: expect.stringContaining("reset timed out") }),
            );
            feed.stop();
        });

        it("does not reset on a drop the next redial repairs", async () => {
            const feed = await started();

            await failAttempts(1);
            serve(sockets[1]);

            expect(resets()).toHaveLength(0);
            feed.stop();
        });

        it("keeps redialling when the reset itself fails", async () => {
            mockInvoke({
                api_websocket_ticket: () => ({ ticket: "abc", expires_in: 60 }),
                server_websocket_url: () => "wss://bvc.example.com:443/api/websocket/positions",
                position_feed_reset: () => {
                    throw "no endpoint service";
                },
            });
            const feed = await started();

            await failAttempts(PositionFeed.FAILURE_THRESHOLD);

            expect(sockets).toHaveLength(4);
            expect(vi.mocked(info)).toHaveBeenCalledWith(
                "PositionFeed: reset failed",
                expect.objectContaining({ error: expect.stringContaining("no endpoint service") }),
            );
            feed.stop();
        });

        it("times out a ticket request that never answers", async () => {
            mockInvoke({
                api_websocket_ticket: () => new Promise(() => {}),
                server_websocket_url: () => "wss://bvc.example.com:443/api/websocket/positions",
                position_feed_reset: () => null,
            });
            const feed = new PositionFeed("https://voice.example.com", () => {});
            void feed.start();

            await vi.advanceTimersByTimeAsync(
                PositionFeed.REQUEST_TIMEOUT_MS + PositionFeed.BACKOFF_MIN_MS * 2 + 100,
            );

            const tickets = invokeCalls().filter((c) => c.cmd === "api_websocket_ticket");
            expect(tickets).toHaveLength(2);
            expect(vi.mocked(info)).toHaveBeenCalledWith(
                "PositionFeed: attempt failed",
                expect.objectContaining({ error: expect.stringContaining("timed out") }),
            );
            feed.stop();
        });
    });

    it("stops redialling once the feed is stopped", async () => {
        const feed = await started();

        sockets[0].onerror!("connection reset");
        feed.stop();
        await pastRetry(PositionFeed.BACKOFF_MAX_MS);

        expect(sockets).toHaveLength(1);
    });
});
