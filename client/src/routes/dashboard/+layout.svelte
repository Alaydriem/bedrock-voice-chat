<script lang="ts">
    import { I18n } from "#lib/i18n/index.js";
    import "../../css/app.css";
    import { onDestroy, onMount, setContext, type Snippet } from "svelte";
    import { get } from "svelte/store";
    import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
    import { error as logError, info } from "@charlesportwoodii/tauri-plugin-curia";
    import { goto } from "$app/navigation";
    import { page } from "$app/state";
    import Cover from "../../components/shell/Cover.svelte";
    import { SettingsRoute } from "../../js/app/settings/SettingsRoute";
    import { SettingsNavigation } from "../../js/app/settings/SettingsNavigation";
    import { SETTINGS_NAV_KEY } from "../../js/app/shell/SettingsNavigationContext";
    import PlatformDetector from "../../js/app/utils/PlatformDetector";
    import { UpdateStatus } from "../../js/app/settings/UpdateStatus";
    import { UpdatePoller } from "../../js/app/shell/UpdatePoller";
    import { UPDATE_STATUS_KEY } from "../../js/app/shell/UpdateStatusContext";
    import { AUDIO_SETTINGS_KEY } from "../../js/app/shell/AudioSettingsContext";
    import { AudioSettingsManager } from "../../js/app/managers/settings/AudioSettingsManager";
    import { BEDROCK_MANAGER_KEY } from "../../js/app/shell/BedrockManagerContext";
    import { BedrockManagerHolder } from "../../js/app/shell/BedrockManagerHolder";
    import JukeboxChip from "../../components/dashboard/JukeboxChip.svelte";
    import { BootTimeline } from "../../js/app/shell/BootTimeline";
    import type { SelfSnapshot } from "$radial/core/controllers/SelfState";
    import type { LevelSource } from "$radial/core/sources/LevelSource";
    import { ConstantLevelSource } from "$radial/core/sources/LevelSource";
    import { PlayerHue } from "$radial/core/sources/PlayerHue";
    import { ChatManager } from "../../js/app/chat/ChatManager";
    import type { ChatLine } from "../../js/app/chat/ChatLine";
    import type { ChatRejectionState, ChatTarget } from "../../js/app/chat/ChatTarget";
    import type { WorldAssociations } from "../../js/app/chat/WorldLabel";
    import RadFrame from "../../components/shell/RadFrame.svelte";
    import ChatDock from "../../components/dashboard/ChatDock.svelte";
    import DashboardScreen from "../../components/dashboard/DashboardScreen.svelte";
    import GroupsPanel from "../../components/dashboard/GroupsPanel.svelte";
    import AdmissionStack from "../../components/dashboard/AdmissionStack.svelte";
    import JoinProtectedDialog from "../../components/dashboard/JoinProtectedDialog.svelte";
    import LeavePrivateGroupDialog from "../../components/dashboard/LeavePrivateGroupDialog.svelte";
    import type { AdmissionCardState } from "../../js/app/dashboard/AdmissionStackView";
    import NearbyRing from "../../components/dashboard/NearbyRing.svelte";
    import Roster from "../../components/dashboard/Roster.svelte";
    import StatusPanel from "../../components/dashboard/StatusPanel.svelte";
    import Notification from "../../components/events/Notification.svelte";
    import Dashboard from "../../js/app/dashboard.ts";
    import { PlayerPresenceManager } from "../../js/app/components/dashboard/presence.ts";
    import { EarshotFallback } from "../../js/app/dashboard/EarshotFallback";
    import type { HeardPlayer } from "../../js/app/dashboard/HeardPlayer";
    import { HeardPlayers } from "../../js/app/dashboard/HeardPlayers";
    import Analytics from "../../js/app/analytics";
    import { DiagnosticsManager, type LinkHealth } from "../../js/app/dashboard/DiagnosticsManager";
    import { GroupsView } from "../../js/app/dashboard/GroupsView";
    import type { GroupRowView } from "../../js/app/dashboard/GroupRowView";
    import {
        type JoinFlow,
        ProtectedGroupManager,
        type ProtectResult,
    } from "../../js/app/managers/ProtectedGroupManager";
    import type { NearbyPlayer } from "../../js/app/dashboard/NearbyPlayer";
    import type { RailServer } from "../../js/app/dashboard/RailView";
    import { RosterHandoff } from "../../js/app/dashboard/RosterHandoff";
    import { RosterView } from "../../js/app/dashboard/RosterView";
    import { AddServerRoute } from "../../js/app/serverList/AddServerRoute";
    import GameNameUtils from "../../js/app/utils/GameNameUtils";

    interface Props {
        children?: Snippet;
    }
    let { children }: Props = $props();

    /**
     * Settings is a child route, so it is on screen exactly when the URL says so.
     *
     * Deriving this from the path rather than holding a flag is what makes the back
     * gesture, a deep link and the rail's gear all do the same thing without any of them
     * knowing about the others.
     */
    const coverOpen = $derived(page.url.pathname.startsWith(SettingsRoute.base));

    let app = $state<Dashboard | null>(null);
    let presence: PlayerPresenceManager | undefined;
    const heardPlayers = new HeardPlayers();
    const diagnostics = new DiagnosticsManager();
    const groupsView = new GroupsView();
    const protectedGroups = new ProtectedGroupManager();
    const unsubs: Array<() => void> = [];

    /** The protected group's own roster, epoch code and last lost reason, from the app's Rust side. */
    let protectedRoster = $state<readonly string[]>([]);
    let protectedActive = $state(false);
    let safetyCode = $state<string | null>(null);
    let protectedNotice = $state<string | null>(null);
    /** The join dialog, while this client asks to join a protected group. */
    let joinFlow = $state<JoinFlow | null>(null);
    /** Join request cards, while this client is a member others ask. */
    let admissionCards = $state<readonly AdmissionCardState[]>([]);
    let admissionWaiting = $state(0);

    /**
     * One per session, so the nav badge and the About row read the same object and the check does
     * not restart every time settings is opened. Published rather than passed: the settings
     * screen is a descendant route, and a layout cannot hand props to a page.
     */
    const updates = new UpdateStatus();
    const updatePoller = new UpdatePoller(updates);
    setContext(UPDATE_STATUS_KEY, updates);

    /**
     * One per session, for the same reason. The jukebox chip in the header and the Audio pane
     * behind the settings cover can both be mounted at once, and two instances would hold two sets
     * of stores that disagree about the same setting.
     */
    const audioSettings = new AudioSettingsManager();
    setContext(AUDIO_SETTINGS_KEY, audioSettings);

    /**
     * One per session, and nothing is built until the Connect pane asks for it.
     *
     * Held here rather than on the settings screen because the connection log lives on the
     * manager: a screen-owned manager was destroyed every time settings closed, so the log
     * came back empty while the proxy was still running.
     */
    const bedrockHolder = new BedrockManagerHolder();
    setContext(BEDROCK_MANAGER_KEY, bedrockHolder);

    /**
     * One per session, because it holds whether this session pushed the entries beneath the
     * screen showing now. A second instance would answer that wrongly and pop past the
     * dashboard. Published because the layout opens settings and the settings routes leave it.
     */
    const settingsNav = new SettingsNavigation(
        (href, opts) => goto(href, opts),
        (delta) => history.go(delta),
        () => new PlatformDetector().mobile(),
    );
    setContext(SETTINGS_NAV_KEY, settingsNav);

    let servers = $state<readonly RailServer[]>([]);
    let player = $state("");

    /**
     * Server chat. Only the no-net Bedrock path is live: the proxy observes the realm directly,
     * so nothing is relayed through the BVC server and nothing is stored.
     */
    let chatManager: ChatManager | null = null;
    let chatLines = $state<ChatLine[]>([]);
    let chatTarget = $state<ChatTarget>({ kind: "unavailable", reason: "Not connected" });
    let chatRejection = $state<ChatRejectionState | null>(null);
    // Remembered world names. Most worlds report a level name that identifies nobody, so the
    // labels come from what the reader picked in BVC Connect.
    let chatAssociations = $state<WorldAssociations>({});
    let chatUnread = $state(0);
    let chatOpen = $state(false);
    /**
     * The same client, as `game:gamertag`.
     *
     * Held beside `player` rather than instead of it: the top bar shows a gamertag, and every
     * comparison against something the server sent needs the form the certificate carried.
     */
    let identity = $state("");
    let currentHost = $state("");
    let ready = $state(false);
    let scope = $state(120);

    let inEarshot = $state<readonly NearbyPlayer[]>([]);
    let approaching = $state<readonly NearbyPlayer[]>([]);
    let feedAll = $state<readonly NearbyPlayer[]>([]);
    let heard = $state<readonly HeardPlayer[]>([]);
    let groupRows = $state<readonly GroupRowView[]>([]);
    let joinedId = $state<string | null>(null);
    let now = $state(Date.now());

    /** The one avatar expanded for adjustment, by CN name. */
    let opened = $state<string | null>(null);
    let statusOpen = $state(false);
    let reconnecting = $state(false);

    let snapshot = $state<
        import("../../js/bindings/LinkDiagnosticsSnapshot").LinkDiagnosticsSnapshot | null
    >(null);
    let voice = $state<import("../../js/app/dashboard/SelfController").VoiceDiagnostics | null>(
        null,
    );
    let health = $state<LinkHealth>({ connected: true, reconnecting: false });

    /**
     * The roster, gated on the link.
     *
     * A card that survives a dead link asserts that person can hear you. That is the misleading
     * kind of wrong — it keeps somebody talking into nothing — so the screen falls back to the ring
     * and says so. Gated here rather than by clearing the managers, so everything is still there
     * the moment the link returns and nothing has to be re-fetched.
     */
    const linkUp = $derived(health.connected);
    const nearby = $derived<readonly NearbyPlayer[]>(linkUp ? inEarshot : []);
    const nearing = $derived<readonly NearbyPlayer[]>(linkUp ? approaching : []);

    let selfState = $state<SelfSnapshot>({
        muted: false,
        deafened: false,
        recording: false,
        mode: "activated",
        holding: false,
        transmitting: true,
        recordAllowed: true,
    });

    const groupName = $derived(groupRows.find((g) => g.joined)?.name ?? "");
    const inGroup = $derived(groupRows.find((g) => g.joined));

    /**
     * Group members as roster entries.
     *
     * A channel member is at full volume whatever the distance, which is what a channel is for,
     * so they are shown without one rather than with a number that does not govern anything.
     */
    const groupRoster = $derived<readonly NearbyPlayer[]>(
        (linkUp ? (inGroup?.members ?? []) : [])
            .filter((member) => member.name !== identity)
            .map((member) => ({
                name: member.name,
                gamertag: member.gamertag,
                game: "minecraft",
                hue: "var(--color-rad-brand-lift)",
                presence: "voice" as const,
                distance: 0,
                bearing: 0,
                elevation: 0,
                inEarshot: true,
            })),
    );

    /**
     * Earshot, with the group taken out of it.
     *
     * Somebody in your group who is also standing next to you satisfied both lists and got a card in
     * each — the same person twice, once at full volume and once with a distance beside them. The
     * distance was the misleading half: a channel routes their audio whatever it says, so the number
     * described nothing that was happening.
     *
     * The group wins because it is the stronger statement. Compared on the canonical identity,
     * which both lists now carry: channel membership from the certificate's Common Name, the
     * position feed from the same composition. On the bare gamertag this would also have hidden
     * one game prefix's Bob from earshot because the same gamertag under another was in the group.
     */
    const groupTags = $derived(new Set(groupRoster.map((member) => member.name)));
    const heardEarshot = $derived<readonly NearbyPlayer[]>(
        linkUp ? EarshotFallback.of(feedAll, heard, new Set([identity, ...groupTags])) : [],
    );
    const earshot = $derived<readonly NearbyPlayer[]>(
        [...nearby, ...heardEarshot].filter((person) => !groupTags.has(person.name)),
    );

    // Counted off the list it names, so the number in the top bar and the number on the section
    // rule cannot disagree about the same room.
    const headline = $derived(RosterView.headline(earshot.length, nearing.length));

    const silent = new ConstantLevelSource(0);
    function sourceFor(name: string): LevelSource {
        return app?.levels?.for(name) ?? silent;
    }

    let nearbyRing = $state<ReturnType<typeof NearbyRing> | null>(null);
    let rosterEl = $state<HTMLElement | null>(null);

    /** Cards waiting for their flyer. Held back so the mark reads as becoming the card. */
    let pending = $state<ReadonlySet<string>>(new Set());

    const handoff = new RosterHandoff((player) => nearbyRing?.pointFor(player) ?? null);

    /** Everyone currently holding a card, which is what flies in either direction. */
    const carded = $derived<readonly NearbyPlayer[]>([...groupRoster, ...earshot]);

    /**
     * The flight between the ring and the roster.
     *
     * Two halves, because the two directions need opposite moments. Departures have to be measured
     * before Svelte removes the cards — a detached element measures as 0x0 at the origin, which
     * would fling every flyer out of the top-left corner — so `$effect.pre` reads them while they
     * are still on screen. Arrivals need the card to exist first, so the plain `$effect` does those
     * after the DOM has settled.
     */
    $effect.pre(() => {
        handoff.capture(rosterEl, carded.length > 0);
    });

    $effect(() => {
        const flying = handoff.settle(rosterEl, carded, (name) => {
            const next = new Set(pending);
            next.delete(name);
            pending = next;
        });
        if (flying) pending = flying;
    });

    /**
     * Per-player gain and mute, held reactively.
     *
     * Reading these through `playerManager.get()` inside the template was a plain function call
     * with no dependency behind it, so pressing mute changed the store and re-rendered nothing —
     * the button never turned red because the card never re-ran.
     */
    let settings = $state<Map<string, { gain: number; muted: boolean }>>(new Map());

    function gainFor(name: string): number {
        return settings.get(GameNameUtils.canonical(name))?.gain ?? 1;
    }

    function mutedFor(name: string): boolean {
        return settings.get(GameNameUtils.canonical(name))?.muted ?? false;
    }

    onMount(() => {
        const instance = new Dashboard();
        app = instance;
        window.App = instance;
        window.dispatchEvent(new CustomEvent("app:mounted"));

        const clock = setInterval(() => (now = Date.now()), 1_000);
        unsubs.push(() => clearInterval(clock));

        // Outside the initialize chain: a dashboard that could not connect should still learn that
        // a newer build exists, which may be the reason it could not.
        updatePoller.start();
        unsubs.push(() => updatePoller.stop());

        // Outside the initialize chain too: the jukebox controls read persisted values and do not
        // need a connection to be meaningful.
        void audioSettings.initialize();

        instance
            .initialize()
            .then(async (landing) => {
                // The overlay stays up over a redirect. Lifting it there shows a dashboard already on
                // its way to the sign-in or an error page.
                if (landing.kind === "navigate") {
                    BootTimeline.shared().mark(`REDIRECTED: ${landing.href}`);
                    BootTimeline.shared().report();
                    // Replaced, not pushed: this dashboard never became a screen, so an entry for
                    // it is one back can only bounce off.
                    window.location.replace(landing.href);
                    return;
                }

                servers = instance.rail;
                player = instance.gamertag;

                chatManager = new ChatManager(instance.gamertag);
                unsubs.push(chatManager.lines.subscribe((v) => (chatLines = v)));
                unsubs.push(chatManager.target.subscribe((v) => (chatTarget = v)));
                unsubs.push(chatManager.rejection.subscribe((v) => (chatRejection = v)));
                unsubs.push(chatManager.associations.subscribe((v) => (chatAssociations = v)));
                unsubs.push(chatManager.unread.subscribe((v) => (chatUnread = v)));
                void chatManager.startLocal();
                identity = instance.identity;
                currentHost = instance.host();
                scope = instance.feedScope;

                if (instance.selfController) {
                    unsubs.push(instance.selfController.state.subscribe((s) => (selfState = s)));
                    unsubs.push(instance.selfController.diagnostics.subscribe((v) => (voice = v)));
                }
                if (instance.playerManager) {
                    unsubs.push(
                        instance.playerManager.playersMap.subscribe((map) => {
                            const next = new Map<string, { gain: number; muted: boolean }>();
                            for (const [key, player] of map) next.set(key, { ...player.settings });
                            settings = next;
                        }),
                    );
                }
                if (instance.nearby) {
                    unsubs.push(instance.nearby.inEarshot.subscribe((v) => (inEarshot = v)));
                    unsubs.push(instance.nearby.approaching.subscribe((v) => (approaching = v)));
                    unsubs.push(instance.nearby.players.subscribe((v) => (feedAll = v)));
                }

                ready = true;
                instance.showPreloader();
                BootTimeline.shared().mark("OVERLAY DISMISSED");
                BootTimeline.shared().report();

                await diagnostics.start();
                unsubs.push(diagnostics.snapshot.subscribe((v) => (snapshot = v)));
                unsubs.push(diagnostics.health.subscribe((v) => (health = v)));

                /**
                 * Automatic recovery, which had no listener at all.
                 *
                 * The backend probes a lost server and emits `trigger_refresh` the moment it answers
                 * again. The only handler for it lived on the old dashboard's sidebar — a component this
                 * screen does not mount — so on this screen the event went nowhere: the server came back,
                 * the client was told, and it sat on "Trying to reach the server" until somebody
                 * intervened. That is the "it never reconnected" case.
                 */
                try {
                    const webview = getCurrentWebviewWindow();
                    unsubs.push(
                        await webview.listen("trigger_refresh", () => {
                            info("Dashboard: server is reachable again, reconnecting");
                            void reconnect();
                        }),
                    );
                } catch (e) {
                    logError(`Dashboard: could not listen for a recovery signal: ${e}`);
                }

                /**
                 * Come up connected, or make it so.
                 *
                 * `initialize` decides whether to build the session from whether the *audio streams* are
                 * stopped, and they are not: the Rust side outlives a webview reload, so a reload takes
                 * the warm path and rebuilds nothing. That is right for audio and says nothing about the
                 * voice link, which can be gone — after which the position feed reconnects on its own
                 * ticket and fills the roster with people who cannot hear you.
                 *
                 * The seeded health is the evidence, since the backend reports no diagnostics at all
                 * while disconnected.
                 */
                if (!get(diagnostics.health).connected) {
                    info("Dashboard: mounted over a dead link, reconnecting");
                    void reconnect();
                }

                groupsView.start();
                unsubs.push(() => groupsView.stop());
                await startGroups(instance);

                // Audio presence feeds `heardPlayers`. While the position feed reports nobody, each
                // player heard in the last 15 s gets an earshot card labelled HEARD, because audio
                // carries no distance to show.
                try {
                    if (instance.playerManager) {
                        heardPlayers.start();
                        unsubs.push(heardPlayers.players.subscribe((v) => (heard = v)));
                        presence = new PlayerPresenceManager(instance.playerManager, heardPlayers);
                        await presence.initialize();
                    }
                } catch (e) {
                    logError(`Dashboard: could not start presence: ${e}`);
                }
            })
            .catch((e) => {
                logError("dashboard failed to start", { error: String(e), shown: ready });
                // A dashboard already on screen is still usable. Before that there is nothing
                // behind the overlay, so it stays up over the redirect.
                if (!ready) window.location.replace("/error?code=BOOT01");
            });
    });

    /** The server's channels, mirrored so the rows can be rebuilt from a rune. */
    let channelList = $state<readonly import("../../js/bindings/Channel").Channel[]>([]);

    async function startGroups(instance: Dashboard): Promise<void> {
        const channels = instance.channelManager;
        if (!channels) return;
        try {
            // Loads the list and recovers membership. Without it the pane rendered nothing at all:
            // `channel_event` carries changes, and channels that existed before this page loaded
            // never announce themselves.
            await channels.initialize();
            await channels.startListening();
        } catch (e) {
            logError(`Dashboard: could not start channels: ${e}`);
        }

        unsubs.push(
            channels.currentUserChannelId.subscribe((id) => {
                joinedId = id;
                // A join or leave is the only activity signal available for a group you are not in, so
                // it is what makes the row stir.
                if (id) groupsView.stir(id);
            }),
        );
        unsubs.push(channels.channels.subscribe((list) => (channelList = list)));

        try {
            await protectedGroups.startListening();
        } catch (e) {
            logError(`Dashboard: could not start protected groups: ${e}`);
        }
        unsubs.push(protectedGroups.roster.subscribe((r) => (protectedRoster = r)));
        unsubs.push(protectedGroups.active.subscribe((a) => (protectedActive = a)));
        unsubs.push(protectedGroups.safetyCode.subscribe((c) => (safetyCode = c)));
        unsubs.push(protectedGroups.joinFlow.subscribe((flow) => (joinFlow = flow)));
        unsubs.push(protectedGroups.cards.subscribe((cards) => (admissionCards = cards)));
        unsubs.push(protectedGroups.waiting.subscribe((count) => (admissionWaiting = count)));
        unsubs.push(
            protectedGroups.lostReason.subscribe((reason) => {
                protectedNotice = reason ? ProtectedGroupManager.lostMessage(reason) : null;
            }),
        );
    }

    /** Whether the channel with this id is a protected group. */
    function isProtected(id: string | null): boolean {
        return id !== null && channelList.some((c) => c.id === id && c.protected === true);
    }

    /**
     * One rows subscription, rebuilt whenever any of its inputs move.
     *
     * `rows` is a snapshot over values rather than a live view of them, so binding it once to the
     * channel list left the others frozen: joining a group you were already listed in moved
     * `joinedId` and nothing else, so the row went on offering Join.
     *
     * The effect's cleanup releases the previous subscription before the next is made. Pushing
     * each new one onto the teardown list instead freed nothing until the page was destroyed, so
     * ordinary activity left a growing crowd of stores writing to one variable.
     */
    $effect(() => {
        return groupsView
            .rows(channelList, joinedId, identity, protectedActive ? protectedRoster : null)
            .subscribe((v) => (groupRows = v));
    });

    /** The group whose editor is open. Set on create so the new one opens ready to be named. */
    let editId = $state<string | null>(null);

    /**
     * Create, join, and open for editing.
     *
     * Creating a group you are not in is never what was meant — the reason to make one is to talk
     * in it. The empty name asks the server to name it, and the refreshed list carries a real name
     * rather than a placeholder, so the editor opens on it as a suggestion, and renaming does not
     * hide behind a swipe nobody would try.
     */
    async function createGroup(): Promise<void> {
        const channels = app?.channelManager;
        if (!channels) return;
        const id = await channels.createChannel("");
        if (!id) return;
        await channels.joinChannel(id, identity);
        editId = id;
    }

    /**
     * A leave held for confirmation. Coming back to a Private Group takes a member's admission,
     * and the server closes one its last member leaves.
     */
    let pendingLeave = $state<{ name: string; closes: boolean; proceed: () => void } | null>(null);

    /** Runs `proceed` now, or after a confirmation when it leaves a Private Group. */
    function confirmLeave(proceed: () => void): void {
        const current = groupRows.find((row) => row.joined);
        if (current?.locked) {
            pendingLeave = { name: current.name, closes: current.closesOnLeave, proceed };
            return;
        }
        proceed();
    }

    function leaveGroup(id: string): void {
        confirmLeave(() => void leaveCurrent(id));
    }

    /**
     * Leaves a group. For a protected one the keys go first and protection last, so between the
     * two the microphone is silent, never plain. `release` is false when another protected group
     * is about to be entered, which protects the gate again itself.
     */
    async function leaveCurrent(id: string, release = true): Promise<void> {
        const wasProtected = isProtected(id);
        if (wasProtected) await protectedGroups.stop();
        await app?.channelManager?.leaveChannel(id, identity);
        if (wasProtected && release) await protectedGroups.release();
    }

    /**
     * Turns on "Private Group" from the editor. The group's channel stays the same; the
     * app starts the group's keys with this client as its only member.
     */
    async function protectGroup(id: string): Promise<ProtectResult> {
        const result = await protectedGroups.protect(id);
        if (result === "ok") await app?.channelManager?.fetchChannels();
        return result;
    }

    /**
     * "Ask to join" or "Ask again". Leaving the current group comes first, as for any join; the
     * request then waits on a member, and the dialog follows its events.
     */
    function askToJoin(): void {
        const flow = joinFlow;
        if (!flow) return;
        const moving = joinedId !== null && joinedId !== flow.id;
        const ask = async (): Promise<void> => {
            if (joinedId && joinedId !== flow.id) await leaveCurrent(joinedId, false);
            await protectedGroups.ask();
            await app?.channelManager?.fetchChannels();
        };
        if (moving) confirmLeave(() => void ask());
        else void ask();
    }

    /** Cancel or Close. A request already sent holds the group's channel, which is left too. */
    async function closeJoin(): Promise<void> {
        const flow = joinFlow;
        protectedGroups.closeJoin();
        if (flow && joinedId === flow.id) await leaveCurrent(flow.id);
    }

    /** Closing is deleting. Only the creator can, and the server is the one that enforces it. */
    function closeGroup(id: string): void {
        void app?.channelManager?.deleteChannel(id);
    }

    function renameGroup(id: string, name: string): void {
        void app?.channelManager?.renameChannel(id, name);
    }

    onDestroy(() => {
        protectedGroups.cleanup();
        chatManager?.cleanup();
        for (const off of unsubs) off();
        presence?.cleanup();
        heardPlayers.stop();
        diagnostics.stop();
        audioSettings.cleanup();
        bedrockHolder.destroy();
    });

    function signOut(): void {
        Analytics.track("Logout");
        void app?.signOut().then((next) => {
            // Replaced, not pushed: the session is gone, so the dashboard cannot be returned to.
            if (next.kind === "navigate") window.location.replace(next.href);
        });
    }

    function onmute(name: string, muted: boolean): void {
        void app?.playerManager?.updatePlayerMute(name, muted);
    }

    function ongain(name: string, gain: number): void {
        void app?.playerManager?.updatePlayerGain(name, gain);
    }

    function joinGroup(id: string): void {
        const channels = app?.channelManager;
        if (!channels) return;
        if (joinedId === id) {
            leaveGroup(id);
            return;
        }
        // The join dialog leaves nothing until "Ask to join", which confirms the leave itself.
        if (isProtected(id)) {
            protectedGroups.openJoin(id);
            return;
        }
        confirmLeave(() =>
            void (async () => {
                // Moving out of a protected group: its keys go before the move and protection only
                // after it, so nothing unsealed is sent while the server still routes the old group.
                const leavingProtected = isProtected(joinedId);
                if (leavingProtected) await protectedGroups.stop();
                await channels.joinChannel(id, identity);
                if (leavingProtected) await protectedGroups.release();
            })(),
        );
    }

    /**
     * Reconnect without leaving the panel.
     *
     * `Dashboard.changeNetworkStream` routes its failures to an error page, which is right for
     * boot and wrong for a button inside a status readout: a retry that fails should say so
     * where it was pressed.
     */
    async function reconnect(): Promise<void> {
        if (reconnecting || !app) return;
        reconnecting = true;
        try {
            await app.reconnect();
        } finally {
            reconnecting = false;
        }
    }

    /**
     * The backend's report, plus the rows only the page can measure.
     *
     * `get_diagnostics_report` is rendered in Rust and ends at the bridge, so on its own it
     * reports a healthy microphone feeding a window that may have received or drawn none of it.
     */
    async function copyReport(windowSection: string): Promise<void> {
        const report = await diagnostics.report();
        if (!report) return;
        await navigator.clipboard.writeText(`${report}\n${windowSection}\n`).catch(() => {});
    }
</script>

<!-- Lit from the same once-a-second runtime-state poll the pill already runs, rather than a
     second timer for one boolean. -->
{#snippet jukeboxChip()}
    <JukeboxChip audio={audioSettings} playing={voice?.backend?.jukeboxPlaying ?? false} />
{/snippet}

<RadFrame>
    <Cover open={coverOpen} ondismiss={() => void settingsNav.exit(page.url.pathname)}>
        {#snippet under()}
            {#if ready && app?.selfController}
                <DashboardScreen
                    {servers}
                    serverName={currentHost}
                    {currentHost}
                    {player}
                    self={app.selfController}
                    {selfState}
                    {headline}
                    {groupName}
                    {statusOpen}
                    onswitch={(server) =>
                        window.location.replace(`/dashboard?server=${encodeURIComponent(server)}`)}
                    onadd={() => (window.location.href = AddServerRoute.HREF)}
                    onsettings={() => void settingsNav.open()}
                    onconnect={() => void settingsNav.open("connect")}
                    jukebox={jukeboxChip}
                    {chatOpen}
                    onchat={(open) => {
                        chatOpen = open;
                        chatManager?.setOpen(open);
                    }}
                    onsignout={signOut}
                    onstatus={(open) => (statusOpen = open)}
                >
                    {#snippet groups()}
                        <GroupsPanel
                            groups={groupRows}
                            {now}
                            onprotect={app?.protectedGroups ? protectGroup : undefined}
                            protectedJoined={isProtected(joinedId)}
                            {safetyCode}
                            {protectedNotice}
                            onjoin={joinGroup}
                            oncreate={() => void createGroup()}
                            {editId}
                            onedit={(id) => (editId = id)}
                            onleave={leaveGroup}
                            onclosegroup={closeGroup}
                            onrename={renameGroup}
                        />
                    {/snippet}

                    {#snippet main()}
                        <!-- Join requests show on the dashboard only; the request sound is what
                             tells a member elsewhere in the app to come and look. -->
                        <AdmissionStack
                            cards={admissionCards}
                            waiting={admissionWaiting}
                            groupName={inGroup?.name ?? ""}
                            oncheck={(joiner) => void protectedGroups.check(joiner)}
                            ondecide={(joiner, checkId, allow) =>
                                void protectedGroups.decide(joiner, checkId, allow)}
                            onlater={(joiner) => protectedGroups.later(joiner)}
                            ondismiss={(joiner) => protectedGroups.dismiss(joiner)}
                        />
                        {#if joinFlow}
                            <JoinProtectedDialog
                                name={channelList.find((c) => c.id === joinFlow?.id)?.name ?? ""}
                                phase={joinFlow.phase}
                                code={joinFlow.code}
                                checkId={joinFlow.checkId}
                                checker={joinFlow.checker}
                                onask={askToJoin}
                                onconfirm={(_checkId, matches) => void protectedGroups.confirm(matches)}
                                oncancel={() => void closeJoin()}
                            />
                        {/if}
                        {#if pendingLeave}
                            <LeavePrivateGroupDialog
                                name={pendingLeave.name}
                                closes={pendingLeave.closes}
                                onconfirm={() => {
                                    const proceed = pendingLeave?.proceed;
                                    pendingLeave = null;
                                    proceed?.();
                                }}
                                oncancel={() => (pendingLeave = null)}
                            />
                        {/if}
                        <!-- The ring is the empty state and the approach. Once anybody is close enough to
             hear, the roster owns the stage and the ring gets out of the way. -->
                        <NearbyRing
                            bind:this={nearbyRing}
                            approaching={nearing}
                            {scope}
                            gone={carded.length > 0}
                            connected={linkUp}
                            reconnecting={health.reconnecting}
                            onstatus={() => (statusOpen = true)}
                        />

                        <!-- Being in a group is a state, not a headcount. Gating this on `carded` alone hid
             the whole section for a group you are alone in, which is how everybody arrives in
             one they just made — leaving the sidebar as the only evidence of it, and on a
             phone that is behind a sheet. -->
                        {#if inGroup || carded.length}
                            <div class="rad-roster" bind:this={rosterEl}>
                                <!-- The group leads. Joining a channel is deliberate and proximity is ambient, so
                 the people you went out of your way to talk to are never below a list of
                 neighbours. -->
                                {#if inGroup}
                                    <Roster
                                        title={inGroup.name}
                                        players={groupRoster}
                                        inGroup={true}
                                        empty="Nobody else is in here yet."
                                        {sourceFor}
                                        {gainFor}
                                        {mutedFor}
                                        {onmute}
                                        {ongain}
                                        {opened}
                                        onopen={(name) => (opened = name)}
                                        {pending}
                                    >
                                        {#snippet action()}
                                            <button
                                                class="rad-leave-btn"
                                                onclick={() => joinGroup(inGroup.id)}
                                            >
                                                {I18n.t("Leave")}
                                            </button>
                                        {/snippet}
                                    </Roster>
                                {/if}

                                <Roster
                                    title={I18n.t("In earshot")}
                                    players={earshot}
                                    {sourceFor}
                                    {gainFor}
                                    {mutedFor}
                                    {onmute}
                                    {ongain}
                                    {opened}
                                    onopen={(name) => (opened = name)}
                                    {pending}
                                />
                            </div>
                        {/if}

                        <StatusPanel
                            {snapshot}
                            {health}
                            {voice}
                            selfMode={selfState.mode}
                            pttIdle={selfState.mode === "ptt" && !selfState.holding}
                            visiblePlayers={carded.length}
                            {reconnecting}
                            onreconnect={reconnect}
                            oncopy={copyReport}
                            onreset={() => void diagnostics.reset()}
                            onclose={() => (statusOpen = false)}
                        />
                    {/snippet}

                    {#snippet chat()}
                        <ChatDock
                            lines={chatLines}
                            target={chatTarget}
                            rejection={chatRejection}
                            associations={chatAssociations}
                            unread={chatUnread}
                            open={chatOpen}
                            hueOf={(author) =>
                                author ? PlayerHue.forPlayer("minecraft", author) : "#9483b6"}
                            onToggle={(open) => {
                                chatOpen = open;
                                chatManager?.setOpen(open);
                            }}
                            onSend={(text) => void chatManager?.send(text)}
                            onDismissRejection={() => chatManager?.clearRejection()}
                            onPickWorld={(world) => chatManager?.choose(world)}
                        />
                    {/snippet}
                </DashboardScreen>
            {/if}
        {/snippet}

        {@render children?.()}
    </Cover>
</RadFrame>

<Notification />
