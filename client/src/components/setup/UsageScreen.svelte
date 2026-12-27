<script lang="ts">
    import { invoke } from "@tauri-apps/api/core";
    import { error } from "@charlesportwoodii/tauri-plugin-curia";
    import { I18n } from "#lib/i18n/index.js";
    import ProximityRing from "$radial/components/ProximityRing.svelte";
    import Toggle from "$radial/components/Toggle.svelte";
    import HelpLinks from "../../js/app/HelpLinks";
    import RadScreen from "../shell/RadScreen.svelte";
    import StepDots from "../shell/StepDots.svelte";

    interface Props {
        step: number;
        total: number;
        /** Called once the choice is saved. */
        oncontinue: () => void | Promise<void>;
    }
    let { step, total, oncontinue }: Props = $props();

    let share = $state(true);
    let failed = $state(false);
    let saving = false;

    // The button is never disabled. A second press while a save is running does nothing.
    async function save(): Promise<void> {
        if (saving) return;
        saving = true;
        failed = false;
        try {
            await invoke("set_telemetry", { value: share });
            await oncontinue();
        } catch (e) {
            saving = false;
            failed = true;
            void error(`Failed to save the usage choice: ${e}`);
        }
    }
</script>

<RadScreen label={I18n.t("Usage")}>
    {#snippet topbar()}
        <StepDots {step} {total} />
    {/snippet}

    <div class="rad-split">
        <div class="rad-visual-pane">
            <div class="rad-visual">
                <ProximityRing mode={share ? "lock" : "empty"} class="rad-ring--fill" />
                <span class="rad-caption">
                    <span class="rad-label">{I18n.t("Usage")}</span>
                    <span class="rad-caption__value">
                        {share ? I18n.t("SHARING IS ON") : I18n.t("SHARING IS OFF")}
                    </span>
                </span>
            </div>
        </div>
        <div class="rad-content-pane">
            <span class="rad-label rad-rise" style="--d: 50">01 · {I18n.t("Usage")}</span>
            <h2 class="rad-display rad-rise" style="--d: 120; margin-top: 12px; font-size: 2rem">
                {I18n.t("Help us")}<br /><b>{I18n.t("improve BVC.")}</b>
            </h2>
            <p class="rad-body rad-rise" style="--d: 210">
                {I18n.t(
                    "Anonymous usage data shows us which features people use and what to fix. Crash and error reports are always sent.",
                )}
            </p>

            <div class="rad-choices rad-rise" style="--d: 300">
                <!-- A label, so that a press anywhere on the card works the toggle. -->
                <label class="rad-choice" style="grid-template-columns: minmax(0, 1fr) auto">
                    <span>
                        <span class="rad-choice__title">{I18n.t("Send anonymous usage")}</span>
                        <span class="rad-choice__note">
                            {I18n.t("You can change this later in Settings, under About.")}
                        </span>
                    </span>
                    <Toggle bind:checked={share} label={I18n.t("Send anonymous usage")} />
                </label>
            </div>

            {#if failed}
                <div class="rad-callout" role="alert" style="margin-top: 18px">
                    <span class="rad-choice__title">
                        {I18n.t("Your choice could not be saved. Press Continue to try again.")}
                    </span>
                </div>
            {/if}

            <div class="rad-rise" style="--d: 360; margin-top: 18px">
                <button
                    class="rad-btn rad-btn--lg"
                    onclick={() => void HelpLinks.openPrivacyNotice()}
                >
                    {I18n.t("Privacy notice")}
                </button>
            </div>
        </div>
    </div>

    {#snippet footbar()}
        <span class="rad-label">{I18n.t("Microphone comes next")}</span>
        <button class="rad-btn rad-btn--lg rad-btn--primary" onclick={() => void save()}>
            {I18n.t("Continue")}
        </button>
    {/snippet}
</RadScreen>
