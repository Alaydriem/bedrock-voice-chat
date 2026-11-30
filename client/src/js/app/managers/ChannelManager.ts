import { I18n } from "#lib/i18n/index.js";
import { writable, derived, get, type Writable, type Readable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { info, error as logError, debug, warn } from "@charlesportwoodii/tauri-plugin-curia";
import { Store } from "@tauri-apps/plugin-store";
import type { Channel } from "../../bindings/Channel";
import type { ChannelEvent } from "../../bindings/ChannelEvent";
import type { ChannelEvents } from "../../bindings/ChannelEvents";
import type { Game } from "../../bindings/Game";
import type { PlayerSource } from "../../bindings/PlayerSource";
import type { GamerpicResponse } from "../../bindings/GamerpicResponse";
import type { PlayerManager } from "./PlayerManager";
import { updateNotification } from "tauri-plugin-audio-permissions";
import PlatformDetector from "../utils/PlatformDetector";
import GameNameUtils from "../utils/GameNameUtils";
import ImageCache from "../components/imageCache";
import ImageCacheOptions from "../components/imageCacheOptions";
import Analytics from "../analytics";
import { CredentialRejection } from "../auth/CredentialRejection";

interface ChannelStoreState {
    channels: Channel[];
    currentUserChannelId: string | null;
    isListening: boolean;
    isLoading: boolean;
    lastFetchTime: number | null;
    error: string | null;
}

export default class ChannelManager {
    // Internal reactive stores
    private channelsStore: Writable<Channel[]>;
    private currentUserChannelIdStore: Writable<string | null>;
    private isListeningStore: Writable<boolean>;
    private isLoadingStore: Writable<boolean>;
    private lastFetchTimeStore: Writable<number | null>;
    private errorStore: Writable<string | null>;
    private store: Store;
    private serverUrl: string;
    private platformDetector: PlatformDetector = new PlatformDetector();

    // Event management
    private eventUnlisten: (() => void) | null = null;
    private playerManager: PlayerManager;
    private currentUserGamepic: string | null = null;
    private imageCache: ImageCache = new ImageCache();

    // Readonly exports for components
    public readonly channels: Readable<Channel[]>;
    public readonly currentUserChannelId: Readable<string | null>;
    public readonly isListening: Readable<boolean>;
    public readonly isLoading: Readable<boolean>;
    public readonly lastFetchTime: Readable<number | null>;
    public readonly error: Readable<string | null>;
    public readonly channelState: Readable<ChannelStoreState>;

    constructor(playerManager: PlayerManager, store: Store, serverUrl: string = "") {
        this.playerManager = playerManager;
        this.store = store;
        this.serverUrl = serverUrl;

        // Initialize internal stores
        this.channelsStore = writable<Channel[]>([]);
        this.currentUserChannelIdStore = writable<string | null>(null);
        this.isListeningStore = writable<boolean>(false);
        this.isLoadingStore = writable<boolean>(false);
        this.lastFetchTimeStore = writable<number | null>(null);
        this.errorStore = writable<string | null>(null);

        // Create readonly exports
        this.channels = { subscribe: this.channelsStore.subscribe };
        this.currentUserChannelId = { subscribe: this.currentUserChannelIdStore.subscribe };
        this.isListening = { subscribe: this.isListeningStore.subscribe };
        this.isLoading = { subscribe: this.isLoadingStore.subscribe };
        this.lastFetchTime = { subscribe: this.lastFetchTimeStore.subscribe };
        this.error = { subscribe: this.errorStore.subscribe };

        // Derived store for component convenience (matches current channelStore interface)
        this.channelState = derived(
            [
                this.channelsStore,
                this.currentUserChannelIdStore,
                this.isListeningStore,
                this.isLoadingStore,
                this.lastFetchTimeStore,
                this.errorStore,
            ],
            ([
                $channels,
                $currentUserChannelId,
                $isListening,
                $isLoading,
                $lastFetchTime,
                $error,
            ]) => ({
                channels: $channels,
                currentUserChannelId: $currentUserChannelId,
                isListening: $isListening,
                isLoading: $isLoading,
                lastFetchTime: $lastFetchTime,
                error: $error,
            }),
        );

        info("ChannelManager: initialized", serverUrl ? { server: serverUrl } : {});
    }

    /**
     * The canonical `game:gamertag` for a name arriving from the webview.
     *
     * Channel membership is written by the server from the certificate's Common Name, so every
     * name compared against `channel.players` or `channel.creator` has to be in that form.
     * Composed through PlayerManager so the prefix is the game this session authenticated
     * against rather than a guess made here.
     */
    private identity(name: string): string {
        return this.playerManager.identity(name);
    }

    // The current user's canonical identity — PlayerManager composes it on the way in.
    private getCurrentUserName(): string {
        // Get current user from PlayerManager instead of store
        const currentUserStore = this.playerManager.currentUser;
        let currentUser = "";
        const unsubscribe = currentUserStore.subscribe((value) => {
            currentUser = value;
        });
        unsubscribe(); // Immediately unsubscribe since we just want the current value
        return currentUser;
    }

    private handleError(error: any): void {
        logError(`Channel manager error: ${error}`);
        this.errorStore.set(error.message || I18n.t("An unknown error occurred"));
    }

    public clearError(): void {
        this.errorStore.set(null);
    }

    public setCurrentUserGamepic(gamerpic: string): void {
        this.currentUserGamepic = gamerpic;
    }

    /**
     * Load the server's channels and work out which one this client is already in.
     *
     * This was empty, so the groups pane started blank and stayed blank: `startListening`
     * subscribes to `channel_event`, which reports *changes*, and the channels that existed
     * before the page loaded generate no events. Nothing ever asked for the list.
     *
     * Membership has to be recovered here too. A join is remembered by the server, not by the
     * webview, so after a reload the row for the channel you are in would render as one you
     * had never joined — offering Join, and hiding the group roster and its way out.
     */
    async initialize(): Promise<void> {
        await this.fetchChannels();
        this.recoverMembership();
    }

    /**
     * Adopt the joined channel from the freshly fetched list.
     *
     * An exact comparison: membership carries the certificate's Common Name and so does
     * `currentUser`, so there is no form to reconcile here.
     */
    private recoverMembership(): void {
        const currentUser = this.getCurrentUserName();
        if (!currentUser) return;

        const joined = get(this.channelsStore).find((channel) =>
            channel.players.includes(currentUser),
        );
        if (!joined) return;

        info(`ChannelManager: recovered membership of ${joined.id}`);
        this.currentUserChannelIdStore.set(joined.id);
        void this.addExistingGroupMembers(joined.id, currentUser);
    }

    async fetchChannels(): Promise<void> {
        try {
            this.clearError();
            this.isLoadingStore.set(true);

            const channels = await invoke<Channel[]>("api_list_channels");

            this.channelsStore.set(channels);
            this.isLoadingStore.set(false);
            this.lastFetchTimeStore.set(Date.now());
        } catch (error) {
            logError("failed to fetch channels", {
                defect: "ChannelJoinFailed",
                error: String(error),
            });
            this.isLoadingStore.set(false);
            this.handleError(error);
        }
    }

    async fetchChannel(channelId: string): Promise<Channel | null> {
        try {
            this.clearError();

            const channel = await invoke<Channel>("api_get_channel", { channelId });

            // Update or add the channel in the store
            this.channelsStore.update((channels: Channel[]) => {
                const existingIndex = channels.findIndex((c: Channel) => c.id === channelId);
                if (existingIndex >= 0) {
                    channels[existingIndex] = channel;
                    return [...channels];
                } else {
                    return [...channels, channel];
                }
            });

            return channel;
        } catch (error) {
            logError("failed to fetch channel", {
                defect: "ChannelJoinFailed",
                channel_id: channelId,
                error: String(error),
            });
            return null;
        }
    }

    async createChannel(name: string): Promise<string | null> {
        try {
            this.clearError();

            const channelId = await invoke<string>("api_create_channel", { name });

            // Refresh channels after creation
            await this.fetchChannels();

            return channelId;
        } catch (error) {
            this.handleError(error);
            return null;
        }
    }

    async deleteChannel(channelId: string): Promise<boolean> {
        try {
            this.clearError();

            const success = await invoke<boolean>("api_delete_channel", { channelId });

            if (success) {
                // Remove channel from local state immediately
                this.channelsStore.update((channels: Channel[]) =>
                    channels.filter((c: Channel) => c.id !== channelId),
                );

                // Update current user channel if they were in the deleted channel
                const currentChannelId = get(this.currentUserChannelIdStore);
                if (currentChannelId === channelId) {
                    this.currentUserChannelIdStore.set(null);
                }
            }

            return success;
        } catch (error) {
            this.handleError(error);
            return false;
        }
    }

    async renameChannel(channelId: string, newName: string): Promise<boolean> {
        try {
            this.clearError();

            const success = await invoke<boolean>("api_rename_channel", {
                channelId,
                name: newName,
            });

            if (success) {
                this.channelsStore.update((channels: Channel[]) =>
                    channels.map((channel: Channel) => {
                        if (channel.id === channelId) {
                            return { ...channel, name: newName };
                        }
                        return channel;
                    }),
                );
            }

            return success;
        } catch (error) {
            this.handleError(error);
            return false;
        }
    }

    // Minecraft is the only game, so this answers without consulting the store. It stays
    // async and nullable because callers compose the canonical `game:gamertag` key from it,
    // and that composition is what a second game would change.
    private async getActiveGame(): Promise<Game | null> {
        return "minecraft";
    }

    async joinChannel(channelId: string, currentUser: string): Promise<boolean> {
        try {
            this.clearError();

            // Composed once, here. The caller knows this client by its gamertag; every
            // comparison below and the optimistic entry pushed into `players` have to be in the
            // form the server will send back, or the row goes on offering Join after the join.
            const actor = this.identity(currentUser);

            // If user is already in a channel, handle movement
            const currentChannelId = get(this.currentUserChannelIdStore);
            if (currentChannelId && currentChannelId !== channelId) {
                await this.handleChannelMovement(currentChannelId, channelId, actor);
            } else if (currentChannelId === channelId) {
                warn(`ChannelManager: User already in channel ${channelId}, skipping join`);
                return true;
            }

            // Check if user is already in the channel's player list (e.g. server added them on create)
            const existingChannels = get(this.channelsStore);
            const targetChannel = existingChannels.find((c) => c.id === channelId);
            if (targetChannel?.players.includes(actor)) {
                this.currentUserChannelIdStore.set(channelId);
                const isMobile = await this.platformDetector.checkMobile();
                if (isMobile) {
                    await updateNotification({
                        title: "Bedrock Voice Chat",
                        message: I18n.t("In public group channel"),
                    });
                }
                await this.addExistingGroupMembers(channelId, actor);
                return true;
            }

            const activeGame = await this.getActiveGame();
            const event: ChannelEvent = { event: "Join" as ChannelEvents, game: activeGame };

            const success = await invoke<boolean>("api_channel_event", {
                channelId: channelId,
                event,
            });

            if (success) {
                const existingChannels = get(this.channelsStore);
                const joinedChannel = existingChannels.find((c) => c.id === channelId);
                Analytics.track("ChannelJoined", {
                    participant_count: (joinedChannel?.players.length ?? 0) + 1,
                });

                // Update local state optimistically
                this.currentUserChannelIdStore.set(channelId);
                this.channelsStore.update((channels: Channel[]) =>
                    channels.map((channel: Channel) => {
                        if (channel.id === channelId && !channel.players.includes(actor)) {
                            return {
                                ...channel,
                                players: [...channel.players, actor],
                            };
                        }
                        return channel;
                    }),
                );

                // Update notification on mobile only
                const isMobile = await this.platformDetector.checkMobile();
                if (isMobile) {
                    await updateNotification({
                        title: "Bedrock Voice Chat",
                        message: I18n.t("In public group channel"),
                    });
                }
                // Add existing group members to PlayerManager
                await this.addExistingGroupMembers(channelId, actor);
            }

            return success;
        } catch (error: any) {
            // Check if the error is because the channel no longer exists
            if (error.message && error.message.includes("404")) {
                // Channel was deleted, refresh channels list
                await this.fetchChannels();
            }
            this.handleError(error);
            return false;
        }
    }

    async leaveChannel(channelId: string, currentUser: string): Promise<boolean> {
        try {
            this.clearError();

            const actor = this.identity(currentUser);
            const event: ChannelEvent = { event: "Leave" as ChannelEvents, game: null };

            const success = await invoke<boolean>("api_channel_event", {
                channelId: channelId,
                event,
            });

            if (success) {
                Analytics.track("ChannelLeft");

                // Update notification on mobile only
                const isMobile = await this.platformDetector.checkMobile();
                if (isMobile) {
                    await updateNotification({
                        title: "Bedrock Voice Chat",
                        message: I18n.t("In public voice chat"),
                    });
                }
                // Update local state optimistically
                const currentChannelId = get(this.currentUserChannelIdStore);
                if (currentChannelId === channelId) {
                    this.currentUserChannelIdStore.set(null);
                }

                this.channelsStore.update((channels: Channel[]) =>
                    channels.map((channel: Channel) => {
                        if (channel.id === channelId) {
                            return {
                                ...channel,
                                players: channel.players.filter((p: string) => p !== actor),
                            };
                        }
                        return channel;
                    }),
                );
            }

            return success;
        } catch (error) {
            this.handleError(error);
            return false;
        }
    }

    /**
     * Add existing group members when joining a channel.
     *
     * @param currentUser This client's canonical identity, composed by the caller.
     */
    private async addExistingGroupMembers(channelId: string, currentUser: string): Promise<void> {
        if (!this.playerManager) {
            warn("ChannelManager: PlayerManager not available for adding group members");
            return;
        }

        const channels = get(this.channels);
        const channel = channels.find((c) => c.id === channelId);

        if (!channel) {
            warn(`ChannelManager: Channel ${channelId} not found for adding existing members`);
            return;
        }

        for (const member of channel.players) {
            if (member !== currentUser) {
                try {
                    const success = await this.playerManager.addPlayerSource(member, "Group");
                    if (!success) {
                        warn("ChannelManager: failed to add an existing group member", { member });
                    }
                } catch (err) {
                    logError("ChannelManager: error adding a group member", {
                    member,
                    error: String(err),
                });
                }
            }
        }
    }

    /**
     * Remove all group members from PlayerManager (used when current user leaves channel).
     *
     * @param currentUser This client's canonical identity, composed by the caller.
     */
    private removeAllGroupMembers(members: string[], currentUser: string, reason: string): void {
        if (!this.playerManager) {
            warn("ChannelManager: PlayerManager not available for removing group members");
            return;
        }

        members.forEach((member) => {
            if (member !== currentUser) {
                this.playerManager.removePlayerSource(member, "Group");
            }
        });
    }

    /**
     * Handle movement between channels - ensures proper cleanup and setup.
     *
     * @param currentUser This client's canonical identity, composed by the caller.
     */
    private async handleChannelMovement(
        fromChannelId: string,
        toChannelId: string,
        currentUser: string,
    ): Promise<void> {
        // Get members from the old channel before leaving
        const channels = get(this.channels);
        const oldChannel = channels.find((c) => c.id === fromChannelId);

        if (oldChannel && this.playerManager) {
            this.removeAllGroupMembers(
                oldChannel.players,
                currentUser,
                "user moving to new channel",
            );
        }

        // Leave the old channel
        await this.leaveChannel(fromChannelId, currentUser);
    }

    async startListening(): Promise<void> {
        if (get(this.isListening)) {
            return;
        }

        try {
            this.clearError();
            this.isListeningStore.set(true);

            const appWebview = getCurrentWebviewWindow();
            this.eventUnlisten = await appWebview.listen("channel_event", (event: any) => {
                this.handleChannelEvent(event);
            });
        } catch (error) {
            logError("failed to start the channel event listener", {
                defect: "ChannelJoinFailed",
                error: String(error),
            });
            this.handleError(error);
        }
    }

    stopListening(): void {
        if (this.eventUnlisten) {
            this.eventUnlisten();
            this.eventUnlisten = null;
        }
        this.isListeningStore.set(false);
    }

    private async handleChannelEvent(event: any): Promise<void> {
        const payload = event.payload;
        if (!payload) {
            logError(I18n.t("Channel event received with no payload"));
            return;
        }

        const { event_type, channel_id, channel_name, creator, player_name } = payload;

        // Get current user name for group membership tracking
        const currentUser = this.getCurrentUserName();

        switch (event_type) {
            case "create":
                // Fetch the new channel to get complete data (includes gamerpics from server)
                await this.fetchChannel(channel_id);
                break;

            case "delete":
                // Get channel members before deleting to clean up group memberships
                const channels = get(this.channels);
                const channelToDelete = channels.find((c) => c.id === channel_id);

                if (channelToDelete && this.playerManager) {
                    this.removeAllGroupMembers(
                        channelToDelete.players,
                        currentUser,
                        "channel deleted",
                    );
                }

                // Remove the channel from our store
                this.channelsStore.update((channels: Channel[]) =>
                    channels.filter((c: Channel) => c.id !== channel_id),
                );

                const currentChannelId = get(this.currentUserChannelIdStore);
                if (currentChannelId === channel_id) {
                    this.currentUserChannelIdStore.set(null);
                }
                break;

            case "join":
                // Update the channel's player list (upsert)
                this.channelsStore.update((channels: Channel[]) =>
                    channels.map((channel: Channel) => {
                        if (channel.id !== channel_id) return channel;

                        if (channel.players.includes(player_name)) {
                            return channel;
                        }

                        return { ...channel, players: [...channel.players, player_name] };
                    }),
                );

                // A join this client did not initiate reaches it only here: the in-game
                // panel can move this player, and the server is the authority on where
                // they ended up. Adopting it is what `leave` already does in reverse.
                // Without this the membership lives in `channels` but not in
                // `currentUserChannelId`, so the next join from the webview finds no
                // origin to leave and the player is left sitting in two groups.
                if (currentUser && player_name === currentUser) {
                    const alreadyHere = get(this.currentUserChannelIdStore) === channel_id;
                    this.currentUserChannelIdStore.set(channel_id);
                    if (!alreadyHere) {
                        await this.addExistingGroupMembers(channel_id, currentUser);
                    }
                }

                // Add player to group membership if current user is in this channel
                if (currentUser && this.playerManager) {
                    const channels = get(this.channels);
                    const userChannel = channels.find((c) => c.players.includes(currentUser));
                    if (
                        userChannel &&
                        userChannel.id === channel_id &&
                        player_name !== currentUser
                    ) {
                        const playerGame = this.playerManager.getPlayerGame(player_name);
                        await this.playerManager.addPlayerSource(
                            player_name,
                            "Group",
                            undefined,
                            undefined,
                            playerGame,
                        );
                        this.fetchAndSetGroupMemberGamepic(player_name);
                    }
                }
                break;

            case "leave":
                // Check channel membership BEFORE removing from list
                let wasCurrentUserInChannel = false;
                let channelMembersBeforeLeave: string[] = [];
                if (currentUser) {
                    const channels = get(this.channels);
                    const userChannelBefore = channels.find((c) => c.players.includes(currentUser));
                    wasCurrentUserInChannel = !!(
                        userChannelBefore && userChannelBefore.id === channel_id
                    );

                    // Capture channel members before any updates
                    const channelBeforeLeave = channels.find((c) => c.id === channel_id);
                    if (channelBeforeLeave) {
                        channelMembersBeforeLeave = [...channelBeforeLeave.players];
                    }
                }

                // Remove player from the channel's player list
                this.channelsStore.update((channels: Channel[]) =>
                    channels.map((channel: Channel) => {
                        if (channel.id === channel_id) {
                            return {
                                ...channel,
                                players: channel.players.filter((p: string) => p !== player_name),
                            };
                        }
                        return channel;
                    }),
                );

                // Remove player from group membership if current user was in this channel
                if (currentUser && wasCurrentUserInChannel && this.playerManager) {
                    if (player_name === currentUser) {
                        this.removeAllGroupMembers(
                            channelMembersBeforeLeave,
                            currentUser,
                            "current user leaving channel",
                        );

                        // Clear current user's channel
                        this.currentUserChannelIdStore.set(null);
                    } else {
                        this.playerManager.removePlayerSource(player_name, "Group");
                    }
                }
                break;

            case "rename":
                if (channel_name) {
                    this.channelsStore.update((channels: Channel[]) =>
                        channels.map((channel: Channel) => {
                            if (channel.id === channel_id) {
                                return { ...channel, name: channel_name };
                            }
                            return channel;
                        }),
                    );
                }
                // Turning protection on reaches every client as a rename with the unchanged
                // name; only a fresh list carries the channel's `protected` flag.
                await this.fetchChannels();
                break;

            default:
                logError(`Unknown channel event type: ${event_type}`);
        }
    }

    private async fetchAndSetGroupMemberGamepic(playerName: string): Promise<void> {
        try {
            const game =
                this.playerManager?.getPlayerGame(playerName) ??
                GameNameUtils.extractGame(playerName);
            const gamertag = GameNameUtils.stripPrefix(playerName);

            const response = await invoke<GamerpicResponse>("api_get_player_gamerpic", {
                game,
                gamertag,
            });

            if (response.gamerpic) {
                const options = new ImageCacheOptions(response.gamerpic, 2592000);
                const dataUrl = await this.imageCache.getImage(options);
                this.playerManager.updatePlayerGamepic(playerName, dataUrl);
            }
        } catch (err) {
            if (CredentialRejection.handle(err)) return;
            debug("ChannelManager: failed to fetch gamerpic", {
                player: playerName,
                game: "minecraft",
                error: String(err),
            });
        }
    }

    // Cleanup method
    cleanup(): void {
        this.stopListening();
    }
}
