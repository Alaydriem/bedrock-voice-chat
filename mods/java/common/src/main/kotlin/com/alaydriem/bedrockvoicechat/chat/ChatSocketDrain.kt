package com.alaydriem.bedrockvoicechat.chat

import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport

/** What one drain found. [state] is `open`, `closed` or `failed`; [error] is set when failed. */
data class ChatSocketDrain(
    val frames: List<String>,
    val state: String,
    val error: ModClientErrorReport? = null
) {
    val isOpen: Boolean
        get() = state == "open"
}
