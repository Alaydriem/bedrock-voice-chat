/**
 * The Sentry release name for this build, by the same rule as `client/src-tauri/build.rs`, so
 * the webview's events and uploaded source maps land in the release the Rust side reports.
 */
export class SentryReleaseName {
    static resolve(env: Record<string, string | undefined>, version: string): string {
        const buildNumber = (name: string): string => env[name] || version;
        switch (env.TAURI_ENV_PLATFORM) {
            case "ios":
                return buildNumber("IOS_BUILD_NUMBER");
            case "android":
                return buildNumber("ANDROID_VERSION_CODE");
            case "darwin":
            case "macos":
                return buildNumber("MACOS_BUILD_NUMBER");
            default:
                return version;
        }
    }
}
