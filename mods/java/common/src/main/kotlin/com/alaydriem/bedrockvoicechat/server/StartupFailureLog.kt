package com.alaydriem.bedrockvoicechat.server

/**
 * The block logged when the embedded server stops with an error.
 *
 * The native side renders the problem, the setting and the fix. This frames it so it
 * stands out in a busy console, and says what is off until it is fixed.
 */
object StartupFailureLog {
    private val SEPARATOR = "=".repeat(62)
    private const val NO_REASON = "Bedrock Voice Chat did not start, and gave no reason."
    private const val CONSEQUENCE =
        "Voice chat and the Simple Voice Chat bridge are off until this is fixed."

    fun lines(lastError: String?): List<String> {
        val report = lastError?.takeIf { it.isNotBlank() }?.lines() ?: listOf(NO_REASON)
        return listOf(SEPARATOR) + report + listOf(CONSEQUENCE, SEPARATOR)
    }
}
