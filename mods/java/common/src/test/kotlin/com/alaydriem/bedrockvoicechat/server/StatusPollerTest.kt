package com.alaydriem.bedrockvoicechat.server

import com.alaydriem.bedrockvoicechat.network.LinkHealth
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class StatusPollerTest {

    private fun preflight(attempt: Int) = ServerStatus(
        phase = "preflight",
        tlsSource = "play",
        address = "203.0.113.9",
        tcpPort = 443,
        quicPort = 443,
        preflight = PreflightStatus(attempt, 3, "Refused", 15, true),
    )

    @Test
    fun `stops after a terminal phase and logs each change once`() {
        val script = ArrayDeque(
            listOf(preflight(1), preflight(1), preflight(2), ServerStatus(phase = "failed"))
        )
        val logged = mutableListOf<String>()
        val poller = StatusPoller({ script.removeFirst() }) { logged += it }

        assertTrue(poller.tick())
        assertTrue(poller.tick())
        assertTrue(poller.tick())
        assertFalse(poller.tick())

        assertEquals(3, logged.size, logged.toString())
        assertEquals("[BVC] Bedrock Voice Chat is not running. Run /bvc status.", logged.last())
    }

    @Test
    fun `an unreadable status keeps polling`() {
        val poller = StatusPoller({ null }) { }

        assertTrue(poller.tick())
    }

    @Test
    fun `external status reads link health`() {
        var now = 100_000L
        val health = LinkHealth { now }
        health.recordOk()
        now += 12_000

        val linked = StatusReport.build(null, "https://voice.example.com:8444", health)
        assertEquals(StatusColour.GREEN, linked.colour)
        assertEquals("Last OK:  12s ago", linked.lines.last())

        health.recordError("connection refused")
        now += 120_000
        val down = StatusReport.build(null, "https://voice.example.com:8444", health)
        assertEquals(StatusColour.RED, down.colour)
        assertEquals("Last error: connection refused (2m ago)", down.lines.last())
    }

    @Test
    fun `nothing configured says so`() {
        val report = StatusReport.build(null, null, null)

        assertEquals(listOf("Bedrock Voice Chat is not configured. See embedded-config in config.yml."), report.lines)
    }
}
