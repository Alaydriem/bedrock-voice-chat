package com.alaydriem.bedrockvoicechat.network

/**
 * When external mode last reached its BVC server, and the last failure. Any answer counts
 * as reached, an error status included: the server is up and the link works.
 */
class LinkHealth(private val clock: () -> Long = System::currentTimeMillis) {
    @Volatile
    private var lastOkAt: Long? = null

    @Volatile
    private var lastErrorAt: Long? = null

    @Volatile
    var lastError: String? = null
        private set

    fun recordOk() {
        lastOkAt = clock()
    }

    fun recordError(message: String) {
        lastError = message
        lastErrorAt = clock()
    }

    fun secsSinceOk(): Long? = lastOkAt?.let { (clock() - it) / 1000 }

    fun secsSinceError(): Long? = lastErrorAt?.let { (clock() - it) / 1000 }
}
