package com.alaydriem.bedrockvoicechat.network

import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport

/** A transport that answers from a queue and records each request. */
class FakeTransport(vararg replies: TransportResult) : BvcHttpTransport {
    data class Sent(val method: String, val path: String, val body: String?)

    private val queue = ArrayDeque(replies.toList())
    val sent = mutableListOf<Sent>()

    fun reply(result: TransportResult) {
        queue.addLast(result)
    }

    override fun send(
        method: String,
        path: String,
        body: String?,
        accept: String?,
        contentType: String?
    ): TransportResult {
        sent += Sent(method, path, body)
        return queue.removeFirstOrNull() ?: TransportResult.Response(200, "")
    }

    companion object {
        fun failure(kind: String, host: String = "abc.play.bedrockvc.stream", port: Int? = 28280) =
            TransportResult.Failure(ModClientErrorReport(kind, host, port, "$kind happened"))
    }
}
