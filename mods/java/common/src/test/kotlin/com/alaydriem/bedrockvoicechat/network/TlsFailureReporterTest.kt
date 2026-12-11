package com.alaydriem.bedrockvoicechat.network

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Test

class TlsFailureReporterTest {
    private val logged = mutableListOf<String>()
    private val reporter = TlsFailureReporter { logged += it }

    private fun fail(kind: String) {
        reporter.failure((FakeTransport.failure(kind)).report)
    }

    @Test
    fun `each TLS kind names its fix`() {
        val host = "abc.play.bedrockvc.stream"
        val expected = mapOf(
            "tls13_unsupported" to "The BVC server at $host:28280 does not offer TLS 1.3. BVC needs TLS 1.3; update the reverse proxy in front of it.",
            "certificate_untrusted" to "The certificate for $host is not trusted. Use a certificate from a public CA (tls.acme) or play mode (tls.play).",
            "certificate_name_mismatch" to "The certificate for $host does not include that name. Set bvc-server to a name on the certificate.",
            "certificate_expired" to "The certificate for $host has expired.",
            "certificate_invalid" to "The certificate for $host is not valid for that name."
        )

        for ((kind, message) in expected) {
            assertEquals(message, reporter.message(FakeTransport.failure(kind).report))
        }
    }

    @Test
    fun `a repeated failure is logged once`() {
        fail("certificate_untrusted")
        fail("certificate_untrusted")
        fail("certificate_untrusted")

        assertEquals(1, logged.size)
    }

    @Test
    fun `a failure after a success is logged again`() {
        fail("tls13_unsupported")
        reporter.success()
        fail("tls13_unsupported")

        assertEquals(2, logged.size)
    }

    @Test
    fun `a connection failure is not reported here`() {
        fail("connect")
        fail("timeout")
        fail("resolve")

        assertEquals(0, logged.size)
    }
}
