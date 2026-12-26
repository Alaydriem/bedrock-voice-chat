/** Which screen explains an audio session the operating system refused to start. */
export default class AudioSessionFault {
    static readonly HELD_ELSEWHERE = "AUDI04";
    static readonly NOT_STARTED = "SERV01";

    /**
     * How iOS says that another app or a call has the audio.
     *
     * The two numbers are `AVAudioSession` codes: insufficient priority (`!pri`) and cannot
     * interrupt others (`!int`). The phrase is the description iOS can give in place of a code
     * when the activation itself is refused.
     */
    private static readonly HELD = ["561017449", "560557684", "session activation failed"];

    static isHeldElsewhere(reason: string): boolean {
        const text = reason.toLowerCase();
        return AudioSessionFault.HELD.some((sign) => text.includes(sign));
    }

    static codeFor(reason: string): string {
        return AudioSessionFault.isHeldElsewhere(reason)
            ? AudioSessionFault.HELD_ELSEWHERE
            : AudioSessionFault.NOT_STARTED;
    }
}
