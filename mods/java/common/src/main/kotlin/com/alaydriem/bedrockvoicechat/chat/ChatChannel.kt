package com.alaydriem.bedrockvoicechat.chat

import com.alaydriem.bedrockvoicechat.network.TlsFailureReporter
import com.google.gson.Gson
import com.google.gson.JsonSyntaxException
import org.slf4j.LoggerFactory
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.random.Random

/**
 * The mod's chat channel to the BVC server — one socket, both directions.
 *
 * Text frames of JSON tagged on `t`, matching `common::structs::chat::ChatFrame`. `hello` is
 * always first and names the world; nothing after it carries one.
 *
 * The socket comes from [dialer], and frames it receives are collected by draining it every
 * [DRAIN_INTERVAL_MS]. [send] replaces the socket as the destination of outgoing frames when
 * given, so the framing can be exercised without one.
 */
class ChatChannel(
    private val dialer: ChatSocketDialer,
    private val reporter: TlsFailureReporter,
    private val worldUuid: String,
    private val worldName: String,
    /**
     * Every world id this chat room spans.
     *
     * Paper and Fabric mint one per dimension while chat is server-wide, so a room is several
     * ids. Empty means the room is exactly [worldUuid].
     */
    private val worlds: List<String> = emptyList(),
    private val onSay: (String, String) -> Unit,
    private val send: ((String) -> Unit)? = null
) : ChatTransport {
    companion object {
        private val LOGGER = LoggerFactory.getLogger("BVC Chat")
        private val GSON = Gson()
        private const val BACKOFF_MIN_MS = 2_000L
        private const val BACKOFF_MAX_MS = 60_000L
        const val DRAIN_INTERVAL_MS = 50L
    }

    private data class Frame(val t: String?, val author: String?, val text: String?)

    // Dials run here too: a dial blocks until the socket is open or has failed.
    private val retries: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor { r ->
        Thread(r, "bvc-chat-retry").apply { isDaemon = true }
    }

    private val drainer: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor { r ->
        Thread(r, "bvc-chat-drain").apply { isDaemon = true }
    }

    @Volatile
    private var socket: ChatSocket? = null

    @Volatile
    private var backoff = BACKOFF_MIN_MS

    @Volatile
    private var stopped = false

    /** Held from the dial until it settles, so nothing dials alongside one already in flight. */
    private val connecting = AtomicBoolean(false)

    /** Held while a redial is scheduled, so several deaths ask for one reconnection. */
    private val retryPending = AtomicBoolean(false)

    private val draining = AtomicBoolean(false)

    /** Sends `hello`. Called once the socket is open. */
    fun onOpen() {
        backoff = BACKOFF_MIN_MS
        deliver(
            GSON.toJson(
                mapOf(
                    "t" to "hello",
                    "world" to worldUuid,
                    "world_name" to worldName,
                    "game" to "minecraft",
                    "worlds" to worlds
                )
            )
        )
    }

    /**
     * Reports a line a player typed in game.
     *
     * Nothing is queued while the socket is down. Replaying a gap drops stale lines into a
     * conversation that has moved on, and no message is ever persisted.
     */
    override fun report(author: String, text: String) {
        deliver(GSON.toJson(mapOf("t" to "chat", "author" to author, "text" to text)))
    }

    override fun event(text: String) {
        deliver(GSON.toJson(mapOf("t" to "event", "text" to text)))
    }

    private fun deliver(body: String) {
        val seam = send
        if (seam != null) {
            seam(body)
            return
        }
        socket?.send(body)
    }

    /** Handles a frame from the server. Only `say` is meaningful in this direction. */
    fun receive(body: String) {
        val frame = try {
            GSON.fromJson(body, Frame::class.java)
        } catch (e: JsonSyntaxException) {
            LOGGER.warn("chat channel received an undecodable frame")
            return
        } ?: return

        if (frame.t != "say" || frame.author == null || frame.text == null) {
            return
        }
        onSay(frame.author, frame.text)
    }

    override fun start() = connect()

    override fun stop() = close()

    fun connect() {
        if (stopped) return
        // One dial at a time. Overlapping dials each produce a socket, and every socket a mod
        // holds is one the server registers and then has to displace.
        if (!connecting.compareAndSet(false, true)) return
        try {
            retries.execute { dial() }
        } catch (e: RejectedExecutionException) {
            connecting.set(false)
        }
    }

    private fun dial() {
        val result = dialer.open()
        connecting.set(false)
        when (result) {
            is ChatSocketDialResult.Failed -> {
                fail(result.report.isTls, result.report.message) { reporter.failure(result.report) }
                scheduleRetry()
            }
            is ChatSocketDialResult.Opened -> {
                if (stopped) {
                    result.socket.close()
                    return
                }
                // Anything still open here is no longer the channel, and leaving it open
                // leaves it registered on the server.
                val previous = socket
                socket = result.socket
                previous?.close()
                reporter.success()
                onOpen()
                startDraining()
                LOGGER.info("chat channel connected")
            }
        }
    }

    private fun startDraining() {
        if (!draining.compareAndSet(false, true)) return
        try {
            drainer.scheduleWithFixedDelay({ drainOnce() }, DRAIN_INTERVAL_MS, DRAIN_INTERVAL_MS, TimeUnit.MILLISECONDS)
        } catch (e: RejectedExecutionException) {
            draining.set(false)
        }
    }

    /** Collects what the socket received, and replaces it once it has died. */
    fun drainOnce() {
        val current = socket ?: return
        val drain = current.drain()
        drain.frames.forEach(::receive)
        if (drain.isOpen) return

        // Only the live socket's death is acted on; a displaced one dies on its own schedule.
        if (socket !== current) return
        socket = null
        current.close()
        val error = drain.error
        if (error != null) {
            fail(error.isTls, error.message) { reporter.failure(error) }
        } else {
            LOGGER.warn("chat channel closed")
        }
        scheduleRetry()
    }

    private inline fun fail(isTls: Boolean, message: String, reportTls: () -> Unit) {
        if (isTls) {
            reportTls()
        } else {
            LOGGER.warn("chat channel connect failed: $message")
        }
    }

    fun close() {
        stopped = true
        socket?.close()
        socket = null
        retries.shutdownNow()
        drainer.shutdownNow()
    }

    /**
     * Arranges one redial.
     *
     * At most one is ever outstanding. A socket death can be observed more than once, and
     * honouring every observation builds a socket per observation.
     */
    private fun scheduleRetry() {
        if (stopped) return
        if (!retryPending.compareAndSet(false, true)) return

        // Jitter is load-bearing: without it a BVC server restart has every world's mod redial
        // in lockstep, and they all fail together again.
        val jitter = Random.nextLong(BACKOFF_MIN_MS)
        val delay = minOf(backoff, BACKOFF_MAX_MS) + jitter
        backoff = minOf(backoff * 2, BACKOFF_MAX_MS)
        try {
            retries.schedule({
                retryPending.set(false)
                connect()
            }, delay, TimeUnit.MILLISECONDS)
        } catch (e: RejectedExecutionException) {
            LOGGER.debug("chat channel retry not scheduled, the channel is shutting down: ${e.message}")
            retryPending.set(false)
        }
    }
}
