<script lang="ts">
    import "../../css/app.css";
    import BootOverlay from "../../js/app/shell/BootOverlay";
    import { I18n } from "#lib/i18n/index.js";
    import RadFrame from "../../components/shell/RadFrame.svelte";
    import FaultScreen from "../../components/error/FaultScreen.svelte";
    import FeedbackDialog from "../../components/feedback/FeedbackDialog.svelte";
    import { SentryManager } from "../../js/sentry";
    import { onMount } from "svelte";
    import { invoke } from "@tauri-apps/api/core";
    import { openUrl } from "@tauri-apps/plugin-opener";
    import { getVersion } from "@tauri-apps/api/app";
    import { stopForegroundService, isServiceRunning } from "tauri-plugin-audio-permissions";
    import FaultCatalog from "../../js/app/error/FaultCatalog";
    import { ClientUpdateRoute } from "../../js/app/error/ClientUpdateRoute";
    import HelpLinks from "../../js/app/HelpLinks";
    import PlatformDetector from "../../js/app/utils/PlatformDetector";
    import { AppStore } from "../../js/app/services/AppStore";
    import { ServerRosterManager } from "../../js/app/serverList/ServerRosterManager";

    /**
     * Tears down audio streams, network streams, and the foreground service.
     * Called on mount so that any navigation to an error page results in a clean state.
     */
    async function teardown(): Promise<void> {
        try {
            await invoke("stop_audio_device", { device: "InputDevice" });
        } catch (_) {}
        try {
            await invoke("stop_audio_device", { device: "OutputDevice" });
        } catch (_) {}
        try {
            await invoke("stop_network_stream");
        } catch (_) {}

        const platformDetector = new PlatformDetector();
        if (await platformDetector.checkMobile()) {
            try {
                const status = await isServiceRunning();
                if (status.running) {
                    await stopForegroundService();
                }
            } catch (_) {}
        }
    }

    /**
     * The inputs the screen is decided by, rather than the decision itself.
     *
     * Holding the resolved definition would freeze its copy at the moment `onMount` ran,
     * because the strings are read out of the catalog on access. Deriving it instead means a
     * language change re-reads them, and the screen follows.
     */
    let errorCode = $state<string | null>(null);
    let updateVersion = $state<string | null>(null);
    let singleServer = $state(false);
    let currentServer = $state("");

    const currentError = $derived(FaultCatalog.forScreen(errorCode, updateVersion, singleServer));

    let appVersion = $state("");
    let platformId = $state("");

    let feedbackAvailable = $state(false);
    let feedbackOpen = $state(false);
    // An app that is too old needs the update, not a report.
    const offersFeedback = $derived(
        feedbackAvailable &&
            !FaultCatalog.isUpdate(currentError.code) &&
            currentError.code !== FaultCatalog.CLIENT_TOO_OLD,
    );

    let isUpdating = $state(false);
    let updateError = $state<string | null>(null);

    async function handleUpdate(): Promise<void> {
        isUpdating = true;
        updateError = null;
        try {
            await invoke("install_update");
        } catch (e) {
            updateError = String(e);
            isUpdating = false;
        }
    }

    /**
     * An external link opens in the system browser; everything else is a route. The old
     * page used anchors and let the WebView work it out, which navigated the app window to
     * GitHub with no way back.
     */
    function go(url: string): void {
        if (url.startsWith("http")) {
            void openUrl(url);
            return;
        }
        window.location.href = url;
    }

    const actions = $derived.by(() => {
        const isUpdate = FaultCatalog.isUpdate(currentError.code);
        const list = [
            {
                label:
                    isUpdate && isUpdating ? I18n.t("Updating…") : currentError.primaryAction.label,
                onclick: isUpdate ? handleUpdate : () => go(currentError.primaryAction.url),
                primary: true,
                disabled: isUpdating,
            },
        ];
        if (currentError.secondaryAction) {
            list.push({
                label: currentError.secondaryAction.label,
                onclick: () => go(currentError.secondaryAction!.url),
                primary: false,
                disabled: isUpdating,
            });
        }
        if (currentError.signOut) {
            const signOut = FaultCatalog.SIGN_OUT_ACTION;
            list.push({
                label: signOut.label,
                onclick: () => go(signOut.url),
                primary: false,
                disabled: isUpdating,
            });
        }
        return list;
    });

    onMount(async () => {
        window.dispatchEvent(new CustomEvent("app:mounted"));
        BootOverlay.dismiss();

        try {
            appVersion = await getVersion();
        } catch (_) {}

        // Read before the teardown below, so the identifier is on screen even if stopping
        // the streams is what goes wrong.
        try {
            platformId = await invoke<string>("get_platform_id");
        } catch (_) {}

        const urlParams = new URLSearchParams(window.location.search);
        errorCode = urlParams.get("code");
        updateVersion = urlParams.get("version");
        const isUpdate = FaultCatalog.isUpdate(errorCode);
        // Read once the code is known, and after an await: the root layout starts error
        // reporting in its own `onMount`, which runs after this one.
        feedbackAvailable = SentryManager.isAvailable();

        // The update is offered over the dashboard too, so the install can begin with voice
        // still running.
        await teardown();

        const replacement = await new ClientUpdateRoute().replacementFor(errorCode);
        if (replacement) {
            window.location.replace(replacement);
            return;
        }

        // "Stay on This Version" is not a server switch, so the update keeps both of its
        // actions however many servers are configured.
        if (!isUpdate) {
            const store = await AppStore.load();
            const serverList = (await store.get("server_list")) as Array<{
                server: string;
                player: string;
            }> | null;

            singleServer = serverList == null || serverList.length <= 1;

            const server = (await store.get("current_server")) as string | null;
            currentServer = server ? ServerRosterManager.hostOf(server) : "";
        }
    });
</script>

<RadFrame>
    <FaultScreen
        code={currentError.code}
        title={currentError.title}
        message={currentError.message}
        icon={currentError.icon}
        severity={currentError.severity}
        category={currentError.category}
        chip={currentError.chip}
        caption={currentError.caption}
        label={currentError.label}
        hint={currentError.hint}
        {appVersion}
        {platformId}
        {actions}
        server={currentError.signOut ? currentServer : ""}
        working={isUpdating}
        workingPhrases={FaultCatalog.UPDATE_PHRASES}
    >
        {#snippet footnote()}
            {#if updateError}
                <div
                    class="rad-callout rad-callout--bad rad-rise"
                    style="--d: 340; margin-top: 18px"
                >
                    <span
                        >{I18n.t(
                            "The update could not be installed. Try again, or download the new version by hand.",
                        )}</span
                    >
                </div>
            {:else if currentError.severity !== "ok"}
                <span class="rad-label rad-rise" style="--d: 360; display: block; margin-top: 26px">
                    {I18n.t("Still stuck?")}
                </span>
                <div class="rad-swatchrow rad-rise" style="--d: 390">
                    <button class="rad-pill-link" onclick={() => void HelpLinks.openWiki()}>
                        {I18n.t("Wiki")} <span class="rad-pill-link__ext">&#8599;</span>
                    </button>
                    <button class="rad-pill-link" onclick={() => void HelpLinks.openDiscord()}>
                        Discord <span class="rad-pill-link__ext">&#8599;</span>
                    </button>
                    {#if offersFeedback}
                        <button class="rad-pill-link" onclick={() => (feedbackOpen = true)}>
                            {I18n.t("Send feedback")}
                        </button>
                    {/if}
                </div>
            {/if}
        {/snippet}
    </FaultScreen>

    <FeedbackDialog
        open={feedbackOpen}
        errorCode={currentError.code}
        onclose={() => (feedbackOpen = false)}
    />
</RadFrame>
