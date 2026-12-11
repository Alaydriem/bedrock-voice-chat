package com.alaydriem.bedrockvoicechat.native

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test

class BvcNativeClientTest {

    @Test
    fun `a report from the native library is read with its kind host and port`() {
        val report = BvcNative.parseErrorReport(
            """{"kind":"certificate_untrusted","host":"abc.play.bedrockvc.stream","port":28280,"message":"not trusted"}"""
        )

        assertEquals("certificate_untrusted", report?.kind)
        assertEquals("abc.play.bedrockvc.stream", report?.host)
        assertEquals(28280, report?.port)
        assertTrue(report!!.isTls)
    }

    @Test
    fun `a connect failure is not a TLS failure`() {
        val report = BvcNative.parseErrorReport(
            """{"kind":"connect","host":"h","port":null,"message":"refused"}"""
        )

        assertFalse(report!!.isTls)
        assertNull(report.port)
    }

    @Test
    fun `plain error text from an older call is not a report`() {
        assertNull(BvcNative.parseErrorReport("handle is null"))
        assertNull(BvcNative.parseErrorReport(""))
        assertNull(BvcNative.parseErrorReport(null))
        assertNull(BvcNative.parseErrorReport("""{"message":"no kind"}"""))
    }
}
