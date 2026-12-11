package com.alaydriem.bedrockvoicechat.chat

import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport

/** The outcome of one dial. */
sealed class ChatSocketDialResult {
    data class Opened(val socket: ChatSocket) : ChatSocketDialResult()
    data class Failed(val report: ModClientErrorReport) : ChatSocketDialResult()
}
