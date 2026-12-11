package com.alaydriem.bedrockvoicechat.chat

/** One open chat WebSocket to the BVC server. Frames received wait until [drain]. */
interface ChatSocket {
    /** Queues a text frame. False once the socket is closed. */
    fun send(text: String): Boolean

    /** The frames received since the last drain, and the state after them. */
    fun drain(): ChatSocketDrain

    fun close()
}
