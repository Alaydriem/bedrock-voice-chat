package com.alaydriem.bedrockvoicechat.chat

import com.alaydriem.bedrockvoicechat.native.BvcNative
import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport
import com.alaydriem.bedrockvoicechat.network.NativeHttpTransport
import com.google.gson.Gson
import com.google.gson.JsonObject
import com.sun.jna.Pointer

/**
 * [ChatSocket] over the native library's chat socket, on the same native client (and so the
 * same TLS policy and port) as the mod's HTTP requests.
 *
 * Every call is synchronized: [close] frees the native handle, and a drain racing it would
 * read freed memory.
 */
class NativeChatSocket private constructor(private var handle: Pointer?) : ChatSocket {

    /** Opens sockets on [transport]'s native client. */
    class Dialer(private val transport: NativeHttpTransport) : ChatSocketDialer {
        // The dial holds the client open until it returns, so closing the client waits for it.
        override fun open(): ChatSocketDialResult =
            transport.withClient { client ->
                val handle = BvcNative.chatSocketOpen(client)
                    ?: return@withClient ChatSocketDialResult.Failed(
                        BvcNative.lastErrorReport()
                            ?: ModClientErrorReport("protocol", "", null, BvcNative.getLastError() ?: "unknown failure")
                    )
                ChatSocketDialResult.Opened(NativeChatSocket(handle))
            } ?: ChatSocketDialResult.Failed(ModClientErrorReport("protocol", "", null, "the native client is closed"))
    }

    companion object {
        private val GSON = Gson()
    }

    @Synchronized
    override fun send(text: String): Boolean {
        val socket = handle ?: return false
        return BvcNative.chatSocketSend(socket, text)
    }

    @Synchronized
    override fun drain(): ChatSocketDrain {
        val socket = handle ?: return ChatSocketDrain(emptyList(), "closed")
        val json = BvcNative.chatSocketDrain(socket) ?: return ChatSocketDrain(emptyList(), "closed")
        return parse(json)
    }

    @Synchronized
    override fun close() {
        val socket = handle ?: return
        handle = null
        BvcNative.chatSocketClose(socket)
    }

    private fun parse(json: String): ChatSocketDrain = try {
        val root = GSON.fromJson(json, JsonObject::class.java)
        val frames = root.getAsJsonArray("frames")?.map { it.asString } ?: emptyList()
        val state = root.getAsJsonObject("state")
        val name = state?.get("state")?.asString ?: "closed"
        val error = state?.getAsJsonObject("error")?.let { GSON.fromJson(it, ModClientErrorReport::class.java) }
        ChatSocketDrain(frames, name, error)
    } catch (e: Exception) {
        ChatSocketDrain(emptyList(), "failed", ModClientErrorReport("protocol", "", null, "an unreadable drain from the native socket"))
    }
}
