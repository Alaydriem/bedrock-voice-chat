<script lang="ts">
    import { I18n } from "#lib/i18n/index.js";
    import RadScreen from "../shell/RadScreen.svelte";

    interface Props {
        ondeal: () => void;
        onnodecraftguide: () => void;
        onguide: () => void;
        oncopyinvite: () => void;
        onback: () => void;
        onsignin: () => void;
    }
    let { ondeal, onnodecraftguide, onguide, oncopyinvite, onback, onsignin }: Props = $props();
</script>

<RadScreen label={I18n.t("No server yet")}>
    <div class="rad-gate-scroll">
        <div class="rad-gate-head">
            <span class="rad-label rad-rise" style="--d: 30"
                >{I18n.t("Bedrock or Java server hosting with BVC")}</span
            >
            <h2 class="rad-gate-head__question rad-rise" style="--d: 90">
                {I18n.t("Create a")} <b>{I18n.t("Nodecraft Server")}</b>
            </h2>
            <p class="rad-gate-head__note rad-rise" style="--d: 150">
                {I18n.t(
                    "Need a Minecraft Server? Don't know where to start? Run BVC on Nodecraft, and get 30% off your first month of hosting.",
                )}
            </p>

            <button class="rad-btn rad-btn--primary rad-btn--lg rad-rise" style="--d: 210" onclick={ondeal}>
                {I18n.t("Get a Minecraft Server with BVC")} &#8599;
            </button>

            <div class="rad-steps rad-gate-head__block rad-rise" style="--d: 270">
                <div class="rad-step">
                    <span class="rad-step__n">1</span>
                    <span
                        ><span class="rad-step__title">{I18n.t("Order a Pro server with the deal")}</span>
                        <span class="rad-step__note"
                            >{I18n.t("BVC needs the Pro plan and its Dedicated IP")}</span
                        ></span
                    >
                </div>
                <div class="rad-step">
                    <span class="rad-step__n">2</span>
                    <span
                        ><span class="rad-step__title">{I18n.t("Follow the Nodecraft guide")}</span>
                        <span class="rad-step__note"
                            >{I18n.t("Install BVC and add its config file")}</span
                        >
                        <button class="rad-pill-link" onclick={onnodecraftguide}>
                            {I18n.t("Nodecraft guide")} <span class="rad-pill-link__ext">&#8599;</span>
                        </button></span
                    >
                </div>
                <div class="rad-step">
                    <span class="rad-step__n">3</span>
                    <span
                        ><span class="rad-step__title"
                            >{I18n.t("Share the address — everyone talks")}</span
                        ></span
                    >
                </div>
            </div>

            <div class="rad-choices rad-gate-head__block rad-rise" style="--d: 330">
                <button class="rad-choice" onclick={onguide}>
                    <span>
                        <span class="rad-choice__title">{I18n.t("Your own server")}</span>
                        <span class="rad-choice__note">
                            {I18n.t("Run your own BVC instance alongside your server")}
                        </span>
                    </span>
                    <span class="rad-choice__action">{I18n.t("Install guide →")}</span>
                </button>
                <button class="rad-choice" onclick={oncopyinvite}>
                    <span>
                        <span class="rad-choice__title">{I18n.t("A friend runs the server")}</span>
                        <span class="rad-choice__note">
                            {I18n.t(
                                "They only have to do it once. Copy a short message with the guide link and send it over.",
                            )}
                        </span>
                    </span>
                    <span class="rad-choice__action">{I18n.t("Copy message →")}</span>
                </button>
            </div>
        </div>
    </div>

    {#snippet footbar()}
        <button class="rad-btn rad-btn--quiet" onclick={onback}>{I18n.t("Back")}</button>
        <button class="rad-btn rad-btn--quiet" onclick={onsignin}
            >{I18n.t("I have an address — sign in")}</button
        >
    {/snippet}
</RadScreen>
