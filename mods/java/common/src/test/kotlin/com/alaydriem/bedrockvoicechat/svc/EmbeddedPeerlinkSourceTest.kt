package com.alaydriem.bedrockvoicechat.svc

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class EmbeddedPeerlinkSourceTest {

    private fun source(alive: Boolean, ready: Boolean, link: String?) =
        EmbeddedPeerlinkSource({ link }, { ready }, { alive })

    // A server that died after booting may still hand out the link it had. Dialling it
    // would hide the failure behind a bridge that never connects.
    @Test
    fun `dead server is unavailable even with a link`() {
        val answer = source(alive = false, ready = true, link = "bvc1...").ask()

        assertTrue(answer is PeerlinkAnswer.Unavailable, "$answer")
        assertTrue((answer as PeerlinkAnswer.Unavailable).reason.contains("did not start"))
    }

    @Test
    fun `booting server is pending`() {
        assertEquals(PeerlinkAnswer.Pending, source(alive = true, ready = false, link = null).ask())
    }

    @Test
    fun `ready server with link is ready`() {
        assertEquals(
            PeerlinkAnswer.Ready("bvc1..."),
            source(alive = true, ready = true, link = "bvc1...").ask()
        )
    }

    @Test
    fun `ready server without link says peering is off`() {
        val answer = source(alive = true, ready = true, link = null).ask()

        assertTrue(answer is PeerlinkAnswer.Unavailable, "$answer")
        assertTrue(
            (answer as PeerlinkAnswer.Unavailable).reason.contains("embedded-config.server.peering")
        )
    }

    // The pairing steps belong to an external server. Printing them here is what sent
    // operators looking for a code that does not exist.
    @Test
    fun `embedded never mentions pairing`() {
        val answers = listOf(
            source(alive = false, ready = true, link = "bvc1...").ask(),
            source(alive = true, ready = false, link = null).ask(),
            source(alive = true, ready = true, link = "bvc1...").ask(),
            source(alive = true, ready = true, link = null).ask(),
        )

        for (answer in answers) {
            val reason = (answer as? PeerlinkAnswer.Unavailable)?.reason ?: continue
            assertFalse(reason.contains("bvc peer"), reason)
            assertFalse(reason.contains("relay pair"), reason)
        }
    }
}
