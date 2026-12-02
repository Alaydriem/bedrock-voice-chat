import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { describe, expect, test } from "vitest";

const SRC = resolve(__dirname, "../..");
const TEST_DIR = resolve(SRC, "test");
const CURIA = "@charlesportwoodii/tauri-plugin-curia";
const LEVELS = ["trace", "debug", "info", "warn", "error"];
const PLAYER_VALUES = [
    "player",
    "playerName",
    "gamertag",
    "member",
    "currentUser",
    "name",
    "minecraft_username",
];

interface LogCall {
    file: string;
    line: number;
    args: string;
}

class CuriaCallScanner {
    static sourceFiles(dir: string, out: string[] = []): string[] {
        for (const entry of readdirSync(dir)) {
            const path = join(dir, entry);
            if (path === TEST_DIR) continue;
            if (statSync(path).isDirectory()) {
                CuriaCallScanner.sourceFiles(path, out);
            } else if (path.endsWith(".ts") || path.endsWith(".svelte")) {
                out.push(path);
            }
        }
        return out;
    }

    // Local names under which a file imports curia log functions.
    static aliases(source: string): string[] {
        const names: string[] = [];
        const importPattern = /import\s*\{([^}]*)\}\s*from\s*["']([^"']+)["']/g;
        for (const match of source.matchAll(importPattern)) {
            if (match[2] !== CURIA) continue;
            for (const part of match[1].split(",")) {
                const [imported, local] = part.trim().split(/\s+as\s+/);
                if (LEVELS.includes(imported)) names.push((local ?? imported).trim());
            }
        }
        return names;
    }

    // Index of the parenthesis closing the one at `open`, skipping literals.
    static closeOf(source: string, open: number): number {
        let depth = 0;
        for (let i = open; i < source.length; i++) {
            const c = source[i];
            if (c === '"' || c === "'" || c === "`") {
                i++;
                while (i < source.length && source[i] !== c) {
                    if (source[i] === "\\") i++;
                    i++;
                }
            } else if (c === "(") {
                depth++;
            } else if (c === ")") {
                depth--;
                if (depth === 0) return i;
            }
        }
        return -1;
    }

    static calls(): LogCall[] {
        const calls: LogCall[] = [];
        for (const file of CuriaCallScanner.sourceFiles(SRC)) {
            const source = readFileSync(file, "utf8");
            if (!source.includes(CURIA)) continue;
            for (const alias of CuriaCallScanner.aliases(source)) {
                const pattern = new RegExp(`(?<![\\w.$])${alias}\\s*\\(`, "g");
                for (const match of source.matchAll(pattern)) {
                    const open = match.index + match[0].length - 1;
                    const close = CuriaCallScanner.closeOf(source, open);
                    if (close < 0) continue;
                    calls.push({
                        file: relative(SRC, file).replaceAll("\\", "/"),
                        line: source.slice(0, match.index).split("\n").length,
                        args: source.slice(open + 1, close),
                    });
                }
            }
        }
        return calls;
    }

    // The argument text with string and template contents blanked, so key
    // checks look only at code. Template `${}` expressions stay visible.
    static code(args: string): string {
        let out = "";
        for (let i = 0; i < args.length; i++) {
            const c = args[i];
            if (c === '"' || c === "'") {
                i++;
                while (i < args.length && args[i] !== c) {
                    if (args[i] === "\\") i++;
                    i++;
                }
                out += '""';
            } else if (c === "`") {
                i++;
                while (i < args.length && args[i] !== "`") {
                    if (args[i] === "$" && args[i + 1] === "{") {
                        let depth = 0;
                        let j = i + 1;
                        for (; j < args.length; j++) {
                            if (args[j] === "{") depth++;
                            if (args[j] === "}" && --depth === 0) break;
                        }
                        out += args.slice(i, j + 1);
                        i = j;
                    }
                    i++;
                }
                out += '""';
            } else {
                out += c;
            }
        }
        return out;
    }

    static naming(args: string): string | null {
        const code = CuriaCallScanner.code(args);
        const key = /(?<![\w.])(player|gamertag)\s*:/.exec(code);
        if (key) return `field key \`${key[1]}\``;
        const shorthand = /[{,]\s*(player|gamertag)\s*[,}]/.exec(code);
        if (shorthand) return `field shorthand \`${shorthand[1]}\``;
        for (const hole of code.matchAll(/\$\{([^}]*)\}/g)) {
            for (const value of PLAYER_VALUES) {
                // A bare `name` is a player name; `device.name` is not.
                const before = value === "name" ? "(?<![\\w$.])" : "(?<![\\w$])";
                if (new RegExp(`${before}${value}(?![\\w$])`).test(hole[1])) {
                    return `interpolation \`\${${hole[1]}}\``;
                }
            }
        }
        return null;
    }
}

describe("curia log calls", () => {
    test("no log call names a player", () => {
        const offenders: string[] = [];
        for (const call of CuriaCallScanner.calls()) {
            const reason = CuriaCallScanner.naming(call.args);
            if (reason) offenders.push(`${call.file}:${call.line} (${reason})`);
        }
        expect(offenders, offenders.join("\n")).toEqual([]);
    });
});
