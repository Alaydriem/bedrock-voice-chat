import * as Sentry from "@sentry/browser";
import { invoke } from "@tauri-apps/api/core";
import type { AppInfo } from "./bindings/AppInfo";
import type { DeviceInfo } from "./bindings/DeviceInfo";

export class SentryManager {
    private static initialized = false;

    static initialize(): void {
        const dsn = import.meta.env.SENTRY_DSN as string | undefined;
        if (!dsn) return;

        Sentry.init({
            dsn,
            environment: import.meta.env.MODE,
            // Session counts are usage data, and the SDK would send them without asking.
            integrations: (defaults) => defaults.filter((i) => i.name !== "BrowserSession"),
            // Control labels and console text can hold gamertags and server names.
            beforeBreadcrumb: (breadcrumb) =>
                breadcrumb.category?.startsWith("ui.") || breadcrumb.category === "console"
                    ? null
                    : breadcrumb,
        });
        SentryManager.initialized = true;

        void SentryManager.applyAppInfoTags();
        void SentryManager.applyIdentity();
    }

    /** Whether reports can be sent: a DSN is set and `initialize` has run. */
    static isAvailable(): boolean {
        return SentryManager.initialized;
    }

    /**
     * A condition worth counting in the field, from code that recovered and has nothing
     * to throw. No-op until `initialize` has run, which mirrors every other capture.
     *
     * A captured message is usage data: it is sent only while the usage switch is on, and
     * not at all when the switch cannot be read.
     */
    static async warning(message: string): Promise<void> {
        try {
            if (await invoke<boolean>("get_telemetry")) {
                Sentry.captureMessage(message, "warning");
            }
        } catch {
            return;
        }
    }

    /**
     * Reports under `userId` from now on. The platform ID is the Sentry user on both the Rust
     * and the webview side, so a player's session is one user across the two.
     */
    static setUser(userId: string): void {
        Sentry.setUser(userId ? { id: userId } : null);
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
    private static async applyIdentity(): Promise<void> {
        try {
            SentryManager.setUser(await invoke<string>("get_platform_id"));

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
