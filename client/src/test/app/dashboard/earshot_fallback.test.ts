import { describe, expect, it } from "vitest";
import { EarshotFallback } from "../../../js/app/dashboard/EarshotFallback";
import type { NearbyPlayer } from "../../../js/app/dashboard/NearbyPlayer";

function approaching(name: string): NearbyPlayer {
    return {
        name,
        gamertag: name.replace(/^minecraft:/, ""),
        game: "minecraft",
        hue: "#fff",
        presence: "voice",
        distance: 90,
        bearing: 0,
        elevation: 0,
        inEarshot: false,
    };
}

function heard(name: string) {
    return { name, game: "minecraft" };
}

describe("EarshotFallback", () => {
    it("cards everyone heard while the feed reports nobody", () => {
        const cards = EarshotFallback.of([], [heard("minecraft:A")], new Set());

        expect(cards).toHaveLength(1);
        expect(cards[0]).toMatchObject({
            name: "minecraft:A",
            gamertag: "A",
            heardOnly: true,
            inEarshot: true,
        });
    });

    /**
     * The feed is the authority whenever it says anything: its card carries a distance, and a
     * heard-only card beside it would be the same person twice.
     */
    it("yields to the feed as soon as it reports anyone", () => {
        const cards = EarshotFallback.of(
            [approaching("minecraft:Z")],
            [heard("minecraft:A")],
            new Set(),
        );

        expect(cards).toEqual([]);
    });

    it("never cards a group member or yourself", () => {
        const cards = EarshotFallback.of(
            [],
            [heard("minecraft:Me"), heard("minecraft:A"), heard("minecraft:B")],
            new Set(["minecraft:Me", "minecraft:A"]),
        );

        expect(cards.map((p) => p.name)).toEqual(["minecraft:B"]);
    });
});
