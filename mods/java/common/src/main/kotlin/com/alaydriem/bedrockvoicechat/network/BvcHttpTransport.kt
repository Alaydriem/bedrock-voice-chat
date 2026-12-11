package com.alaydriem.bedrockvoicechat.network

/**
 * Sends one HTTP request to the configured BVC server and blocks until it is answered or
 * has failed. The bearer token is the transport's to add. Never call from the game server
 * thread.
 */
interface BvcHttpTransport {
    fun send(
        method: String,
        path: String,
        body: String? = null,
        accept: String? = null,
        contentType: String? = null
    ): TransportResult
}
