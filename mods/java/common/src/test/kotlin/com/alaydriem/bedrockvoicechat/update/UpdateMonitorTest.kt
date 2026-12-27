package com.alaydriem.bedrockvoicechat.update

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

class UpdateMonitorTest {

    private val update = UpdateStatus("1.0.0-beta.37", "1.0.0-beta.38")
    private val logged = mutableListOf<String>()

    private fun monitor(vararg answers: UpdateStatus?, external: Boolean = false): UpdateMonitor {
        val script = ArrayDeque(answers.toList())
        return UpdateMonitor(external, { logged += it }) { script.removeFirst() }
    }

    @Test
    fun `an update is logged on every check and kept for logins`() {
        val expected = "Bedrock Voice Chat 1.0.0-beta.38 is available (you have 1.0.0-beta.37). " +
            "Bedrock players may not be able to connect until you update."
        val monitor = monitor(update, update)

        monitor.tick()
        monitor.tick()

        assertEquals(listOf(expected, expected), logged)
        assertEquals(expected, monitor.notice)
    }

    @Test
    fun `external mode names the mod and the server`() {
        val monitor = monitor(update, external = true)

        monitor.tick()

        assertEquals(
            "Bedrock Voice Chat 1.0.0-beta.38 is available (this mod is 1.0.0-beta.37). " +
                "Bedrock players may not be able to connect until you update the mod and your BVC server.",
            monitor.notice
        )
    }

    @Test
    fun `a failed check keeps the last notice`() {
        val monitor = monitor(update, null)

        monitor.tick()
        monitor.tick()

        assertNotNull(monitor.notice)
        assertEquals(1, logged.size, logged.toString())
    }

    @Test
    fun `an up to date answer clears the notice`() {
        val monitor = monitor(update, UpdateStatus("1.0.0-beta.38", null))

        monitor.tick()
        monitor.tick()

        assertNull(monitor.notice)
        assertNull(monitor.available)
    }

    @Test
    fun `a check that throws does not escape tick`() {
        for (failure in listOf(IllegalStateException("no provider"), NoClassDefFoundError("no library"))) {
            val monitor = UpdateMonitor(false, { logged += it }) { throw failure }

            monitor.tick()

            assertNull(monitor.notice)
        }
    }
}
