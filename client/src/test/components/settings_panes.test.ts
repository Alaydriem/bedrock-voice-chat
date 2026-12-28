import { render, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invokeCalls, mockInvoke } from "../tauri";

vi.mock("@tauri-apps/plugin-store", () => ({
    Store: {
        load: async () => ({
            get: async () => "https://bvc.example.com",
            set: async () => {},
            save: async () => {},
        }),
    },
}));

vi.mock("@tauri-apps/plugin-os", () => ({ platform: () => "windows" }));
const openUrl = vi.fn(async (_url: string) => {});
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

const { default: AboutPane } = await import("../../components/settings/panes/AboutPane.svelte");
const { default: RecordingsPane } =
    await import("../../components/settings/panes/RecordingsPane.svelte");
const { default: LibraryPane } = await import("../../components/settings/panes/LibraryPane.svelte");
const { default: WebSocketPane } =
    await import("../../components/settings/panes/WebSocketPane.svelte");
const { SentryManager } = await import("../../js/sentry");
const { default: HelpLinks } = await import("../../js/app/HelpLinks");

function mount(component: unknown, props: Record<string, unknown> = {}) {
    const host = document.createElement("div");
    document.body.append(host);
    render(component as never, { target: host, props } as never);
    return {
        host,
        text: () => host.textContent ?? "",
        button: (label: string) =>
            host.querySelector<HTMLButtonElement>(`[aria-label^="${label}"]`),
    };
}

function session(overrides: Record<string, unknown> = {}) {
    const { file_size_mb = 412, exportable = true, ...manifest } = overrides;
    return {
        file_size_mb,
        exportable,
        recording_path: "C:/recordings/01J8Z9",
        session_data: {
            session_id: "01J8Z9",
            start_timestamp: 1_753_732_440_000,
            end_timestamp: null,
            duration_ms: 6_128_000,
            emitter_player: "Alaydriem",
            participants: ["Alaydriem", "Petra"],
            jukebox_participants: [],
            created_at: "1753732440",
            recording_version: "1",
            name: null,
            ...manifest,
        },
    };
}

function sound(overrides: Record<string, unknown> = {}) {
    return {
        id: "snd_airhorn",
        original_filename: "airhorn.ogg",
        uploader: { gamertag: "Petra" },
        duration_ms: 2000,
        file_size_bytes: 31_744,
        game: "minecraft",
        created_at: 1_753_732_440,
        ...overrides,
    };
}

beforeEach(() => {
    mockInvoke({});
});

describe("RecordingsPane", () => {
    it("identifies an unnamed session by when it happened, never by its id", async () => {
        mockInvoke({ get_recording_sessions: () => [session()] });
        const view = mount(RecordingsPane);
        await waitFor(() => expect(view.text()).toContain("Recorded"));
        expect(view.text()).not.toContain("01J8Z9");
    });

    it("prefers the name once one is set", async () => {
        mockInvoke({ get_recording_sessions: () => [session({ name: "Nether run" })] });
        const view = mount(RecordingsPane);
        await waitFor(() => expect(view.text()).toContain("Nether run"));
    });

    const track = (display: string, kind: string, keys: string[] = [`minecraft:${display}`]) => ({
        keys,
        display,
        kind,
    });

    /**
     * Open the first session and wait for its tracks. The screen renders before the track
     * list arrives, so waiting on the button alone races the fetch behind it.
     */
    async function openFirst(view: ReturnType<typeof mount>) {
        await waitFor(() => expect(view.host.querySelector("tbody tr")).not.toBeNull());
        view.host.querySelector<HTMLElement>("tbody tr")?.click();
        await waitFor(() =>
            expect(view.host.querySelector(".rad-tracklist .rad-checkbox")).not.toBeNull(),
        );
    }

    const go = (view: ReturnType<typeof mount>) =>
        view.host.querySelector<HTMLButtonElement>("[data-export-go]");

    it("opens a session from its row and lists the tracks that session can write", async () => {
        mockInvoke({
            get_recording_sessions: () => [session()],
            get_recording_tracks: () => [track("Alaydriem", "Own"), track("Petra", "Player")],
        });
        const view = mount(RecordingsPane);
        await openFirst(view);

        expect(view.text()).toContain("Petra");
        expect(go(view)?.textContent).toContain("Export 2 tracks");
    });

    // The regression this replaces: your own voice was recorded and could never be picked.
    it("offers your own voice as a track", async () => {
        mockInvoke({
            get_recording_sessions: () => [session()],
            get_recording_tracks: () => [track("Alaydriem", "Own")],
        });
        const view = mount(RecordingsPane);
        await openFirst(view);

        expect(view.host.querySelector('[aria-label="Alaydriem"]')).not.toBeNull();
    });

    it("refuses to export when nothing is ticked", async () => {
        mockInvoke({
            get_recording_sessions: () => [session()],
            get_recording_tracks: () => [track("Petra", "Player")],
        });
        const view = mount(RecordingsPane);
        await openFirst(view);

        view.host.querySelector<HTMLElement>("[data-track-none]")?.click();

        await waitFor(() => expect(go(view)?.disabled).toBe(true));
    });

    it("sends the keys behind a track, not the name on the checkbox", async () => {
        mockInvoke({
            get_recording_sessions: () => [session()],
            get_recording_tracks: () => [
                track("Jukebox", "Jukebox", ["jukebox:rain", "jukebox:sting"]),
            ],
            export_recording: () => ({ written: ["Jukebox"], failed: [] }),
        });
        const view = mount(RecordingsPane);
        await openFirst(view);

        go(view)?.click();

        await waitFor(() => {
            const call = invokeCalls().find((c) => c.cmd === "export_recording");
            expect(call?.args).toMatchObject({
                tracks: [{ keys: ["jukebox:rain", "jukebox:sting"] }],
            });
        });
    });

    it("names the tracks that failed instead of reporting a clean export", async () => {
        mockInvoke({
            get_recording_sessions: () => [session()],
            get_recording_tracks: () => [track("Alaydriem", "Own"), track("Petra", "Player")],
            export_recording: () => ({
                written: ["Alaydriem"],
                failed: [{ track: "Petra", reason: "no such file" }],
            }),
        });
        const view = mount(RecordingsPane);
        await openFirst(view);

        go(view)?.click();

        await waitFor(() => expect(view.text()).toContain("Petra failed"));
    });

    // Still being written, or written by a build whose format this one cannot read.
    // Either way it can be named and deleted, but exporting it would produce nothing.
    it("says why a session cannot be exported rather than only disabling the button", async () => {
        mockInvoke({
            get_recording_sessions: () => [session({ exportable: false })],
            get_recording_tracks: () => [track("Alaydriem", "Own")],
        });
        const view = mount(RecordingsPane);
        await openFirst(view);

        expect(view.text()).toContain("This recording cannot be exported");
        expect(go(view)?.disabled).toBe(true);
    });

    it("goes back to the table without losing the list", async () => {
        mockInvoke({
            get_recording_sessions: () => [session({ name: "Nether run" })],
            get_recording_tracks: () => [track("Alaydriem", "Own")],
        });
        const view = mount(RecordingsPane);
        await openFirst(view);

        view.host.querySelector<HTMLElement>("[data-rec-back]")?.click();

        await waitFor(() => expect(view.text()).toContain("Nether run"));
        expect(view.host.querySelector("tbody tr")).not.toBeNull();
    });

    // Empty is a different screen from a folder that could not be read.
    it("says how a recording gets here when there are none", async () => {
        mockInvoke({ get_recording_sessions: () => [] });
        const view = mount(RecordingsPane);
        await waitFor(() => expect(view.text()).toContain("Nothing recorded yet"));
    });

    it("gives a reason and a retry when the folder cannot be read", async () => {
        mockInvoke({
            get_recording_sessions: () => {
                throw new Error("Failed to read recordings directory");
            },
        });
        const view = mount(RecordingsPane);
        await waitFor(() => expect(view.text()).toContain("Couldn't read your recordings"));
        expect(view.text()).toContain("Failed to read recordings directory");
    });

    function policy(recordingAllowed: boolean) {
        return () => ({
            voiceMode: "openMic",
            pttActive: false,
            inputMuted: false,
            outputMuted: false,
            recording: false,
            jukeboxPlaying: false,
            recordingAllowed,
        });
    }

    it("explains why recording is unavailable on a server that disallows it", async () => {
        mockInvoke({
            get_recording_sessions: () => [session()],
            voice_runtime_state: policy(false),
        });
        const view = mount(RecordingsPane);

        await waitFor(() => expect(view.text()).toContain("This server does not allow recording"));
    });

    // Turning recording off must not read as losing what was already recorded.
    it("still lists and offers to export existing sessions when recording is disallowed", async () => {
        mockInvoke({
            get_recording_sessions: () => [session({ name: "Nether run" })],
            get_recording_tracks: () => [track("Alaydriem", "Own")],
            voice_runtime_state: policy(false),
        });
        const view = mount(RecordingsPane);

        await waitFor(() => expect(view.text()).toContain("Nether run"));
        await openFirst(view);
        expect(go(view)?.disabled).toBe(false);
    });

    it("shows no notice where the server allows recording", async () => {
        mockInvoke({
            get_recording_sessions: () => [session()],
            voice_runtime_state: policy(true),
        });
        const view = mount(RecordingsPane);

        await waitFor(() => expect(view.text()).toContain("Recorded"));
        expect(view.host.querySelector(".rad-callout--warn")).toBeNull();
    });
});

describe("LibraryPane", () => {
    function library(permissions: string[], items = [sound()], total = items.length) {
        mockInvoke({
            get_credential: () => JSON.stringify({ allowed: permissions }),
            list_audio_files: () => ({ items, total, page: 1, page_size: 8 }),
        });
    }

    it("shows the sound id, because that is what the jukebox command takes", async () => {
        library(["audio_upload", "audio_delete"]);
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.text()).toContain("snd_airhorn"));
    });

    // A delete button shown to somebody the server will refuse is a button that fails
    // after they press it. Preview and copy stay: neither changes anything.
    it("hides upload and delete from a reader who cannot use them", async () => {
        library([]);
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.text()).toContain("airhorn.ogg"));
        // Absent, not explained. A reader who cannot upload does not need a paragraph
        // saying so — the table they can read is the whole answer.
        expect(view.text()).not.toContain("Add a sound");
        expect(view.button("Delete")).toBeNull();
        expect(view.button("Play")).not.toBeNull();
        expect(view.button("Copy id")).not.toBeNull();
    });

    it("offers upload and delete to somebody who can use them", async () => {
        library(["audio_upload", "audio_delete"]);
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.button("Delete")).not.toBeNull());
        expect(view.text()).toContain("Add a sound");
    });

    // A permission read that fails must not hand out permissions.
    it("gives nothing away when the permissions cannot be read", async () => {
        mockInvoke({
            get_credential: () => {
                throw new Error("no credential");
            },
            list_audio_files: () => ({ items: [sound()], total: 1, page: 1, page_size: 8 }),
        });
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.text()).toContain("airhorn.ogg"));
        expect(view.button("Delete")).toBeNull();
    });

    // Two renderings, one row list. A sound present in the table and missing from the cards
    // would be invisible on exactly one form factor, which is the kind of gap nobody notices
    // until a phone is the only thing to hand.
    it("renders every sound in both the table and the card list", async () => {
        library(
            ["audio_delete"],
            [sound(), sound({ id: "snd_bell", original_filename: "bell.ogg" })],
            2,
        );
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.host.querySelectorAll(".rad-datacard")).toHaveLength(2));
        expect(view.host.querySelectorAll(".rad-table tbody tr")).toHaveLength(2);

        const cardIds = [...view.host.querySelectorAll(".rad-datacard__id")].map((el) =>
            el.textContent?.trim(),
        );
        expect(cardIds.sort()).toEqual(["snd_airhorn", "snd_bell"]);
    });

    // The card promotes the id because that is what the jukebox command takes, and drops the
    // four context columns to one meta line rather than to four columns nobody can reach.
    it("gives the card the same actions as the row", async () => {
        library(["audio_delete"]);
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.host.querySelector(".rad-datacard")).not.toBeNull());

        const card = view.host.querySelector(".rad-datacard__actions");
        expect(card?.querySelector('[aria-label^="Play"]')).not.toBeNull();
        expect(card?.querySelector('[aria-label^="Copy id"]')).not.toBeNull();
        expect(card?.querySelector('[aria-label^="Delete"]')).not.toBeNull();
    });

    it("keeps delete out of the card for a reader who cannot delete", async () => {
        library([]);
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.host.querySelector(".rad-datacard")).not.toBeNull());

        const card = view.host.querySelector(".rad-datacard__actions");
        expect(card?.querySelector('[aria-label^="Delete"]')).toBeNull();
        expect(card?.querySelector('[aria-label^="Play"]')).not.toBeNull();
    });

    // An empty library and a search that matched nothing are different problems.
    it("distinguishes an empty library from a search that found nothing", async () => {
        library(["audio_delete"], [], 0);
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.text()).toContain("No sounds yet"));
    });

    // The server reads `page` as an index. Asking for 1 returned nothing, so a freshly
    // uploaded pair of sounds showed as "2 sounds" over an empty table.
    it("asks for the first page as the server counts it", async () => {
        library(["audio_delete"]);
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.text()).toContain("airhorn.ogg"));

        const call = invokeCalls().find((c) => c.cmd === "list_audio_files");
        expect((call?.args as { query: { page: number } }).query.page).toBe(0);
    });
});

describe("LibraryPane preview", () => {
    class StubAudio {
        static pauses = 0;
        src: string;
        constructor(src: string) {
            this.src = src;
        }
        addEventListener(): void {}
        async play(): Promise<void> {}
        pause(): void {
            StubAudio.pauses += 1;
        }
    }

    let original: unknown;

    beforeEach(() => {
        StubAudio.pauses = 0;
        original = globalThis.Audio;
        globalThis.Audio = StubAudio as unknown as typeof Audio;
        mockInvoke({
            get_credential: () => JSON.stringify({ allowed: ["audio_delete"] }),
            list_audio_files: () => ({
                items: [sound(), sound({ id: "snd_bell", original_filename: "bell.ogg" })],
                total: 40,
                page: 0,
                page_size: 8,
            }),
            get_audio_stream_url: () => "https://bvc.example.com/stream",
        });
    });

    afterEach(() => {
        globalThis.Audio = original as typeof Audio;
    });

    // A track started from a table has nowhere else to be stopped from.
    it("turns the play button into a stop button while it plays", async () => {
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.button("Play airhorn.ogg")).not.toBeNull());

        view.button("Play airhorn.ogg")?.click();
        await waitFor(() => expect(view.button("Stop airhorn.ogg")).not.toBeNull());
        expect(view.button("Play airhorn.ogg")).toBeNull();
        // The row that is not playing keeps its play button.
        expect(view.button("Play bell.ogg")).not.toBeNull();
    });

    it("stops the track when its own button is pressed again", async () => {
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.button("Play airhorn.ogg")).not.toBeNull());

        view.button("Play airhorn.ogg")?.click();
        await waitFor(() => expect(view.button("Stop airhorn.ogg")).not.toBeNull());
        view.button("Stop airhorn.ogg")?.click();
        await waitFor(() => expect(view.button("Play airhorn.ogg")).not.toBeNull());
        expect(StubAudio.pauses).toBe(1);
    });

    // The rows are replaced, so the button holding the only way to stop it goes with them.
    it("stops the track when the page changes", async () => {
        const view = mount(LibraryPane);
        await waitFor(() => expect(view.button("Play airhorn.ogg")).not.toBeNull());

        view.button("Play airhorn.ogg")?.click();
        await waitFor(() => expect(view.button("Stop airhorn.ogg")).not.toBeNull());

        const next = [...view.host.querySelectorAll<HTMLElement>(".rad-pager__pages button")].find(
            (b) => b.textContent?.trim() === "2",
        );
        expect(next).not.toBeUndefined();
        next?.click();

        await waitFor(() => expect(StubAudio.pauses).toBe(1));
        expect(view.button("Stop airhorn.ogg")).toBeNull();
    });
});

describe("WebSocketPane", () => {
    function server(extra: Record<string, (args: never) => unknown> = {}) {
        mockInvoke({
            websocket_clients: () => [],
            update_websocket_config: () => null,
            restart_websocket_external: () => null,
            generate_encryption_key: () => "a-token",
            bedrock_list_interfaces: () => [{ name: "wlan0", ip: "192.168.1.24", is_ipv4: true }],
            ...extra,
        });
    }

    /**
     * There is no enable step to gate the pane behind any more.
     *
     * The server is bound for the life of the process, so an address and a token are always
     * facts about a listener that exists — where before they described one that might not be
     * there. Hiding them was correct then and would be a blank pane now.
     */
    it("shows the address and the token without an enable step", async () => {
        server();
        const view = mount(WebSocketPane);
        await waitFor(() => expect(view.text()).toContain("Access token"));
        const address = view.host.querySelector<HTMLInputElement>('[aria-label="Address"]');
        expect(address?.value).toContain("ws://127.0.0.1");
        expect(view.text()).toContain("Connected clients");
    });

    // The loopback address is the one that works while the server answers only this device, so
    // the network candidates must not be offered until they can be reached.
    it("offers the network addresses only once external access is allowed", async () => {
        server();
        const view = mount(WebSocketPane);
        await waitFor(() => expect(view.text()).toContain("Address"));
        expect(view.text()).not.toContain("192.168.1.24");

        view.host.querySelector<HTMLElement>('[aria-label="Allow external connections"]')?.click();
        await waitFor(() => expect(view.text()).toContain("192.168.1.24"));
    });

    it("says so when nothing has connected yet", async () => {
        server();
        const view = mount(WebSocketPane);
        await waitFor(() => expect(view.text()).toContain("Nothing is connected yet"));
    });
});

describe("AboutPane", () => {
    it("the switch covers usage only", async () => {
        mockInvoke({
            i18n_locales: () => [],
            i18n_load: () => null,
            get_app_info: () => ({ app_version: "1.0.0", protocol_version: "3.0.0" }),
            get_telemetry: () => true,
            get_platform_id: () => "b6f1c0e2-4d33-4a71-9c58-2f0e9a71d55c",
        });
        const view = mount(AboutPane, {
            updates: {
                state: {
                    subscribe: (run: (v: unknown) => void) => (run({ kind: "idle" }), () => {}),
                },
            },
        });

        await waitFor(() =>
            expect(
                view.host.querySelector('[role="switch"][aria-label="Send anonymous usage"]'),
            ).not.toBeNull(),
        );
        expect(view.text()).toContain("Crash and error reports are always sent.");
        expect(view.host.innerHTML).not.toContain("usage and crash reports");
    });

    it.each([true, false])(
        "says when a press from %s is not saved and shows the real value",
        async (stored) => {
            mockInvoke({
                i18n_locales: () => [],
                i18n_load: () => null,
                get_app_info: () => ({ app_version: "1.0.0", protocol_version: "3.0.0" }),
                get_telemetry: () => stored,
                get_platform_id: () => "b6f1c0e2-4d33-4a71-9c58-2f0e9a71d55c",
                track_event: () => null,
                set_telemetry: () => {
                    throw new Error("disk full");
                },
            });
            const view = mount(AboutPane, {
                updates: {
                    state: {
                        subscribe: (run: (v: unknown) => void) => (
                            run({ kind: "idle" }),
                            () => {}
                        ),
                    },
                },
            });
            const toggle = () =>
                view.host.querySelector<HTMLButtonElement>(
                    '[role="switch"][aria-label="Send anonymous usage"]',
                )!;
            await waitFor(() => expect(toggle().getAttribute("aria-checked")).toBe(`${stored}`));

            toggle().click();

            await waitFor(() =>
                expect(view.host.querySelector('[role="alert"]')?.textContent).toContain(
                    "Your choice could not be saved. Try again.",
                ),
            );
            expect(toggle().getAttribute("aria-checked")).toBe(`${stored}`);
        },
    );

    function about() {
        mockInvoke({
            i18n_locales: () => [],
            i18n_load: () => null,
            get_app_info: () => ({ app_version: "1.0.0", protocol_version: "3.0.0" }),
            get_telemetry: () => true,
            get_platform_id: () => "b6f1c0e2-4d33-4a71-9c58-2f0e9a71d55c",
        });
        return mount(AboutPane, {
            updates: {
                state: {
                    subscribe: (run: (v: unknown) => void) => (run({ kind: "idle" }), () => {}),
                },
            },
        });
    }

    const labelled = (view: ReturnType<typeof mount>, label: string) =>
        [...view.host.querySelectorAll<HTMLButtonElement>("button")].find(
            (b) => b.textContent?.trim() === label,
        );

    it("About opens the feedback form", async () => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(true);
        const view = about();
        await waitFor(() => expect(labelled(view, "Send feedback")).toBeDefined());
        expect(view.host.querySelector('[role="dialog"]')).toBeNull();

        labelled(view, "Send feedback")!.click();

        await waitFor(() => expect(view.host.querySelector('[role="dialog"]')).not.toBeNull());
        expect(view.host.querySelector("textarea")).not.toBeNull();
    });

    // The root layout mounts last, so reporting starts after a screen that loads with it.
    it("offers feedback when error reporting starts just after the pane mounts", async () => {
        const available = vi.spyOn(SentryManager, "isAvailable").mockReturnValue(false);
        const view = about();
        available.mockReturnValue(true);

        await waitFor(() => expect(labelled(view, "Send feedback")).toBeDefined());
    });

    it("no Sentry key hides the About entry", async () => {
        vi.spyOn(SentryManager, "isAvailable").mockReturnValue(false);
        const view = about();
        await waitFor(() => expect(view.host.querySelector('[role="switch"]')).not.toBeNull());

        expect(labelled(view, "Send feedback")).toBeUndefined();
    });

    it("About links open in the browser", async () => {
        openUrl.mockClear();
        const view = about();
        const cards = [...view.host.querySelectorAll<HTMLButtonElement>(".rad-link-card")];
        for (const card of cards) card.click();

        expect(openUrl.mock.calls.map(([url]) => url)).toEqual([
            "https://github.com/alaydriem/bedrock-voice-chat/issues",
            "https://discord.gg/CdtchD5zxr",
            HelpLinks.PRIVACY,
            HelpLinks.WIKI,
        ]);
    });
});
