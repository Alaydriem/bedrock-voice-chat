package com.alaydriem.bedrockvoicechat.network

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class ExternalStartupCheckTest {
    private val errors = mutableListOf<String>()
    private val warnings = mutableListOf<String>()
    private val reporter = TlsFailureReporter { errors += it }

    private fun check(result: TransportResult): FakeTransport {
        val transport = FakeTransport(result)
        ExternalStartupCheck(transport, reporter) { warnings += it }.run()
        return transport
    }

    @Test
    fun `it asks the server for its config`() {
        val transport = check(TransportResult.Response(200, "{}"))

        assertEquals(listOf(FakeTransport.Sent("GET", "/api/config", null)), transport.sent)
    }

    @Test
    fun `a TLS failure logs the error that names the fix`() {
        check(FakeTransport.failure("certificate_expired"))

        assertEquals(listOf("The certificate for abc.play.bedrockvc.stream has expired."), errors)
        assertTrue(warnings.isEmpty())
    }

    @Test
    fun `a server that is down gives one warning and no error`() {
        check(FakeTransport.failure("connect"))

        assertEquals(1, warnings.size)
        assertTrue(warnings[0].startsWith("Cannot reach the BVC server at abc.play.bedrockvc.stream:28280 yet"))
        assertTrue(errors.isEmpty())
    }

    @Test
    fun `a reachable server logs nothing`() {
        check(TransportResult.Response(200, "{}"))

        assertTrue(errors.isEmpty())
        assertTrue(warnings.isEmpty())
    }
}
