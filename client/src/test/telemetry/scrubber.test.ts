import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { Scrubber } from "../../js/telemetry/Scrubber";
import type { KnownIdentifier } from "../../js/bindings/KnownIdentifier";
import type { TelemetryIdentity } from "../../js/bindings/TelemetryIdentity";

interface Vector {
    name: string;
    platforms: string[];
    field?: string;
    known_servers?: { identity: string; aliases: string[] }[];
    known_players?: string[];
    unknown_game_players?: string[];
    input: string;
    expected: string;
}

interface VectorFile {
    refs: Record<string, string>;
    vectors: Vector[];
}

// The same file the Rust scrubber is tested against, so the two cannot drift.
// vitest runs from client/.
const file: VectorFile = JSON.parse(
    readFileSync(resolve(process.cwd(), "../common/resources/telemetry/scrub_vectors.json"), "utf8"),
);

// Rust normalizes a server to its host before computing a reference; the vectors only ever
// name hosts, so the raw value here is the host as written.
function identity(vector: Vector): TelemetryIdentity {
    const servers: KnownIdentifier[] = [];
    for (const server of vector.known_servers ?? []) {
        const reference = file.refs[`server:${server.identity}`];
        servers.push({ raw: server.identity, reference });
        for (const alias of server.aliases) servers.push({ raw: alias, reference });
    }
    const players: KnownIdentifier[] = [
        ...(vector.known_players ?? []).map((name) => ({
            raw: name,
            reference: file.refs[`player:${name}`],
        })),
        ...(vector.unknown_game_players ?? []).map((name) => ({ raw: name, reference: null })),
    ];
    return {
        release: "test",
        environment: "test",
        platform_id: "id",
        refs: { session_id: "s", player_ref: null, server_ref: null, server_kind: null },
        key_id: "test",
        known_servers: servers,
        known_players: players,
    };
}

function expand(template: string): { text: string; players: string[]; servers: string[] } {
    const players: string[] = [];
    const servers: string[] = [];
    const text = template.replace(/\{ref:([^}]+)\}/g, (_, key: string) => {
        const reference = file.refs[key];
        (key.startsWith("player:") ? players : servers).push(reference);
        return reference;
    });
    return { text, players, servers };
}

describe("Scrubber", () => {
    for (const vector of file.vectors.filter((v) => v.platforms.includes("ts"))) {
        it(vector.name, () => {
            const scrubber = new Scrubber();
            scrubber.update(identity(vector));

            const result =
                vector.field === "device_name"
                    ? scrubber.scrubDeviceName(vector.input)
                    : scrubber.scrub(vector.input);
            const expected = expand(vector.expected);

            expect(result.text).toBe(expected.text);
            for (const reference of expected.players) expect(result.playerRefs).toContain(reference);
            for (const reference of expected.servers) expect(result.serverRefs).toContain(reference);
        });
    }

    it("drops the query from navigation breadcrumbs, where the server is passed", () => {
        const scrubber = new Scrubber();
        const breadcrumb = {
            category: "navigation",
            data: {
                from: "/dashboard?server=https%3A%2F%2Fplay.example.com",
                to: "/login?reauth=true&server=play.example.com#x",
            },
        };

        scrubber.scrubBreadcrumb(breadcrumb);

        expect(breadcrumb.data).toEqual({ from: "/dashboard", to: "/login" });
    });

    it("scrubs every string in breadcrumb data", () => {
        const scrubber = new Scrubber();
        scrubber.update(
            identity({
                name: "",
                platforms: [],
                input: "",
                expected: "",
                known_servers: [{ identity: "play.example.com", aliases: [] }],
                known_players: ["Steve"],
            }),
        );
        const breadcrumb = {
            category: "fetch",
            message: "Steve",
            data: { url: "https://play.example.com/api", note: "for Steve", status_code: 500 },
        };

        const refs = scrubber.scrubBreadcrumb(breadcrumb);

        const server = file.refs["server:play.example.com"];
        const player = file.refs["player:Steve"];
        expect(breadcrumb.message).toBe(`<player:${player}>`);
        expect(breadcrumb.data).toEqual({
            url: `<url:${server}>`,
            note: `for <player:${player}>`,
            status_code: 500,
        });
        expect(refs.serverRefs).toEqual([server]);
        expect(refs.playerRefs).toEqual([player]);
    });

    it("prefers the entry with a reference when a name is known both ways", () => {
        const player = file.refs["player:Steve"];
        for (const order of [
            [{ raw: "Steve", reference: null }, { raw: "Steve", reference: player }],
            [{ raw: "Steve", reference: player }, { raw: "Steve", reference: null }],
        ]) {
            const scrubber = new Scrubber();
            const base = identity({ name: "", platforms: [], input: "", expected: "" });
            scrubber.update({ ...base, known_players: order });

            const result = scrubber.scrub("lost Steve");

            expect(result.text).toBe(`lost <player:${player}>`);
            expect(result.playerRefs).toEqual([player]);
        }
    });

    it("matches nothing before the first update", () => {
        expect(new Scrubber().scrub("Steve joined").text).toBe("Steve joined");
    });
});
