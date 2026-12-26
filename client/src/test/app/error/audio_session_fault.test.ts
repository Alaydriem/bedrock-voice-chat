import { describe, expect, it } from "vitest";
import AudioSessionFault from "../../../js/app/error/AudioSessionFault";
import FaultCatalog from "../../../js/app/error/FaultCatalog";

describe("naming a refused audio session", () => {
    it("blames another app when iOS refuses the activation", () => {
        for (const reason of [
            "Failed to start audio session: The operation couldn’t be completed. (OSStatus error 561017449.)",
            "Failed to start audio session: The operation couldn’t be completed. (OSStatus error 560557684.)",
            "Failed to start audio session: Session activation failed",
        ]) {
            expect(AudioSessionFault.codeFor(reason), reason).toBe("AUDI04");
        }
    });

    it("does not blame another app for any other refusal", () => {
        for (const reason of [
            "Audio permission not granted",
            "Failed to start audio session: The operation couldn’t be completed. (OSStatus error -50.)",
            "",
        ]) {
            expect(AudioSessionFault.codeFor(reason), reason).toBe("SERV01");
        }
    });
});

/** `resolve` answers an undefined code with the catch-all copy, so read DEFINITIONS directly. */
describe("the startup fault definitions", () => {
    it("offers a retry on both", () => {
        expect(FaultCatalog.DEFINITIONS.AUDI04?.primaryAction.url).toBe("/dashboard");
        expect(FaultCatalog.DEFINITIONS.BOOT01?.primaryAction.url).toBe("/dashboard");
    });
});
