package com.alaydriem.bedrockvoicechat.update

import com.alaydriem.bedrockvoicechat.native.BvcNative
import org.slf4j.LoggerFactory
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit

/**
 * Checks once a day for a newer BVC release, logs a warning when there is one, and keeps the
 * answer for operator logins and `/bvc status`.
 *
 * [check] blocks on the network, so it runs only on this class's own thread. [external] is
 * whether players connect to a BVC server outside this one, which then needs the update too.
 */
class UpdateMonitor(
    private val external: Boolean,
    private val warn: (String) -> Unit,
    private val check: () -> UpdateStatus? = { UpdateStatus.parse(BvcNative.updateCheck()) },
) : AutoCloseable {
    private var executor: ScheduledExecutorService? = null

    /** The update last found, or null while this version is the newest one known. */
    @Volatile
    var available: UpdateStatus? = null
        private set

    /** The line an operator sees on joining while an update is available, or null. */
    val notice: String?
        get() = available?.let(::text)

    @Synchronized
    fun start() {
        if (executor != null) return
        executor = Executors.newSingleThreadScheduledExecutor { runnable ->
            Thread(runnable, "bvc-update-check").apply { isDaemon = true }
        }.also { it.scheduleWithFixedDelay(::tick, 0, INTERVAL_HOURS, TimeUnit.HOURS) }
    }

    /** One check. A failed one keeps the last answer. */
    fun tick() {
        // Anything thrown out of this method would end the schedule. A native library that cannot
        // load throws a LinkageError, which is not an Exception.
        try {
            val status = check() ?: return
            available = status.takeIf { it.latest != null }
            notice?.let(warn)
        } catch (e: Exception) {
            logger.debug("Update check failed: {}", e.message)
        } catch (e: LinkageError) {
            logger.debug("Update check failed: {}", e.message)
        }
    }

    /** Stops the schedule without waiting for a check that is running. */
    @Synchronized
    override fun close() {
        executor?.shutdownNow()
        executor = null
    }

    private fun text(status: UpdateStatus): String =
        if (external) {
            "Bedrock Voice Chat ${status.latest} is available (this mod is ${status.current}). " +
                "Bedrock players may not be able to connect until you update the mod and your BVC server."
        } else {
            "Bedrock Voice Chat ${status.latest} is available (you have ${status.current}). " +
                "Bedrock players may not be able to connect until you update."
        }

    companion object {
        private const val INTERVAL_HOURS = 24L
        private val logger = LoggerFactory.getLogger("BVC Update")
    }
}
