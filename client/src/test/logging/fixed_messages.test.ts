import { describe, expect, it } from "vitest";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";

// CLAUDE.md § 8, for the webview: a curia message is a fixed string and variable data goes in
// fields. A server address or gamertag interpolated into the message reaches Sentry as text,
// where only the scrubber stands between it and the report; in a field it is converted to a
// reference before it leaves the device.

const SRC = resolve(process.cwd(), "src");
const CURIA_IMPORT =
    /import\s*\{([^}]*)\}\s*from\s*["']@charlesportwoodii\/tauri-plugin-curia["']/g;
const LEVELS = new Set(["trace", "debug", "info", "warn", "error"]);

// An identifier that holds a server address, URL, gamertag, membership key or secret. Never
// interpolated into a message: it goes in a `server`, `host`, `player` or `url` field.
const IDENTIFYING =
    /^(server|host|url|uri|endpoint|address|player|gamertag|member|name|token|code|email)$|(Server|Host|Url|URL|Name|Player|Gamertag|Address|Endpoint|Token|Email)$/;

// Interpolated messages that predate the rule and carry no identifying value (error text,
// counts, states). A file's count may fall, never rise; new code uses fields.
const BASELINE: Record<string, number> = {
    "src/components/audio/AudioDeviceSelector.svelte": 2,
    "src/components/events/Notification.svelte": 1,
    "src/components/settings/panes/PlayersPane.svelte": 1,
    "src/js/app/BVCApp.ts": 13,
    "src/js/app/PermissionRequestManager.ts": 3,
    "src/js/app/chat/ChatManager.ts": 5,
    "src/js/app/components/dashboard/presence.ts": 1,
    "src/js/app/dashboard.ts": 25,
    "src/js/app/dashboard/DiagnosticsManager.ts": 4,
    "src/js/app/dashboard/LevelFeed.ts": 3,
    "src/js/app/dashboard/PositionFeed.ts": 3,
    "src/js/app/dashboard/SelfController.ts": 10,
    "src/js/app/deepLinkHandlers/authCallbackHandler.ts": 4,
    "src/js/app/deepLinkHandlers/discordCallbackHandler.ts": 1,
    "src/js/app/deepLinkRouter.ts": 1,
    "src/js/app/error/ClientUpdateRoute.ts": 1,
    "src/js/app/events/EventChannel.ts": 4,
    "src/js/app/login.ts": 2,
    "src/js/app/login/LaunchGate.ts": 1,
    "src/js/app/loginCode.ts": 1,
    "src/js/app/managers/AudioActivityManager.ts": 1,
    "src/js/app/managers/ChannelManager.ts": 5,
    "src/js/app/managers/PlayerManager.ts": 4,
    "src/js/app/managers/ProtectedGroupManager.ts": 7,
    "src/js/app/managers/ViewerPermissionsManager.ts": 1,
    "src/js/app/managers/VoiceRosterPublisher.ts": 1,
    "src/js/app/managers/bedrock/BedrockCapabilityManager.ts": 3,
    "src/js/app/managers/bedrock/BedrockManager.ts": 1,
    "src/js/app/managers/bedrock/auth/BedrockAuthManager.ts": 5,
    "src/js/app/managers/bedrock/connection/BedrockConnectionManager.ts": 1,
    "src/js/app/managers/bedrock/proxy/BedrockProxyManager.ts": 3,
    "src/js/app/managers/bedrock/realms/BedrockRealmsManager.ts": 4,
    "src/js/app/managers/settings/AboutManager.ts": 6,
    "src/js/app/managers/settings/AccountManager.ts": 2,
    "src/js/app/managers/settings/BackendControl.ts": 2,
    "src/js/app/managers/settings/LocaleManager.ts": 2,
    "src/js/app/managers/settings/WebSocketSettingsManager.ts": 2,
    "src/js/app/serverList/ServerRosterManager.ts": 2,
    "src/js/app/services/AgeGateService.ts": 1,
    "src/js/app/setup/InputMeter.ts": 2,
    "src/js/app/setup/SetupFlow.ts": 1,
    "src/js/app/setup/SpeakerTest.ts": 1,
    "src/js/app/shell/UpdateOffer.ts": 1,
    "src/js/app/shell/UpdatePoller.ts": 1,
    "src/js/app/utils/SwipeGestureManager.ts": 1,
    "src/js/app/utils/permissionHelpers.ts": 2,
    "src/routes/dashboard/+layout.svelte": 4,
    "src/routes/setup/+page.svelte": 1,
};

interface Interpolation {
    readonly file: string;
    readonly line: number;
    // The source of every `${…}` in a template message, or the joined operands of a `+`.
    readonly expressions: string[];
}

class CuriaCallScanner {
    static scan(): Interpolation[] {
        const found: Interpolation[] = [];
        for (const path of CuriaCallScanner.sources(SRC)) {
            const source = readFileSync(path, "utf8");
            const file = relative(process.cwd(), path).replaceAll("\\", "/");
            for (const name of CuriaCallScanner.curiaNames(source)) {
                const call = new RegExp(`(?<![.\\w$])${name}\\(`, "g");
                for (const match of source.matchAll(call)) {
                    const start = (match.index ?? 0) + match[0].length;
                    const expressions = CuriaCallScanner.interpolated(source, start);
                    if (expressions) {
                        found.push({
                            file,
                            line: source.slice(0, match.index ?? 0).split("\n").length,
                            expressions,
                        });
                    }
                }
            }
        }
        return found;
    }

    static connectedServerFields(): string[] {
        const found: string[] = [];
        for (const path of CuriaCallScanner.sources(SRC)) {
            const source = readFileSync(path, "utf8");
            if (CuriaCallScanner.curiaNames(source).length === 0) continue;
            const file = relative(process.cwd(), path).replaceAll("\\", "/");
            for (const match of source.matchAll(/\bconnected_server\s*:/g)) {
                found.push(`${file}:${source.slice(0, match.index ?? 0).split("\n").length}`);
            }
        }
        return found;
    }

    // Curia calls whose arguments pass `game` as a string literal. A player reference is keyed
    // on the game, so a literal is a guess; the value must come from data, or be left out.
    static gameLiterals(): string[] {
        const found: string[] = [];
        for (const path of CuriaCallScanner.sources(SRC)) {
            const source = readFileSync(path, "utf8");
            const file = relative(process.cwd(), path).replaceAll("\\", "/");
            for (const name of CuriaCallScanner.curiaNames(source)) {
                const call = new RegExp(`(?<![.\\w$])${name}\\(`, "g");
                for (const match of source.matchAll(call)) {
                    const start = (match.index ?? 0) + match[0].length;
                    const args = CuriaCallScanner.arguments(source, start);
                    if (/\bgame\s*:\s*["'`]/.test(args)) {
                        found.push(`${file}:${source.slice(0, match.index ?? 0).split("\n").length}`);
                    }
                }
            }
        }
        return found;
    }

    static files(): string[] {
        return CuriaCallScanner.sources(SRC);
    }

    // The source between a call's opening parenthesis (already consumed) and its match.
    private static arguments(source: string, start: number): string {
        let depth = 1;
        let i = start;
        while (i < source.length && depth > 0) {
            if (source[i] === "(") depth++;
            else if (source[i] === ")") depth--;
            i++;
        }
        return source.slice(start, i - 1);
    }

    private static sources(dir: string): string[] {
        const out: string[] = [];
        for (const name of readdirSync(dir)) {
            const path = join(dir, name);
            if (statSync(path).isDirectory()) {
                if (name === "test" || name === "bindings") continue;
                out.push(...CuriaCallScanner.sources(path));
            } else if (/\.(ts|svelte)$/.test(name) && !name.endsWith(".d.ts")) {
                out.push(path);
            }
        }
        return out;
    }

    // The local names curia's level functions are bound to (`error as logError`).
    private static curiaNames(source: string): string[] {
        const names: string[] = [];
        for (const match of source.matchAll(CURIA_IMPORT)) {
            for (const part of match[1].split(",")) {
                const [imported, local] = part.trim().split(/\s+as\s+/);
                if (LEVELS.has(imported)) names.push((local ?? imported).trim());
            }
        }
        return names;
    }

    // A template literal with substitutions, or a string literal joined with `+`, as the
    // first argument. Returns the interpolated expressions, or null for a fixed message.
    private static interpolated(source: string, start: number): string[] | null {
        let i = start;
        while (/\s/.test(source[i])) i++;
        const quote = source[i];
        if (quote === "`") {
            const end = source.indexOf("`", i + 1);
            const body = source.slice(i + 1, end);
            const expressions = [...body.matchAll(/\$\{([^}]*)\}/g)].map((m) => m[1]);
            return expressions.length > 0 ? expressions : null;
        }
        if (quote === '"' || quote === "'") {
            let j = i + 1;
            while (j < source.length && source[j] !== quote) j += source[j] === "\\" ? 2 : 1;
            j++;
            while (/\s/.test(source[j])) j++;
            if (source[j] !== "+") return null;
            const end = source.indexOf(")", j);
            return [source.slice(j + 1, end)];
        }
        return null;
    }
}

describe("webview logging", () => {
    const interpolations = CuriaCallScanner.scan();

    it("never interpolates a server, URL, gamertag or secret into a message", () => {
        const offenders = interpolations
            .filter((site) =>
                site.expressions.some((expression) =>
                    [...expression.matchAll(/[A-Za-z_$][\w$]*/g)].some((id) =>
                        IDENTIFYING.test(id[0]),
                    ),
                ),
            )
            .map((site) => `${site.file}:${site.line} ${site.expressions.join(" | ")}`);
        expect(offenders).toEqual([]);
    });

    it("adds no new interpolated message", () => {
        const counts = new Map<string, number>();
        for (const site of interpolations) counts.set(site.file, (counts.get(site.file) ?? 0) + 1);
        const over = [...counts]
            .filter(([file, count]) => count > (BASELINE[file] ?? 0))
            .map(([file, count]) => `${file}: ${count} interpolated, baseline ${BASELINE[file] ?? 0}`);
        expect(over).toEqual([]);
    });

    // A placeholder such as "none" in a server or player field becomes a known name, and the
    // scrubber then rewrites that ordinary word everywhere it appears.
    it("puts no placeholder into a server or player field", () => {
        const found: string[] = [];
        for (const path of CuriaCallScanner.files()) {
            const source = readFileSync(path, "utf8");
            const file = relative(process.cwd(), path).replaceAll("\\", "/");
            for (const match of source.matchAll(/\b(server|host|player):\s*[^,}\n]*\|\|\s*["'`]/g)) {
                found.push(`${file}:${source.slice(0, match.index ?? 0).split("\n").length}`);
            }
        }
        expect(found).toEqual([]);
    });

    it("never passes the game as a string literal", () => {
        expect(CuriaCallScanner.gameLiterals()).toEqual([]);
    });

    it("has no connected_server field", () => {
        expect(CuriaCallScanner.connectedServerFields()).toEqual([]);
    });
});
