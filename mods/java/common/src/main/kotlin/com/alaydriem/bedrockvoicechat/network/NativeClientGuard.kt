package com.alaydriem.bedrockvoicechat.network

import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write

/**
 * Keeps a native handle alive while it is in use.
 *
 * Every [use] holds the read lock, and [close] takes the write lock, so [destroy] runs only
 * after every call in flight has returned, and no call starts after it.
 */
class NativeClientGuard<H : Any>(
    private val handle: H,
    private val destroy: (H) -> Unit
) {
    private val lock = ReentrantReadWriteLock()

    // Read and written only under [lock].
    private var closed = false

    /** Runs [block] with the handle. Null when the handle is already closed. */
    fun <T> use(block: (H) -> T): T? = lock.read {
        if (closed) null else block(handle)
    }

    /** Waits for every call in flight, then destroys the handle once. */
    fun close() {
        lock.write {
            if (closed) return
            closed = true
            destroy(handle)
        }
    }
}
