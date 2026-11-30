import { describe, expect, it } from "vitest";
import { SentryReleaseName } from "../../js/telemetry/SentryReleaseName";

// The same rule as client/src-tauri/build.rs, so webview events and source maps land in the
// release the Rust side reports under.
describe("SentryReleaseName", () => {
    const version = "1.0.0-beta.27";

    it("uses the Android version code on Android", () => {
        expect(
            SentryReleaseName.resolve(
                { TAURI_ENV_PLATFORM: "android", ANDROID_VERSION_CODE: "123" },
                version,
            ),
        ).toBe("123");
    });

    it("uses the iOS build number on iOS", () => {
        expect(
            SentryReleaseName.resolve({ TAURI_ENV_PLATFORM: "ios", IOS_BUILD_NUMBER: "45" }, version),
        ).toBe("45");
    });

    it("uses the macOS build number on macOS", () => {
        expect(
            SentryReleaseName.resolve(
                { TAURI_ENV_PLATFORM: "darwin", MACOS_BUILD_NUMBER: "7" },
                version,
            ),
        ).toBe("7");
    });

    it("uses the package version on Windows", () => {
        expect(
            SentryReleaseName.resolve(
                { TAURI_ENV_PLATFORM: "windows", MACOS_BUILD_NUMBER: "7" },
                version,
            ),
        ).toBe(version);
    });

    it("falls back to the package version without a build number", () => {
        expect(SentryReleaseName.resolve({ TAURI_ENV_PLATFORM: "android" }, version)).toBe(version);
        expect(SentryReleaseName.resolve({}, version)).toBe(version);
    });
});
