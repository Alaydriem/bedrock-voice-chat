package com.alaydriem.bedrockvoicechat.server

/**
 * Reads the embedded server's status while it boots and logs one line per change, until
 * the boot ends in `running`, `failed` or `stopped`.
 */
class StatusPoller(
    private val read: () -> ServerStatus?,
    private val log: (String) -> Unit,
) {
    private val changes = StatusChangeLog()

    /** One read. False once polling should stop. */
    fun tick(): Boolean {
        val status = read() ?: return true
        changes.lineFor(status)?.let(log)
        return status.phase !in TERMINAL
    }

    companion object {
        private val TERMINAL = setOf("running", "failed", "stopped")
    }
}
