package com.alaydriem.bedrockvoicechat.network

import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport

/** What one request to the BVC server came back with. */
sealed class TransportResult {
    /** The server answered. Any status, including an error status, is a response. */
    data class Response(val status: Int, val body: String) : TransportResult() {
        val isSuccess: Boolean
            get() = status in 200..299
    }

    /** No answer: the request never reached the server or TLS refused it. */
    data class Failure(val report: ModClientErrorReport) : TransportResult()
}
