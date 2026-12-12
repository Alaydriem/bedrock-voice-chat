package com.alaydriem.bedrockvoicechat.svc

/**
 * The peerlink of an external BVC server, read from its `/api/config`.
 *
 * Its link is configuration: present or not. With none, the operator has not paired
 * this bridge yet.
 */
class ExternalPeerlinkSource(
    private val resolve: () -> String?,
) : PeerlinkSource {

    override fun ask(): PeerlinkAnswer {
        val link = resolve()?.takeIf { it.isNotBlank() }
            ?: return PeerlinkAnswer.Unavailable(NOT_PAIRED)
        return PeerlinkAnswer.Ready(link)
    }

    private companion object {
        const val NOT_PAIRED =
            "Simple Voice Chat is present but this bridge is not paired. " +
                "Run `bvc-server relay pair` on the BVC server, then " +
                "/bvc peer <code> at this server's console."
    }
}
