package com.alaydriem.bedrockvoicechat.server

import com.alaydriem.bedrockvoicechat.update.UpdateStatus
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class StatusFormatterTest {

    private val nothingAnswered =
        "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/#nothing-answered-on-the-port"

    private fun status(
        phase: String,
        tlsSource: String = "play",
        address: String? = null,
        preflight: PreflightStatus? = null,
    ) = ServerStatus(
        phase = phase,
        version = "1.0.0-beta.36",
        protocol = "3.2.0",
        tlsSource = tlsSource,
        tcpPort = 28280,
        quicPort = 28280,
        address = address,
        preflight = preflight,
    )

    @Test
    fun `play running lists connect ports address tls players`() {
        val running = status("running", address = "172.128.32.156").copy(
            connect = "calm-otter-42.play.bedrockvc.stream:28280",
            certificateExpires = "2026-12-30T10:00:00Z",
            playersConnected = 3,
        )

        assertEquals(
            listOf(
                "BVC 1.0.0-beta.36 (protocol 3.2) — RUNNING",
                "Connect:  calm-otter-42.play.bedrockvc.stream:28280",
                "Ports:    TCP 28280 (HTTPS), UDP 28280 (voice)",
                "Address:  172.128.32.156 (seen by the registry)",
                "TLS:      play name, certificate valid until 2026-12-30",
                "Players:  3 connected",
            ),
            StatusFormatter.lines(running)
        )
        assertEquals(StatusColour.GREEN, StatusFormatter.colour("running"))
    }

    @Test
    fun `acme running has no address line`() {
        val running = status("running", tlsSource = "acme", address = "203.0.113.9").copy(
            connect = "voice.example.com:8444",
            tcpPort = 8444,
            quicPort = 8443,
            certificateExpires = "2027-02-11T00:00:00Z",
            playersConnected = 0,
        )

        assertEquals(
            listOf(
                "BVC 1.0.0-beta.36 (protocol 3.2) — RUNNING",
                "Connect:  voice.example.com:8444",
                "Ports:    TCP 8444 (HTTPS), UDP 8443 (voice)",
                "TLS:      ACME, certificate valid until 2027-02-11",
                "Players:  0 connected",
            ),
            StatusFormatter.lines(running)
        )
    }

    @Test
    fun `play running without address omits the line`() {
        val lines = StatusFormatter.lines(status("running").copy(connect = "a:1"))

        assertFalse(lines.any { it.startsWith("Address:") }, lines.toString())
    }

    @Test
    fun `preflight counted attempt`() {
        val preflight = status(
            "preflight",
            address = "172.128.32.156",
            preflight = PreflightStatus(2, 3, "Refused", 30, true),
        )

        assertEquals(
            listOf(
                "BVC 1.0.0-beta.36 (protocol 3.2) — PREFLIGHT",
                "Attempt 2/3 failed: nothing accepted TCP 28280 at 172.128.32.156",
                "Retrying in 30s.",
            ),
            StatusFormatter.lines(preflight)
        )
        assertEquals(StatusColour.YELLOW, StatusFormatter.colour("preflight"))
    }

    // Behind a proxy the registry probes server.enrollment.port, not the listen port. The
    // line names the port the operator has to open.
    @Test
    fun `a failure names the port the registry probed`() {
        val failed = status(
            "failed",
            address = "127.0.0.1",
            preflight = PreflightStatus(3, 3, "Refused", null, true, probedPort = 31499),
        ).copy(tcpPort = 31443, quicPort = 31443, helpUrl = nothingAnswered)

        val lines = StatusFormatter.lines(failed)

        assertEquals("Preflight 3/3: nothing accepted TCP 31499 at 127.0.0.1", lines[1])
        assertEquals("Ports:    TCP 31443 (HTTPS), UDP 31443 (voice)", lines[2])
        assertEquals(
            "[BVC] Preflight 2/3 failed: nothing accepted TCP 31499 at 127.0.0.1. Retrying in 30s.",
            StatusChangeLog().lineFor(
                status(
                    "preflight",
                    address = "127.0.0.1",
                    preflight = PreflightStatus(2, 3, "Refused", 30, true, probedPort = 31499),
                )
            )
        )
    }

    @Test
    fun `preflight rate limited does not count`() {
        val preflight = status("preflight", preflight = PreflightStatus(1, 3, "RateLimited", 1712, false))

        assertEquals(
            "Registry asked to wait. Retrying in 1712s (does not count toward 3).",
            StatusFormatter.lines(preflight)[1]
        )
    }

    @Test
    fun `preflight registry silent does not count`() {
        val preflight = status("preflight", preflight = PreflightStatus(0, 3, "RegistryTimeout", 60, false))

        assertEquals(
            "Registry did not answer. Retrying in 60s (does not count toward 3).",
            StatusFormatter.lines(preflight)[1]
        )
    }

    @Test
    fun `claiming name`() {
        assertEquals(
            listOf(
                "BVC 1.0.0-beta.36 (protocol 3.2) — CLAIMING NAME",
                "Preflight passed: 172.128.32.156 TCP 28280.",
            ),
            StatusFormatter.lines(status("claiming_name", address = "172.128.32.156"))
        )
    }

    @Test
    fun `issuing certificate shows name`() {
        val issuing = status("issuing_certificate").copy(playName = "calm-otter-42.play.bedrockvc.stream")

        assertEquals(
            listOf(
                "BVC 1.0.0-beta.36 (protocol 3.2) — ISSUING CERTIFICATE",
                "Name:     calm-otter-42.play.bedrockvc.stream",
            ),
            StatusFormatter.lines(issuing)
        )
    }

    @Test
    fun `failed preflight shows help`() {
        val failed = status(
            "failed",
            address = "172.128.32.156",
            preflight = PreflightStatus(3, 3, "Refused", null, true),
        ).copy(reason = "Bedrock Voice Chat did not start.\nProblem: x", helpUrl = nothingAnswered)

        assertEquals(
            listOf(
                "BVC 1.0.0-beta.36 (protocol 3.2) — FAILED",
                "Preflight 3/3: nothing accepted TCP 28280 at 172.128.32.156",
                "Ports:    TCP 28280 (HTTPS), UDP 28280 (voice)",
                "Help:     $nothingAnswered",
            ),
            StatusFormatter.lines(failed)
        )
        assertEquals(StatusColour.RED, StatusFormatter.colour("failed"))
    }

    @Test
    fun `failed other shows problem line and general help`() {
        val failed = status("failed", tlsSource = "acme").copy(
            reason = "Bedrock Voice Chat did not start.\nProblem: the database is locked\nFix:     close the other server",
            helpUrl = StatusFormatter.GENERAL_HELP,
        )

        assertEquals(
            listOf(
                "BVC 1.0.0-beta.36 (protocol 3.2) — FAILED",
                "Problem:  the database is locked",
                "Help:     ${StatusFormatter.GENERAL_HELP}",
            ),
            StatusFormatter.lines(failed)
        )
    }

    @Test
    fun `stopped`() {
        assertEquals(
            listOf("BVC 1.0.0-beta.36 (protocol 3.2) — STOPPED"),
            StatusFormatter.lines(status("stopped"))
        )
        assertEquals(StatusColour.RED, StatusFormatter.colour("stopped"))
    }

    @Test
    fun `external linked`() {
        assertEquals(
            listOf("BVC (external) — LINKED", "Server:   https://voice.example.com:8444", "Last OK:  12s ago"),
            StatusFormatter.external("https://voice.example.com:8444", 12, null, null)
        )
    }

    @Test
    fun `external not linked`() {
        assertEquals(
            listOf(
                "BVC (external) — NOT LINKED",
                "Server:   https://voice.example.com:8444",
                "Last error: connection refused (2m ago)",
            ),
            StatusFormatter.external("https://voice.example.com:8444", 600, "connection refused", 120)
        )
    }

    @Test
    fun `not configured`() {
        assertEquals(
            listOf("Bedrock Voice Chat is not configured. See embedded-config in config.yml."),
            StatusFormatter.notConfigured()
        )
    }

    @Test
    fun `status ends with the update line`() {
        val running = status("running")
        val update = UpdateStatus("1.0.0-beta.37", "1.0.0-beta.38")

        val report = StatusReport.build(running, null, null, update)

        assertEquals("Update:   1.0.0-beta.38 is available (you have 1.0.0-beta.37)", report.lines.last())
        assertEquals(StatusColour.GREEN, report.colour)
        assertFalse(StatusReport.build(running, null, null).lines.any { it.startsWith("Update:") })
    }

    // The status points to the wiki. The native report's own Fix line stays in the banner.
    @Test
    fun `no line contains fix`() {
        val failed = status("failed").copy(
            reason = "Bedrock Voice Chat did not start.\nProblem: p\nFix:     do this",
            helpUrl = StatusFormatter.GENERAL_HELP,
        )
        val all = listOf("running", "preflight", "claiming_name", "issuing_certificate", "stopped")
            .flatMap { StatusFormatter.lines(status(it)) } + StatusFormatter.lines(failed)

        assertFalse(all.any { it.contains("Fix") }, all.toString())
    }

    @Test
    fun `parse returns null on bad json`() {
        assertNull(ServerStatus.parse("{"))
        assertNull(ServerStatus.parse(null))
    }

    @Test
    fun `parse reads the native field names`() {
        val parsed = ServerStatus.parse(
            """{"phase":"preflight","version":"v","protocol":"4.0.0","tls_source":"play","play_name":null,
               "connect":null,"address":"203.0.113.9","tcp_port":443,"quic_port":444,"certificate_expires":null,
               "players_connected":null,"preflight":{"attempt":1,"max":3,"last_outcome":"TimedOut",
               "retry_in_secs":15,"counted":true},"reason":null,"help_url":"h"}"""
        )

        assertEquals(PreflightStatus(1, 3, "TimedOut", 15, true), parsed?.preflight)
        assertEquals(444, parsed?.quicPort)
        assertEquals("h", parsed?.helpUrl)
    }
}
