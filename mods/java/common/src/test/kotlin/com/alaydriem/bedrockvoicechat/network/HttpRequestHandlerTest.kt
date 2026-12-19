package com.alaydriem.bedrockvoicechat.network

import com.alaydriem.bedrockvoicechat.control.ControlOutcome
import com.alaydriem.bedrockvoicechat.dto.Payload
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class HttpRequestHandlerTest {
    private val errors = mutableListOf<String>()
    private val reporter = TlsFailureReporter { errors += it }

    // Runs async work on the calling thread, so a test sees its effect at once.
    private fun handler(transport: FakeTransport) = HttpRequestHandler(transport, reporter, { it.run() })

    @Test
    fun `live clients are read from a successful answer`() {
        val transport = FakeTransport(TransportResult.Response(200, """["Steve","Alex"]"""))

        assertEquals(listOf("Steve", "Alex"), handler(transport).liveClients())
        assertEquals("/api/clients/live", transport.sent[0].path)
    }

    @Test
    fun `live clients are null when the server cannot be asked`() {
        val transport = FakeTransport(FakeTransport.failure("connect"))

        assertNull(handler(transport).liveClients())
    }

    @Test
    fun `live clients are null on an error status`() {
        val transport = FakeTransport(TransportResult.Response(500, "oops"))

        assertNull(handler(transport).liveClients())
    }

    @Test
    fun `the peer link is read from the config`() {
        val transport = FakeTransport(TransportResult.Response(200, """{"peer_link":"bvcpeer123"}"""))

        assertEquals("bvcpeer123", handler(transport).serverPeerLink())
    }

    @Test
    fun `a protected join maps 202 and 409 to their outcomes`() {
        val transport = FakeTransport(
            TransportResult.Response(202, ""),
            TransportResult.Response(409, "")
        )
        val handler = handler(transport)

        val forwarded = handler.controlBlocking("{}")
        val noSession = handler.controlBlocking("{}")

        assertTrue(forwarded.ok)
        assertEquals(ControlOutcome.FORWARDED, forwarded.outcome)
        assertFalse(noSession.ok)
        assertEquals(ControlOutcome.NO_SESSION, noSession.outcome)
    }

    @Test
    fun `a created group's share code is returned`() {
        val transport = FakeTransport(TransportResult.Response(200, "\"ABC123\""))

        val result = handler(transport).controlBlocking("{}")

        assertTrue(result.ok)
        assertEquals("ABC123", result.groupCode)
    }

    // A server whose certificate is not trusted fails every position post. The operator is
    // told once, not on every tick.
    @Test
    fun `repeated TLS failures on position posts are reported once`() {
        val transport = FakeTransport(
            FakeTransport.failure("certificate_untrusted"),
            FakeTransport.failure("certificate_untrusted"),
            FakeTransport.failure("certificate_untrusted")
        )
        val handler = handler(transport)

        repeat(3) { handler.sendAsync(Payload("minecraft", emptyList())) }

        assertEquals(3, transport.sent.size)
        assertEquals("/api/position", transport.sent[0].path)
        assertEquals(1, errors.size)
    }

    /** Holds submitted work until the test runs it, standing in for busy request threads. */
    private class DeferredExecutor : java.util.concurrent.Executor {
        val pending = ArrayDeque<Runnable>()
        override fun execute(command: Runnable) {
            pending.addLast(command)
        }
        fun runAll() {
            while (pending.isNotEmpty()) pending.removeFirst().run()
        }
    }

    private fun payload(name: String) = Payload("minecraft", emptyList()).copy(game = name)

    // While the server is slow, ticks keep arriving. Only the newest position is worth
    // sending; older ones would reach the server late and oldest first.
    @Test
    fun `positions that pile up while a post is pending collapse to the newest`() {
        val transport = FakeTransport()
        val executor = DeferredExecutor()
        val handler = HttpRequestHandler(transport, reporter, executor)

        repeat(5) { handler.sendAsync(payload("tick-$it")) }
        assertEquals(1, executor.pending.size)
        executor.runAll()

        assertEquals(1, transport.sent.size)
        assertTrue(transport.sent[0].body!!.contains("tick-4"))
    }

    // An outage ends; the next post carries the position of now, not of the first failure.
    @Test
    fun `positions resume with the newest payload after failures`() {
        val transport = FakeTransport(
            FakeTransport.failure("timeout"),
            FakeTransport.failure("timeout"),
            TransportResult.Response(200, "")
        )
        val executor = DeferredExecutor()
        val handler = HttpRequestHandler(transport, reporter, executor)

        handler.sendAsync(payload("first"))
        executor.runAll()
        handler.sendAsync(payload("second"))
        executor.runAll()
        repeat(3) { handler.sendAsync(payload("late-$it")) }
        executor.runAll()

        assertEquals(3, transport.sent.size)
        assertTrue(transport.sent[2].body!!.contains("late-2"))
    }

    // The server came back between two failures, so the second is news again.
    @Test
    fun `a TLS failure after a successful request is reported again`() {
        val transport = FakeTransport(
            FakeTransport.failure("tls13_unsupported"),
            TransportResult.Response(200, ""),
            FakeTransport.failure("tls13_unsupported")
        )
        val handler = handler(transport)

        repeat(3) { handler.sendAsync(Payload("minecraft", emptyList())) }

        assertEquals(2, errors.size)
    }
}
