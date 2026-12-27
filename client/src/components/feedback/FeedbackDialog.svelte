<script lang="ts">
    import { tick } from "svelte";
    import { I18n } from "#lib/i18n/index.js";
    import type { FeedbackKind } from "../../js/bindings/FeedbackKind";
    import { FeedbackManager } from "../../js/app/feedback/FeedbackManager";

    interface Props {
        open: boolean;
        /** The fault the person is reporting from, when the form was opened on one. */
        errorCode?: string;
        onclose: () => void;
    }
    let { open, errorCode, onclose }: Props = $props();

    const manager = new FeedbackManager();

    let kind = $state<FeedbackKind>("problem");
    let message = $state("");
    let status = $state<"writing" | "sending" | "sent" | "failed">("writing");
    let box = $state<HTMLTextAreaElement | null>(null);
    let sendButton = $state<HTMLButtonElement | null>(null);
    let doneButton = $state<HTMLButtonElement | null>(null);

    const kinds = $derived<{ id: FeedbackKind; label: string; prompt: string; hint: string }[]>([
        {
            id: "problem",
            label: I18n.t("Problem"),
            prompt: I18n.t("What went wrong?"),
            hint: I18n.t("What were you doing, and what happened?"),
        },
        {
            id: "idea",
            label: I18n.t("Idea"),
            prompt: I18n.t("What would you like to see?"),
            hint: I18n.t("What should BVC do, and how would it help?"),
        },
        {
            id: "working",
            label: I18n.t("Working well"),
            prompt: I18n.t("What is working well?"),
            hint: I18n.t("Which part works well, and what should we keep as it is?"),
        },
    ]);
    const chosen = $derived(kinds.find((k) => k.id === kind)!);

    let opener: HTMLElement | null = null;

    // Before the form is on screen, so that focus is still on whatever opened it.
    $effect.pre(() => {
        if (open) opener = document.activeElement as HTMLElement | null;
    });

    $effect(() => {
        if (open) box?.focus();
    });

    async function send(): Promise<void> {
        if (status === "sending" || !message.trim()) return;
        status = "sending";
        // Not every webview focuses a pressed button, and the wait can be long.
        sendButton?.focus();
        const sent = await manager.send(kind, message, errorCode);

        if (sent) {
            message = "";
            // A dialog closed while the message was on its way opens on an empty form.
            status = open ? "sent" : "writing";
        } else {
            status = "failed";
        }

        // The pressed button may have been replaced, which drops focus out of the dialog.
        await tick();
        (sent ? doneButton : sendButton)?.focus();
    }

    function close(): void {
        if (status !== "sending") status = "writing";
        onclose();
        if (opener?.isConnected) opener.focus();
    }

    function onkeydown(event: KeyboardEvent): void {
        if (open && event.key === "Escape") close();
    }
</script>

<svelte:window {onkeydown} />

{#if open}
    <div class="rad-scrim rad-scrim--modal is-on" onclick={close} aria-hidden="true"></div>
    <div
        class="rad-modal is-open feedback-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={I18n.t("Send feedback")}
    >
        <!-- Present in both states, so that a screen reader hears its content arrive. -->
        <div role="status">
            {#if status === "sending"}
                <span class="announce">{I18n.t("Sending")}</span>
            {:else if status === "sent"}
                <h5 class="rad-modal__title">{I18n.t("Thank you for your feedback.")}</h5>
            {/if}
        </div>

        {#if status === "sent"}
            <div class="rad-modal__actions">
                <button class="rad-btn rad-btn--primary" bind:this={doneButton} onclick={close}>
                    {I18n.t("Done")}
                </button>
            </div>
        {:else}
            <h5 class="rad-modal__title">{I18n.t("Send feedback")}</h5>
            <p>{I18n.t("This goes straight to the developer. It is not a public review.")}</p>

            <div class="rad-fields">
                <span class="rad-segmented" role="group" aria-label={I18n.t("Kind of feedback")}>
                    {#each kinds as option (option.id)}
                        <button
                            type="button"
                            aria-pressed={kind === option.id}
                            disabled={status === "sending"}
                            onclick={() => (kind = option.id)}
                        >
                            {option.label}
                        </button>
                    {/each}
                </span>

                <label class="rad-field-row">
                    <span class="rad-field-row__label">{chosen.prompt}</span>
                    <span class="rad-input">
                        <textarea
                            rows="5"
                            maxlength="2000"
                            placeholder={chosen.hint}
                            readonly={status === "sending"}
                            bind:this={box}
                            bind:value={message}
                        ></textarea>
                    </span>
                </label>

                <span class="rad-field-row__note">
                    {I18n.t("We also send your app version, operating system, device model, language, time zone, platform ID and a record of recent app activity.")}
                    {#if errorCode}
                        {I18n.tf("The error code {code} goes with it.", { code: errorCode })}
                    {/if}
                    {I18n.t("Please leave out names, emails and passwords.")}
                </span>

                {#if status === "failed"}
                    <div class="rad-callout rad-callout--bad failed" role="alert">
                        <span>
                            <b>{I18n.t("That didn't send.")}</b>
                            {I18n.t("Check your connection and try again. Your message is still here.")}
                        </span>
                    </div>
                {/if}
            </div>

            <div class="rad-modal__actions">
                <button class="rad-btn rad-btn--quiet" onclick={close}>{I18n.t("Cancel")}</button>
                <button
                    class="rad-btn rad-btn--primary"
                    bind:this={sendButton}
                    disabled={status !== "sending" && !message.trim()}
                    aria-disabled={status === "sending"}
                    onclick={() => void send()}
                >
                    {status === "sending" ? I18n.t("Sending") : I18n.t("Send")}
                </button>
            </div>
        {/if}
    </div>
{/if}

<style>
    .feedback-dialog {
        width: min(480px, 92%);
        max-height: 92%;
        overflow-y: auto;
    }

    /* Heard by a screen reader; the button already shows it. */
    .announce {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
    }

    .rad-segmented {
        align-self: flex-start;
    }

    textarea {
        width: 100%;
        padding: 10px 12px;
        border: 0;
        outline: 0;
        background: transparent;
        color: var(--color-rad-tx);
        font: inherit;
        font-size: var(--text-rad-sm);
        line-height: 1.5;
        resize: none;
    }

    .failed {
        margin: 0;
    }

    @container rad (max-width: 560px) {
        .feedback-dialog {
            padding: 18px;
        }
    }
</style>
