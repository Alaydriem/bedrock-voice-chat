package com.alaydriem.bedrockvoicechat.svc

/** Where the bridge gets the link it dials. Asked again on every attempt. */
fun interface PeerlinkSource {
    fun ask(): PeerlinkAnswer
}
