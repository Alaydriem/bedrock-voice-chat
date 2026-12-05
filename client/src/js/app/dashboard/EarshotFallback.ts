import { PlayerHue } from "$radial/core/sources/PlayerHue";
import GameNameUtils from "../utils/GameNameUtils";
import type { HeardPlayer } from "./HeardPlayer";
import type { NearbyPlayer } from "./NearbyPlayer";

/**
 * Earshot cards for players who can be heard while the position feed reports nobody.
 *
 * A feed that is empty while voices are arriving is a feed that is not working, not an empty
 * room, and the ring would otherwise say "Nobody nearby" to someone mid-conversation. The
 * cards carry no distance or bearing because audio carries neither.
 */
export class EarshotFallback {
    /**
     * @param feed Everyone the feed reports, in earshot or approaching.
     * @param exclude Canonical names that already have a card elsewhere, or are you.
     */
    static of(
        feed: readonly NearbyPlayer[],
        heard: readonly HeardPlayer[],
        exclude: ReadonlySet<string>,
    ): readonly NearbyPlayer[] {
        if (feed.length > 0) return [];

        return heard
            .filter((player) => !exclude.has(player.name))
            .map((player) => ({
                name: player.name,
                gamertag: GameNameUtils.stripPrefix(player.name),
                game: player.game,
                hue: PlayerHue.of(player.name.toLowerCase()),
                presence: "voice" as const,
                distance: 0,
                bearing: 0,
                elevation: 0,
                inEarshot: true,
                heardOnly: true,
            }));
    }
}
