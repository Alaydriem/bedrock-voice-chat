import type { KnownIdentifier } from "../bindings/KnownIdentifier";
import type { TelemetryIdentity } from "../bindings/TelemetryIdentity";

export interface ScrubResult {
    text: string;
    playerRefs: string[];
    serverRefs: string[];
}

interface KnownPattern {
    lower: string;
    // Null for a player whose game is unknown: the name is hidden as a bare `<player>`.
    reference: string | null;
    hasColon: boolean;
}

/**
 * Rewrites free text before the webview sends it to Sentry, by the same rules as the Rust
 * `Scrubber` and against the same test vectors: URLs, `host:port` pairs, email addresses, and
 * every server and player the Rust side knows. Each replacement keeps the reference of what it
 * replaced. The webview holds no key, so a URL or `host:port` whose host is not known loses its
 * reference rather than getting a computed one.
 *
 * Bare IP addresses that are not a known server are left alone: they are the player's own.
 */
export class Scrubber {
    private static readonly PLACEHOLDER = /<(?:url|host|server|player|email|name)(?::[0-9a-f]+)?>/g;
    private static readonly URL = /\b[a-z][a-z0-9+.-]*:\/\/[^\s<>"'`]+/gi;
    private static readonly EMAIL =
        /[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}/g;
    private static readonly HOST_PORT =
        /((?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+([a-z]{2,63})):[0-9]{1,5}\b/gi;
    private static readonly POSSESSIVE = /(?<![\p{L}\p{N}_])\p{L}[\p{L}\p{N}_-]*(['’]s)(?![\p{L}\p{N}_])/gu;
    private static readonly WORD = /[\p{L}\p{N}_]/u;
    private static readonly ALNUM = /[\p{L}\p{N}]/u;
    private static readonly MIN_NAME_CHARS = 3;
    // Source-file extensions that look like a top-level domain in `lib.rs:155`.
    private static readonly FILE_EXTENSIONS = new Set([
        "rs", "ts", "js", "mjs", "cjs", "svelte", "kt", "kts", "java", "toml", "json", "yaml",
        "yml", "py", "md", "txt", "log", "html", "css", "cpp", "hpp", "swift", "gradle",
    ]);

    private servers: KnownPattern[] = [];
    private players: KnownPattern[] = [];
    private serverByHost = new Map<string, string>();

    update(identity: TelemetryIdentity): void {
        this.servers = Scrubber.patterns(identity.known_servers, 1);
        this.players = Scrubber.patterns(identity.known_players, Scrubber.MIN_NAME_CHARS);
        this.serverByHost = new Map(
            identity.known_servers.flatMap((entry) =>
                entry.reference === null ? [] : [[entry.raw.toLowerCase(), entry.reference] as const],
            ),
        );
    }

    scrub(text: string): ScrubResult {
        const result: ScrubResult = { text, playerRefs: [], serverRefs: [] };
        if (!text) return result;

        let out = Scrubber.outsidePlaceholders(text, (part) =>
            part.replace(Scrubber.URL, (url) => this.url(url, result)),
        );
        out = Scrubber.outsidePlaceholders(out, (part) => part.replace(Scrubber.EMAIL, "<email>"));
        out = Scrubber.outsidePlaceholders(out, (part) => this.hostPorts(part, result));
        out = Scrubber.outsidePlaceholders(out, (part) =>
            Scrubber.replaceKnown(part, this.servers, "server", true, (r) =>
                Scrubber.pushUnique(result.serverRefs, r),
            ),
        );
        out = Scrubber.outsidePlaceholders(out, (part) =>
            Scrubber.replaceKnown(part, this.players, "player", false, (r) =>
                Scrubber.pushUnique(result.playerRefs, r),
            ),
        );

        result.text = out;
        return result;
    }

    /** `scrub`, plus the owner's name in a possessive (`Alex's AirPods`). Audio device names only. */
    scrubDeviceName(text: string): ScrubResult {
        const result = this.scrub(text);
        result.text = Scrubber.outsidePlaceholders(result.text, (part) =>
            part.replace(Scrubber.POSSESSIVE, "<name>$1"),
        );
        return result;
    }

    // One pattern per lowercase name. A name known both with and without a game keeps the entry
    // that has a reference, whichever came first.
    private static patterns(entries: KnownIdentifier[], minChars: number): KnownPattern[] {
        const byLower = new Map<string, KnownPattern>();
        for (const entry of entries) {
            if ([...entry.raw].length < minChars) continue;
            const lower = entry.raw.toLowerCase();
            const existing = byLower.get(lower);
            if (existing && existing.reference !== null) continue;
            byLower.set(lower, { lower, reference: entry.reference, hasColon: lower.includes(":") });
        }
        return [...byLower.values()];
    }

    private static pushUnique(into: string[], reference: string): void {
        if (!into.includes(reference)) into.push(reference);
    }

    // Applies `rewrite` between placeholders an earlier pass wrote, so a name is never matched
    // inside `<url:…>` and a placeholder is never rewritten twice.
    private static outsidePlaceholders(text: string, rewrite: (part: string) => string): string {
        let out = "";
        let cursor = 0;
        for (const match of text.matchAll(Scrubber.PLACEHOLDER)) {
            const start = match.index ?? 0;
            out += rewrite(text.slice(cursor, start)) + match[0];
            cursor = start + match[0].length;
        }
        return out + rewrite(text.slice(cursor));
    }

    private static hostOf(url: string): string | null {
        try {
            let host = new URL(url).hostname.toLowerCase().replace(/^\[|\]$/g, "");
            if (host.endsWith(".")) host = host.slice(0, -1);
            return host || null;
        } catch {
            return null;
        }
    }

    private url(matched: string, result: ScrubResult): string {
        const url = Scrubber.trimUrl(matched);
        const trailing = matched.slice(url.length);
        const host = Scrubber.hostOf(url);
        const reference = host ? this.serverByHost.get(host) : undefined;
        if (reference) {
            Scrubber.pushUnique(result.serverRefs, reference);
            return `<url:${reference}>${trailing}`;
        }
        if (host && Scrubber.isLocal(host)) return Scrubber.withoutQuery(url) + trailing;
        return `<url>${trailing}`;
    }

    // The app's own origins (Tauri IPC, the page itself, a loopback listener) name no one, and
    // their path says which command or page was involved. Their query can carry a server.
    private static isLocal(host: string): boolean {
        return (
            host === "localhost" ||
            host.endsWith(".localhost") ||
            host === "127.0.0.1" ||
            host === "::1"
        );
    }

    private static withoutQuery(url: string): string {
        try {
            const parsed = new URL(url);
            parsed.search = "";
            parsed.hash = "";
            return parsed.toString();
        } catch {
            return url.split(/[?#]/)[0];
        }
    }

    /**
     * Scrubs a breadcrumb in place: its message and every string in its data. A navigation
     * breadcrumb's `from` / `to` lose their query, which is where a page is handed its server.
     */
    scrubBreadcrumb(breadcrumb: {
        category?: string;
        message?: string;
        data?: Record<string, unknown>;
    }): ScrubResult {
        const refs: ScrubResult = { text: "", playerRefs: [], serverRefs: [] };
        const scrubInto = (text: string): string => {
            const result = this.scrub(text);
            for (const r of result.playerRefs) Scrubber.pushUnique(refs.playerRefs, r);
            for (const r of result.serverRefs) Scrubber.pushUnique(refs.serverRefs, r);
            return result.text;
        };

        if (breadcrumb.message) breadcrumb.message = scrubInto(breadcrumb.message);
        const data = breadcrumb.data;
        if (!data) return refs;
        if (breadcrumb.category === "navigation") {
            for (const key of ["from", "to"]) {
                const value = data[key];
                if (typeof value === "string") data[key] = value.split(/[?#]/)[0];
            }
        }
        for (const [key, value] of Object.entries(data)) {
            if (typeof value === "string") data[key] = scrubInto(value);
        }
        return refs;
    }

    // Sentence punctuation after a URL is not part of it; a closing bracket is when the URL
    // opened one (`https://[::1]/`).
    private static trimUrl(url: string): string {
        const count = (text: string, c: string): number => text.split(c).length - 1;
        let end = url.length;
        while (end > 0) {
            const c = url[end - 1];
            const candidate = url.slice(0, end);
            const trim =
                ".,;:!?'\"".includes(c) ||
                (c === ")" && count(candidate, "(") < count(candidate, ")")) ||
                (c === "]" && count(candidate, "[") < count(candidate, "]"));
            if (!trim) break;
            end -= 1;
        }
        return url.slice(0, end);
    }

    private hostPorts(text: string, result: ScrubResult): string {
        return text.replace(
            Scrubber.HOST_PORT,
            (whole: string, host: string, tld: string, offset: number) => {
                const before = offset > 0 ? text[offset - 1] : "";
                const afterPath = before !== "" && (Scrubber.ALNUM.test(before) || "/\\.@_-".includes(before));
                if (afterPath || Scrubber.FILE_EXTENSIONS.has(tld.toLowerCase())) return whole;
                const reference = this.serverByHost.get(host.toLowerCase());
                if (!reference) return "<host>";
                Scrubber.pushUnique(result.serverRefs, reference);
                return `<host:${reference}>`;
            },
        );
    }

    // Literal, case-insensitive (Unicode lowercase), whole-word matching. The text is
    // lowercased one code point at a time with a map back to the source offsets, because
    // lowercasing can change a character's length (`İ` becomes two code units).
    private static replaceKnown(
        text: string,
        patterns: KnownPattern[],
        label: string,
        hostLike: boolean,
        found: (reference: string) => void,
    ): string {
        if (patterns.length === 0) return text;

        let lower = "";
        const origin: [number, number][] = [];
        let index = 0;
        for (const ch of text) {
            const folded = ch.toLowerCase();
            for (let i = 0; i < folded.length; i++) origin.push([index, index + ch.length]);
            lower += folded;
            index += ch.length;
        }

        const candidates: { start: number; end: number; pattern: KnownPattern }[] = [];
        for (const pattern of patterns) {
            let at = lower.indexOf(pattern.lower);
            while (at !== -1) {
                candidates.push({
                    start: origin[at][0],
                    end: origin[at + pattern.lower.length - 1][1],
                    pattern,
                });
                at = lower.indexOf(pattern.lower, at + 1);
            }
        }
        candidates.sort((a, b) => a.start - b.start || b.end - a.end);

        let out = "";
        let cursor = 0;
        for (const candidate of candidates) {
            if (candidate.start < cursor) continue;
            if (!Scrubber.bounded(text, candidate.start, candidate.end, hostLike, candidate.pattern.hasColon)) {
                continue;
            }
            const reference = candidate.pattern.reference;
            out += `${text.slice(cursor, candidate.start)}<${label}${reference === null ? "" : `:${reference}`}>`;
            if (reference !== null) found(reference);
            cursor = candidate.end;
        }
        return out + text.slice(cursor);
    }

    private static bounded(
        text: string,
        start: number,
        end: number,
        hostLike: boolean,
        hasColon: boolean,
    ): boolean {
        const before = [...text.slice(0, start)].pop();
        const rest = [...text.slice(end)];
        const after = rest[0];
        const joins = (c: string): boolean =>
            Scrubber.WORD.test(c) || (hostLike && c === "-") || (hasColon && c === ":");

        if (before !== undefined && (joins(before) || (hostLike && before === "."))) return false;
        if (after === undefined) return true;
        if (joins(after)) return false;
        if (after === "." && hostLike) return !(rest[1] !== undefined && Scrubber.ALNUM.test(rest[1]));
        return true;
    }
}
