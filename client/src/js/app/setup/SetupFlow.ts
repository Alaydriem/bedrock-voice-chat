import { Store } from "@tauri-apps/plugin-store";
import { info } from "@charlesportwoodii/tauri-plugin-curia";
import Analytics from "../analytics";
import { AppStore } from "../services/AppStore";
import type { SetupState } from "../../bindings/SetupState";

/**
 * The screens that follow sign-in, and their persistence.
 *
 * Ordered: usage, microphone, notifications, devices. `nextScreen` is the resume point.
 *
 * The stored state is a convenience, not the source of truth. Permissions and audio
 * hardware change underneath the app, so every screen re-checks the OS on arrival and
 * a completed one resolves without asking again. That is also why an install carried
 * forward from a build predating this key can simply run setup once more.
 *
 * The usage step is different: it records a choice, not an OS state. A stored choice
 * completes it, so that person is not asked.
 */
export default class SetupFlow {
    static readonly STORE_KEY = "setup_state";
    // Written by `set_telemetry`. No value means the choice has not been made.
    private static readonly CHOICE_KEY = "telemetry";

    private static readonly ORDER: readonly (keyof SetupState)[] = [
        "usage",
        "microphone",
        "notifications",
        "devices",
    ];

    private store: Store | null = null;
    // Every device step was done and only the usage choice was missing.
    private onlyUsageAsked = false;
    private state: SetupState = {
        usage: false,
        microphone: false,
        notifications: false,
        devices: false,
    };

    constructor(store: Store | null = null) {
        this.store = store;
    }

    /** Seed the state directly. For tests and for a caller that already read it. */
    hydrate(state: SetupState): void {
        this.state = { ...state };
    }

    async initialize(): Promise<void> {
        this.store ??= await AppStore.load();
        const stored = await this.store.get<SetupState>(SetupFlow.STORE_KEY);
        const choice = await this.store.get<boolean>(SetupFlow.CHOICE_KEY);
        this.state = {
            usage: stored?.usage === true || typeof choice === "boolean",
            microphone: stored?.microphone === true,
            notifications: stored?.notifications === true,
            devices: stored?.devices === true,
        };
        const { usage, microphone, notifications, devices } = this.state;
        this.onlyUsageAsked = !usage && microphone && notifications && devices;
        info(`Setup state: ${JSON.stringify(this.state)}`);
    }

    async completeStep(step: keyof SetupState): Promise<void> {
        this.state = { ...this.state, [step]: true };
        if (!this.store) return;
        await this.store.set(SetupFlow.STORE_KEY, this.state);
        await this.store.save();
    }

    nextScreen(): string | null {
        return SetupFlow.ORDER.find((step) => !this.state[step]) ?? null;
    }

    isComplete(): boolean {
        return this.nextScreen() === null;
    }

    currentState(): SetupState {
        return { ...this.state };
    }

    /**
     * Fired once, when the last screen is cleared. The event keeps its original name
     * despite the rename: it is the funnel's completion marker, and renaming it
     * orphans every historical event in PostHog.
     *
     * Not fired for an install that had finished setup and only had to answer the usage
     * step: it was counted already.
     */
    reportCompletion(): void {
        if (this.onlyUsageAsked) return;
        Analytics.track("OnboardingCompleted");
    }
}
