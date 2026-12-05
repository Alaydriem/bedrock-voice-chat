import { beforeEach, describe, expect, it, vi } from "vitest";
import { get } from "svelte/store";
import { mockInvoke } from "../../../tauri";

/** The `player_presence` handler the manager registers, so the test can drive it. */
let deliver: ((event: { payload: unknown }) => Promise<void> | void) | null = null;

vi.mock("@tauri-apps/api/webviewWindow", () => ({
    getCurrentWebviewWindow: () => ({
        listen: async (_name: string, handler: typeof deliver) => {
            deliver = handler;
            return () => {};
        },
    }),
}));

const { PlayerPresenceManager } = await import("../../../../js/app/components/dashboard/presence");
const { HeardPlayers } = await import("../../../../js/app/dashboard/HeardPlayers");

/** Only the calls the presence manager makes; card state is not what is under test. */
const playerManager = {
    addPlayerSource: async () => true,
    removePlayerSource: () => {},
    hasPlayerSource: () => false,
    getAll: () => [],
    get: () => undefined,
    updatePlayerGamepic: () => {},
} as unknown as ConstructorParameters<typeof PlayerPresenceManager>[0];

describe("PlayerPresenceManager", () => {
    beforeEach(() => {
        deliver = null;
        mockInvoke({
            get_current_players: () => ({}),
            player_settings_touch: () => ({ gain: 1, muted: false, last_seen: null }),
            api_get_player_gamerpic: () => ({ gamerpic: null }),
        });
    });

    it("marks a player heard on a joined event", async () => {
        const heard = new HeardPlayers();
        const presence = new PlayerPresenceManager(playerManager, heard);
        await presence.initialize();

        await deliver!({ payload: { player: "A", status: "joined", game: "minecraft" } });

        expect(get(heard.players).map((p) => p.name)).toEqual(["minecraft:A"]);
        presence.cleanup();
    });

    it("forgets a player on a disconnected event", async () => {
        const heard = new HeardPlayers();
        const presence = new PlayerPresenceManager(playerManager, heard);
        await presence.initialize();

        await deliver!({ payload: { player: "A", status: "joined", game: "minecraft" } });
        await deliver!({ payload: { player: "A", status: "disconnected", game: "minecraft" } });

        expect(get(heard.players)).toEqual([]);
        presence.cleanup();
    });
});
