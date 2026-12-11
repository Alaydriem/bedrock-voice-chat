package com.alaydriem.bedrockvoicechat.chat

import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport
import com.alaydriem.bedrockvoicechat.network.TlsFailureReporter
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.util.Collections
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.atomic.AtomicInteger

class ChatChannelSocketTest {

    /** A socket whose drains come from a queue; an empty queue reads as open with no frames. */
    private class FakeSocket(private val opened: AtomicInteger) : ChatSocket {
        val sent: MutableList<String> = Collections.synchronizedList(mutableListOf())
        val drains = ConcurrentLinkedQueue<ChatSocketDrain>()

        @Volatile
        var closed = false

        override fun send(text: String): Boolean {
            if (closed) return false
            sent += text
            return true
        }

        override fun drain(): ChatSocketDrain = drains.poll() ?: ChatSocketDrain(emptyList(), "open")

        override fun close() {
            if (!closed) {
                closed = true
                opened.decrementAndGet()
            }
        }
    }

    /** Hands out fresh sockets, or the failure it was given, and tracks how many are open. */
    private class FakeDialer(private val failure: ModClientErrorReport? = null) : ChatSocketDialer {
        val sockets: MutableList<FakeSocket> = Collections.synchronizedList(mutableListOf())
        val dials = AtomicInteger()
        val open = AtomicInteger()

        @Volatile
        var mostOpenAtOnce = 0

        override fun open(): ChatSocketDialResult {
            dials.incrementAndGet()
            if (failure != null) {
                return ChatSocketDialResult.Failed(failure)
            }
            val socket = FakeSocket(open)
            mostOpenAtOnce = maxOf(mostOpenAtOnce, open.incrementAndGet())
            sockets += socket
            return ChatSocketDialResult.Opened(socket)
        }
    }

    private val errors: MutableList<String> = Collections.synchronizedList(mutableListOf())
    private val said: MutableList<Pair<String, String>> = Collections.synchronizedList(mutableListOf())

    private fun channel(dialer: ChatSocketDialer) = ChatChannel(
        dialer = dialer,
        reporter = TlsFailureReporter { errors += it },
        worldUuid = "w1",
        worldName = "Survival",
        worlds = listOf("w1"),
        onSay = { author, text -> said += author to text }
    )

    private fun waitFor(timeoutMs: Long = 10_000, condition: () -> Boolean) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!condition() && System.currentTimeMillis() < deadline) {
            Thread.sleep(20)
        }
    }

    @Test
    fun `hello is the first frame on a new socket`() {
        val dialer = FakeDialer()
        val channel = channel(dialer)

        channel.start()
        waitFor { dialer.sockets.isNotEmpty() && dialer.sockets[0].sent.isNotEmpty() }
        channel.stop()

        assertTrue(dialer.sockets[0].sent.first().contains("\"t\":\"hello\""))
    }

    @Test
    fun `a say frame from the socket reaches the listener`() {
        val dialer = FakeDialer()
        val channel = channel(dialer)

        channel.start()
        waitFor { dialer.sockets.isNotEmpty() }
        dialer.sockets[0].drains += ChatSocketDrain(listOf("""{"t":"say","author":"Alaydriem","text":"hi"}"""), "open")
        waitFor { said.isNotEmpty() }
        channel.stop()

        assertEquals(listOf("Alaydriem" to "hi"), said.toList())
    }

    // The server dropped the socket. The channel redials once with its backoff and never
    // holds the old and the new socket at the same time.
    @Test
    fun `a closed socket is replaced by exactly one new socket`() {
        val dialer = FakeDialer()
        val channel = channel(dialer)

        channel.start()
        waitFor { dialer.sockets.isNotEmpty() }
        dialer.sockets[0].drains += ChatSocketDrain(emptyList(), "closed")
        dialer.sockets[0].drains += ChatSocketDrain(emptyList(), "closed")
        waitFor { dialer.dials.get() >= 2 }
        Thread.sleep(500)
        channel.stop()

        assertEquals(2, dialer.dials.get())
        assertTrue(dialer.sockets[0].closed)
        assertEquals(1, dialer.mostOpenAtOnce)
    }

    @Test
    fun `a TLS failure on every dial is reported once`() {
        val report = ModClientErrorReport("certificate_untrusted", "abc.play.bedrockvc.stream", 28280, "not trusted")
        val dialer = FakeDialer(failure = report)
        val channel = channel(dialer)

        channel.start()
        waitFor { dialer.dials.get() >= 2 }
        channel.stop()

        assertTrue(dialer.dials.get() >= 2)
        assertEquals(1, errors.size)
    }

    @Test
    fun `stopping closes the socket`() {
        val dialer = FakeDialer()
        val channel = channel(dialer)

        channel.start()
        waitFor { dialer.sockets.isNotEmpty() }
        channel.stop()

        assertTrue(dialer.sockets[0].closed)
    }
}
