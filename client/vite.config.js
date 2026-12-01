import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
import { sentryVitePlugin } from "@sentry/vite-plugin";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { SentryReleaseName } from "./src/js/telemetry/SentryReleaseName";

const host = process.env.TAURI_DEV_HOST;

// CARGO_PKG_VERSION of the client crate, the fallback release name `build.rs` uses.
const CRATE_VERSION = (() => {
    const manifest = readFileSync(
        fileURLToPath(new URL("./src-tauri/Cargo.toml", import.meta.url)),
        "utf8",
    );
    const version = manifest.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
    if (!version) throw new Error("client/src-tauri/Cargo.toml has no package version");
    return version;
})();

const PRELOADER_FILES = ["app-preloader.js", "app-preloader.css"];

// Origins allowed to read the dev server cross-origin. The first entry is Vite's own default
// (localhost and its subdomains, which covers Android's `http://tauri.localhost`); the iOS
// webview (`tauri://localhost`) and a device dialling TAURI_DEV_HOST are added to it. Any
// wider than this and an unrelated page in a browser could read the dev bundle, including
// every `SENTRY_*` variable `envPrefix` inlines into it.
const DEV_ORIGINS = [
    /^https?:\/\/(?:(?:[^:]+\.)?localhost|127\.0\.0\.1|\[::1\])(?::\d+)?$/,
    "tauri://localhost",
    ...(host ? [`http://${host}:1420`] : []),
];

// The boot preloader's two files are plain static assets: nothing hashes their
// filenames, so a webview serves a stale copy across reloads and app restarts unless
// the URL itself changes. Their combined content hash becomes the ?v= on both tags in
// app.html, so the URL moves exactly when the files do and never because an unrelated
// rebuild happened.
//
// Read from disk rather than tracked through the bundler because these deliberately are
// not bundle inputs — app-preloader.js is built by vite.preloader.config.ts, which `dev`
// and `build` both run first, and app-preloader.css is hand-written.
function preloaderVersion() {
    const hash = createHash("sha256");
    for (const name of PRELOADER_FILES) {
        try {
            hash.update(
                readFileSync(fileURLToPath(new URL(`./static/preloader/${name}`, import.meta.url))),
            );
        } catch {
            // Absent until the first `yarn preloader:build`. Hashing what exists still yields
            // a value that changes once the file lands.
        }
    }
    return hash.digest("hex").slice(0, 12);
}

// Set at module scope, not from a plugin hook: SvelteKit reads the environment in a
// `config` hook ordered 'pre', so a plugin of ours would always assign this after
// app.html had already been substituted.
process.env.PUBLIC_PRELOADER_VERSION = preloaderVersion();

// https://vitejs.dev/config/
export default defineConfig(async () => ({
    // Expose SENTRY_DSN to the frontend bundle without requiring a VITE_ prefix
    envPrefix: ["VITE_", "SENTRY_"],

    plugins: [
        sveltekit({
            preprocess: vitePreprocess(),
            // Tauri doesn't have a Node.js server to do proper SSR
            // so we will use adapter-static to prerender the app (SSG)
            // See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
            adapter: adapter(),
            alias: {
                // The Radial design system. Kit turns this into a tsconfig path too, so
                // `import { Mark } from "$radial/..."` resolves for svelte-check as well as
                // for the bundler. The standalone reference pages get the same alias from
                // vite.radial.config.ts.
                $radial: "src/radial",
            },
            // Updates arrive through the Tauri updater as a new binary; the bundle never changes
            // underneath a running app, so there is nothing for SvelteKit to poll for.
            version: { pollInterval: 0 },
        }),
        sentryVitePlugin({
            org: process.env.SENTRY_ORG,
            project: process.env.SENTRY_PROJECT,
            authToken: process.env.SENTRY_AUTH_TOKEN,
            disable: !process.env.SENTRY_AUTH_TOKEN,
            // The release the Rust side reports under, so source maps attach to webview events.
            release: { name: SentryReleaseName.resolve(process.env, CRATE_VERSION) },
        }),
    ],

    build: {
        // Required for Sentry source map uploads to produce meaningful stack traces
        sourcemap: true,
        // Android 11 WebView is Chrome ~87-90. Target Chrome 87 for safety.
        target: ["es2020", "chrome87"],
    },

    // SvelteKit route nodes are dynamically imported, so Vite's dep scanner never crawls
    // into +page.svelte's transitive imports at startup. A dependency discovered only on
    // the first navigation triggers a second optimization pass, whose "optimized
    // dependencies changed. reloading" races the in-flight route node import and serves it
    // malformed (SyntaxError). Pre-bundling in the first pass eliminates the race.
    optimizeDeps: {
        include: [
            "@sentry/browser",
            "@tauri-apps/api/core",
            "@tauri-apps/api/event",
            "@tauri-apps/plugin-log",
            "@tauri-apps/plugin-os",
            "@tauri-apps/plugin-store",
            "axios",
            "murmurhash3js",
        ],
    },

    // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
    //
    // 1. prevent vite from obscuring rust errors
    clearScreen: false,
    // 2. tauri expects a fixed port, fail if that port is not available
    server: {
        port: 1420,
        strictPort: true,
        cors: { origin: DEV_ORIGINS },
        // `true` rather than the address itself: bind every interface, not just that one.
        // A multi-homed host can hold two addresses on the same subnet with the same gateway
        // and different route metrics, and inbound can arrive on either -- listening on the
        // single address named in TAURI_DEV_HOST refuses the connection when it lands on the
        // other NIC, which looks identical to a firewall block. TAURI_DEV_HOST still decides
        // what the device dials and where HMR points; this only widens what is listening.
        host: host ? true : false,
        hmr: host
            ? {
                  protocol: "ws",
                  host,
                  port: 1421,
              }
            : undefined,
        watch: {
            // 3. tell vite to ignore watching `src-tauri`
            //
            // The radial gallery is a separate app on its own config (vite.radial.config.ts) and
            // nothing outside `src/radial/examples/` imports it, so an edit there can only ever cost
            // the running client a reload it has no reason to perform. `dist-radial/` is that app's
            // build output, rewritten wholesale — one `radial:build` otherwise reloads the client
            // once per emitted asset.
            //
            // Only `examples/` is excluded, not `src/radial/`: the kit's components, controllers and
            // CSS underneath it are real app imports and must keep hot-reloading.
            //
            // Appended to Vite's own defaults rather than replacing them — `resolvedWatchOptions`
            // merges this list with `**/.git/**`, `**/node_modules/**` and the cache dir.
            ignored: ["**/src-tauri/**", "**/dist-radial/**", "**/src/radial/examples/**"],
        },
    },
}));
