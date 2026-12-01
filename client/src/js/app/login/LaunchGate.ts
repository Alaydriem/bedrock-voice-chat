import { Store } from "@tauri-apps/plugin-store";
import { error as logError } from "@charlesportwoodii/tauri-plugin-curia";
import { ServerListStore } from "../services/ServerListStore";
import { AppStore } from "../services/AppStore";

/**
 * Where a launch opens: the server check, or sign-in.
 *
 * The server check ("Is a BVC server already set up for your world?") is the first screen on
 * every launch until a server is saved. Without it, people with no server reach the address
 * field, have nothing to type, and ask support what goes there. A saved server is the only
 * evidence the app has that someone has an address, so the check stays until there is one,
 * including after a logout empties the list.
 *
 * The introduction is not on this path. It is reached from "What is BVC?" on the server check
 * and "What is this?" on sign-in. `onboarding_seen` records that it was read and routes
 * nothing.
 */
export default class LaunchGate {
    static readonly SEEN_KEY = "onboarding_seen";

    private readonly serverListStore: ServerListStore;

    constructor(serverListStore: ServerListStore = new ServerListStore()) {
        this.serverListStore = serverListStore;
    }

    static resolveEntry(
        hasServer: boolean,
        params: URLSearchParams,
        hasPendingError = false,
    ): "gate" | "login" {
        // A launch that names a server is mid-task: the dashboard, the server list and a deep
        // link all land here that way.
        if (params.has("addserver") || params.has("reauth") || params.has("server")) {
            return "login";
        }
        // So is a sign-in that failed while the app was cold-started: its error is shown on
        // the sign-in screen, and the server check would hide it.
        if (hasPendingError) return "login";
        return hasServer ? "login" : "gate";
    }

    /**
     * The first screen for this launch, read from the server list as it is now.
     *
     * Call it after anything that changes the list, such as the escape-hatch logout. An
     * unreadable list is not evidence of having no server: someone who has signed in before
     * is not asked the question again because a read failed, so a failed read gives sign-in.
     */
    async resolve(params: URLSearchParams, hasPendingError = false): Promise<"gate" | "login"> {
        const hasServer = await this.hasServers().catch(() => true);
        return LaunchGate.resolveEntry(hasServer, params, hasPendingError);
    }

    /**
     * Record that the introduction has been read.
     *
     * Failing to persist this costs nothing on the launch path, so it is logged and swallowed
     * rather than allowed to interrupt the flow it is being called from.
     */
    async markSeen(): Promise<void> {
        try {
            const store = await this.store();
            await store.set(LaunchGate.SEEN_KEY, true);
            await store.save();
        } catch (e) {
            logError(`LaunchGate: could not record that onboarding was seen: ${e}`);
        }
    }

    async hasServers(): Promise<boolean> {
        const servers = await this.serverListStore.getServerList();
        return servers.length > 0;
    }

    private store(): Promise<Store> {
        return AppStore.load();
    }
}
