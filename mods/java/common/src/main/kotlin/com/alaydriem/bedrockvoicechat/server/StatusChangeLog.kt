package com.alaydriem.bedrockvoicechat.server

/**
 * One console line each time the embedded server's boot moves on, so an operator watching
 * the game console sees preflight progress the native log file holds.
 */
class StatusChangeLog {
    private var last: Triple<String, Int?, String?>? = null

    /** The line for [status], or null when nothing changed since the last call. */
    fun lineFor(status: ServerStatus): String? {
        val key = Triple(status.phase, status.preflight?.attempt, status.preflight?.lastOutcome)
        if (key == last) return null
        last = key
        return text(status)?.let { "[BVC] $it" }
    }

    private fun text(status: ServerStatus): String? = when (status.phase) {
        "preflight" -> preflight(status)
        "claiming_name" -> "Preflight passed. Claiming a play name."
        "issuing_certificate" -> "Requesting a certificate for ${status.playName ?: "the play name"}."
        "running" -> "Voice server running at ${status.connect ?: "its configured address"}."
        "failed" -> "Bedrock Voice Chat is not running. Run /bvc status."
        else -> null
    }

    private fun preflight(status: ServerStatus): String? {
        val preflight = status.preflight ?: return null
        val retry = preflight.retryInSecs?.let { " Retrying in ${it}s." } ?: ""
        if (!preflight.counted) {
            val why = if (preflight.lastOutcome == "RateLimited") "registry asked to wait" else "registry did not answer"
            return "Preflight: $why.$retry Does not count toward ${preflight.max}."
        }
        val phrase = StatusFormatter.outcomePhrase(
            preflight.lastOutcome,
            status.address,
            StatusFormatter.probedPort(status),
            status.quicPort,
        )
        return "Preflight ${preflight.attempt}/${preflight.max} failed: $phrase.$retry"
    }
}
