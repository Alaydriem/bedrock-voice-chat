package com.alaydriem.bedrockvoicechat.network

import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

class NativeClientGuardTest {

    // A shutdown while a request is still blocked in the native library must not free the
    // client under it.
    @Test
    fun `close waits for a call in flight before destroying`() {
        val destroyed = AtomicBoolean(false)
        val sawDestroyedDuringUse = AtomicBoolean(false)
        val guard = NativeClientGuard("client") { destroyed.set(true) }
        val inUse = CountDownLatch(1)
        val release = CountDownLatch(1)

        val caller = Thread {
            guard.use {
                inUse.countDown()
                release.await(5, TimeUnit.SECONDS)
                sawDestroyedDuringUse.set(destroyed.get())
            }
        }.apply { start() }
        inUse.await(5, TimeUnit.SECONDS)

        val closer = Thread { guard.close() }.apply { start() }
        closer.join(200)
        val destroyedBeforeRelease = destroyed.get()
        release.countDown()
        caller.join(5_000)
        closer.join(5_000)

        assertFalse(destroyedBeforeRelease)
        assertFalse(sawDestroyedDuringUse.get())
        assertTrue(destroyed.get())
    }

    @Test
    fun `no call runs after close`() {
        val guard = NativeClientGuard("client") {}
        guard.close()

        assertNull(guard.use { "ran" })
    }

    @Test
    fun `the handle is destroyed once however often close is called`() {
        val destroys = AtomicInteger()
        val guard = NativeClientGuard("client") { destroys.incrementAndGet() }

        guard.close()
        guard.close()

        assertEquals(1, destroys.get())
    }
}
