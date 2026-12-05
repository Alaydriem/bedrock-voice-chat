import { type Readable, type Writable, writable } from "svelte/store";
import type { HeardPlayer } from "./HeardPlayer";

/**
 * Who has been heard in the last few seconds.
 *
 * The backend repeats a player's `joined` presence event roughly every three seconds while
 * their audio keeps arriving, so the time of the last event is the time they were last heard.
 * Its own presence cache keeps a player for minutes after they fall silent, which is far too
 * long to claim they are in earshot; this keeps them only as long as the position feed keeps
 * a player it has stopped seeing.
 */
export class HeardPlayers {
    static readonly WINDOW_MS = 15_000;

    private readonly entries = new Map<string, { game: string; at: number }>();
    private readonly playersStore: Writable<readonly HeardPlayer[]>;
    private sweep: ReturnType<typeof setInterval> | null = null;

    public readonly players: Readable<readonly HeardPlayer[]>;

    constructor() {
        this.playersStore = writable([]);
        this.players = { subscribe: this.playersStore.subscribe };
    }

    hear(name: string, game: string, now: number = Date.now()): void {
        const known = this.entries.has(name);
        this.entries.set(name, { game, at: now });
        if (!known) this.publish();
    }

    forget(name: string): void {
        if (this.entries.delete(name)) this.publish();
    }

    expire(now: number = Date.now()): void {
        const cutoff = now - HeardPlayers.WINDOW_MS;
        let dropped = false;
        for (const [name, entry] of this.entries) {
            if (entry.at >= cutoff) continue;
            this.entries.delete(name);
            dropped = true;
        }
        if (dropped) this.publish();
    }

    start(): void {
        this.stop();
        this.sweep = setInterval(() => this.expire(), 1_000);
    }

    stop(): void {
        if (this.sweep) {
            clearInterval(this.sweep);
            this.sweep = null;
        }
        this.entries.clear();
        this.publish();
    }

    private publish(): void {
        const list = [...this.entries]
            .map(([name, entry]) => ({ name, game: entry.game }))
            .sort((a, b) => a.name.localeCompare(b.name));
        this.playersStore.set(list);
    }
}
