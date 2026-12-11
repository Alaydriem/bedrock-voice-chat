package com.alaydriem.bedrockvoicechat.chat

/** Opens a chat socket. Blocks until it is open or has failed; never call from the server thread. */
fun interface ChatSocketDialer {
    fun open(): ChatSocketDialResult
}
