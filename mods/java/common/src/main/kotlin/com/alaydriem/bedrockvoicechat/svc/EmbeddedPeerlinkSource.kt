package com.alaydriem.bedrockvoicechat.svc

/**
 * The peerlink of the BVC server this mod embeds.
 *
 * The embedded server grants this bridge itself, so it never needs pairing. Its only
 * states are starting, ready, and not running.
 */
class EmbeddedPeerlinkSource(
    private val peerlink: () -> String?,
    private val ready: () -> Boolean,
    private val alive: () -> Boolean,
) : PeerlinkSource {

    override fun ask(): PeerlinkAnswer {
        // Checked first: a server that died after booting can still hold its old link.
        if (!alive()) {
            return PeerlinkAnswer.Unavailable(NOT_STARTED)
        }
        if (!ready()) {
            return PeerlinkAnswer.Pending
        }
        val link = peerlink()?.takeIf { it.isNotBlank() }
            ?: return PeerlinkAnswer.Unavailable(PEERING_OFF)
        return PeerlinkAnswer.Ready(link)
    }

    private companion object {
        const val NOT_STARTED =
            "Simple Voice Chat bridge is off because Bedrock Voice Chat did not start. See the error above."
        const val PEERING_OFF =
            "Simple Voice Chat bridge is off because peering is turned off. Set embedded-config.server.peering to true and restart the server."
    }
}
