package com.alaydriem.bedrockvoicechat.svc

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class PeerlinkWaitTest {

    private class Script(answers: List<PeerlinkAnswer>) : PeerlinkSource {
        private val remaining = ArrayDeque(answers)
        var asks = 0
            private set

        override fun ask(): PeerlinkAnswer {
            asks++
            return remaining.removeFirstOrNull() ?: PeerlinkAnswer.Pending
        }
    }

    private val sleeps = mutableListOf<Long>()
    private val infos = mutableListOf<String>()
    private val warns = mutableListOf<String>()

    private fun wait(source: PeerlinkSource, sleep: (Long) -> Unit = { sleeps.add(it) }) =
        PeerlinkWait(source, sleep, { infos.add(it) }, { warns.add(it) })

    // A first boot that has to obtain a certificate takes far longer than the fifteen
    // seconds the bridge used to allow.
    @Test
    fun `waits past fifteen asks`() {
        val source = Script(List(20) { PeerlinkAnswer.Pending } + PeerlinkAnswer.Ready("x"))

        assertEquals("x", wait(source).await())
        assertEquals(List(20) { 1000L }, sleeps)
        assertEquals(listOf("Simple Voice Chat bridge is waiting for Bedrock Voice Chat to start"), infos)
    }

    @Test
    fun `unavailable warns once and stops`() {
        val source = Script(listOf(PeerlinkAnswer.Unavailable("r")))

        assertNull(wait(source).await())
        assertEquals(listOf("r"), warns)
        assertEquals(1, source.asks)
    }

    @Test
    fun `interrupt while waiting returns null`() {
        val source = Script(listOf(PeerlinkAnswer.Pending))
        try {
            val result = wait(source) { throw InterruptedException() }.await()

            assertNull(result)
            assertTrue(Thread.currentThread().isInterrupted)
        } finally {
            Thread.interrupted()
        }
    }
}
