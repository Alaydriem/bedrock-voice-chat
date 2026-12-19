package com.alaydriem.bedrockvoicechat.server

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class StatusChangeLogTest {

    private fun preflight(attempt: Int, outcome: String, counted: Boolean, retry: Long?) = ServerStatus(
        phase = "preflight",
        tlsSource = "play",
        address = "172.128.32.156",
        tcpPort = 28280,
        quicPort = 28280,
        preflight = PreflightStatus(attempt, 3, outcome, retry, counted),
    )

    @Test
    fun `logs only on change`() {
        val log = StatusChangeLog()

        assertEquals(
            "[BVC] Preflight 1/3 failed: nothing accepted TCP 28280 at 172.128.32.156. Retrying in 15s.",
            log.lineFor(preflight(1, "Refused", true, 15))
        )
        assertNull(log.lineFor(preflight(1, "Refused", true, 15)))
        assertEquals(
            "[BVC] Preflight: registry asked to wait. Retrying in 60s. Does not count toward 3.",
            log.lineFor(preflight(1, "RateLimited", false, 60))
        )
        assertEquals(
            "[BVC] Bedrock Voice Chat is not running. Run /bvc status.",
            log.lineFor(ServerStatus(phase = "failed"))
        )
    }

    @Test
    fun `starting and stopped log nothing`() {
        val log = StatusChangeLog()

        assertNull(log.lineFor(ServerStatus(phase = "starting")))
        assertNull(log.lineFor(ServerStatus(phase = "stopped")))
    }
}
