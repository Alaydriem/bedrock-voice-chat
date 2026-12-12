package com.alaydriem.bedrockvoicechat.svc

/** What the BVC server this bridge dials can say about its peerlink right now. */
sealed interface PeerlinkAnswer {
    data class Ready(val link: String) : PeerlinkAnswer

    // The server is still starting; ask again.
    data object Pending : PeerlinkAnswer

    // No link will come without the operator acting. `reason` says what to do.
    data class Unavailable(val reason: String) : PeerlinkAnswer
}
