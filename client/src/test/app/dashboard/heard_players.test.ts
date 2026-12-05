import { describe, expect, it } from "vitest";
import { get } from "svelte/store";
import { HeardPlayers } from "../../../js/app/dashboard/HeardPlayers";

describe("HeardPlayers", () => {
    it("lists a player once they are heard", () => {
        const heard = new HeardPlayers();
        heard.hear("minecraft:A", "minecraft", 0);

        expect(get(heard.players)).toEqual([{ name: "minecraft:A", game: "minecraft" }]);
    });

    /**
     * The same window as the feed's own falloff. Audio presence on the Rust side lingers for
     * minutes, which is far too long to claim somebody is in earshot.
     */
    it("drops a player 15 s after they were last heard", () => {
        const heard = new HeardPlayers();
        heard.hear("minecraft:A", "minecraft", 0);

        heard.expire(15_000);
        expect(get(heard.players)).toHaveLength(1);

        heard.expire(15_001);
        expect(get(heard.players)).toEqual([]);
    });

    it("keeps a player who is heard again", () => {
        const heard = new HeardPlayers();
        heard.hear("minecraft:A", "minecraft", 0);
        heard.hear("minecraft:A", "minecraft", 10_000);

        heard.expire(20_000);
        expect(get(heard.players)).toHaveLength(1);
    });

    it("forgets a player at once when they disconnect", () => {
        const heard = new HeardPlayers();
        heard.hear("minecraft:A", "minecraft", 0);

        heard.forget("minecraft:A");
        expect(get(heard.players)).toEqual([]);
    });

    it("keeps one entry per canonical name", () => {
        const heard = new HeardPlayers();
        heard.hear("minecraft:A", "minecraft", 0);
        heard.hear("minecraft:A", "minecraft", 1);

        expect(get(heard.players)).toHaveLength(1);
    });
});
