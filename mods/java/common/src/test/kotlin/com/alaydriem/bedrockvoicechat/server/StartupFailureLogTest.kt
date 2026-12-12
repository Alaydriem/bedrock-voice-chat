package com.alaydriem.bedrockvoicechat.server

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class StartupFailureLogTest {

    private val separator = "=".repeat(62)

    @Test
    fun `wraps every line of the report`() {
        val lines = StartupFailureLog.lines("Bedrock Voice Chat did not start.\nProblem: x\nFix:     y")

        assertEquals(
            listOf(
                separator,
                "Bedrock Voice Chat did not start.",
                "Problem: x",
                "Fix:     y",
                "Voice chat and the Simple Voice Chat bridge are off until this is fixed.",
                separator,
            ),
            lines
        )
    }

    // The native side may have nothing to say, and the operator still has to learn the
    // server is down rather than see an empty block.
    @Test
    fun `null or blank error still says it did not start`() {
        for (error in listOf(null, "  ")) {
            assertTrue(
                StartupFailureLog.lines(error)
                    .contains("Bedrock Voice Chat did not start, and gave no reason."),
                "for input <$error>"
            )
        }
    }
}
