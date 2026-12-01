import * as Sentry from "@sentry/browser";
import type { Breadcrumb, ErrorEvent } from "@sentry/browser";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppInfo } from "./bindings/AppInfo";
import type { DeviceInfo } from "./bindings/DeviceInfo";
import type { TelemetryIdentity } from "./bindings/TelemetryIdentity";
import { Scrubber, type ScrubResult } from "./telemetry/Scrubber";

export class SentryManager {
    private static readonly CHANGED_EVENT = "telemetry-context-changed";

    private static readonly scrubber = new Scrubber();
    private static identity: TelemetryIdentity | null = null;
    private static unlisten: UnlistenFn | null = null;

    /**
     * Reports as the same client the Rust side is: its release and environment, its session
     * context on every event, and the same scrubbing of free text before anything is sent.
     */
    static async initialize(): Promise<void> {
        const dsn = import.meta.env.SENTRY_DSN as string | undefined;
        if (!dsn) return;

        try {
            SentryManager.applyTelemetryIdentity(
                await invoke<TelemetryIdentity>("get_telemetry_identity"),
            );
        } catch {
            // Reported below once Sentry is up; events still go out, scrubbed by the patterns
            // that need no known set.
        }

        Sentry.init({
            dsn,
            release: SentryManager.identity?.release,
            environment: SentryManager.identity?.environment ?? import.meta.env.MODE,
            beforeSend: (event) => SentryManager.scrubEvent(event),
            beforeBreadcrumb: (breadcrumb) => SentryManager.scrubBreadcrumb(breadcrumb),
        });

        try {
            SentryManager.unlisten = await listen<TelemetryIdentity>(
                SentryManager.CHANGED_EVENT,
                (event) => SentryManager.applyTelemetryIdentity(event.payload),
            );
        } catch (e) {
            Sentry.captureException(e);
        }

        void SentryManager.applyAppInfoTags();
        void SentryManager.applyDevice();
    }

    static cleanup(): void {
        SentryManager.unlisten?.();
        SentryManager.unlisten = null;
    }

    /**
     * A condition worth counting in the field, from code that recovered and has nothing
     * to throw. No-op until `initialize` has run, which mirrors every other capture.
     */
    static warning(message: string): void {
        Sentry.captureMessage(message, "warning");
    }

    /**
     * Reports under `userId` from now on. The platform ID is the Sentry user on both the Rust
     * and the webview side, so a player's session is one user across the two.
     */
    static setUser(userId: string): void {
        Sentry.setUser(userId ? { id: userId } : null);
    }

    private static applyTelemetryIdentity(identity: TelemetryIdentity): void {
        SentryManager.identity = identity;
        SentryManager.scrubber.update(identity);
        SentryManager.setUser(identity.platform_id);
    }

    // The session values the Rust enricher adds to its events, absent ones left out. Applied
    // per event rather than on the scope, so a disconnect removes them on the next send.
    private static sessionTags(): Record<string, string> {
        const identity = SentryManager.identity;
        if (!identity) return {};
        const tags: Record<string, string> = {
            session_id: identity.refs.session_id,
            ref_key: identity.key_id,
        };
        if (identity.refs.player_ref) tags.player_ref = identity.refs.player_ref;
        if (identity.refs.server_ref) tags.server_ref = identity.refs.server_ref;
        if (identity.refs.server_kind) tags.server_kind = identity.refs.server_kind;
        return tags;
    }

    private static scrubInto(text: string, refs: ScrubResult): string {
        const result = SentryManager.scrubber.scrub(text);
        for (const r of result.playerRefs) if (!refs.playerRefs.includes(r)) refs.playerRefs.push(r);
        for (const r of result.serverRefs) if (!refs.serverRefs.includes(r)) refs.serverRefs.push(r);
        return result.text;
    }

    private static scrubEvent(event: ErrorEvent): ErrorEvent {
        const refs: ScrubResult = { text: "", playerRefs: [], serverRefs: [] };
        if (event.message) event.message = SentryManager.scrubInto(event.message, refs);
        for (const exception of event.exception?.values ?? []) {
            if (exception.value) exception.value = SentryManager.scrubInto(exception.value, refs);
        }
        for (const breadcrumb of event.breadcrumbs ?? []) {
            SentryManager.scrubBreadcrumbInto(breadcrumb, refs);
        }
        if (event.request?.url) event.request.url = SentryManager.scrubInto(event.request.url, refs);

        event.tags = { ...event.tags, ...SentryManager.sessionTags() };
        if (refs.playerRefs.length > 0 || refs.serverRefs.length > 0) {
            event.contexts = {
                ...event.contexts,
                refs: { player_refs: refs.playerRefs, server_refs: refs.serverRefs },
            };
        }
        return event;
    }

    private static scrubBreadcrumb(breadcrumb: Breadcrumb): Breadcrumb {
        SentryManager.scrubber.scrubBreadcrumb(breadcrumb);
        return breadcrumb;
    }

    private static scrubBreadcrumbInto(breadcrumb: Breadcrumb, refs: ScrubResult): void {
        const result = SentryManager.scrubber.scrubBreadcrumb(breadcrumb);
        for (const r of result.playerRefs) if (!refs.playerRefs.includes(r)) refs.playerRefs.push(r);
        for (const r of result.serverRefs) if (!refs.serverRefs.includes(r)) refs.serverRefs.push(r);
    }

    private static async applyAppInfoTags(): Promise<void> {
        try {
            const info = await invoke<AppInfo>("get_app_info");
            Sentry.setTags({
                version: info.app_version,
                build_number: info.build_number,
            });
        } catch (e) {
            Sentry.captureException(e);
        }
    }

    // The webview's user agent names neither the phone model nor, on iOS, the real OS version.
    // The Rust side reads both from the platform, and this reports the same values.
    private static async applyDevice(): Promise<void> {
        try {
            const device = await invoke<DeviceInfo | null>("get_device_info");
            if (!device) return;

            Sentry.setContext("os", {
                name: device.os_name,
                version: device.os_version,
                build: device.os_build,
                kernel_version: device.kernel_version,
            });
            Sentry.setContext("device", {
                manufacturer: device.manufacturer,
                brand: device.brand,
                model: device.model,
                model_id: device.model_id,
                family: device.family,
            });
        } catch (e) {
            Sentry.captureException(e);
        }
    }
}
