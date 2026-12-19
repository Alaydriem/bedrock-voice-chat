package com.alaydriem.bedrockvoicechat.network

import com.alaydriem.bedrockvoicechat.control.ControlOutcome
import com.alaydriem.bedrockvoicechat.control.ControlSendResult
import com.alaydriem.bedrockvoicechat.control.GroupLinkClient
import com.alaydriem.bedrockvoicechat.dto.Payload
import com.google.gson.Gson
import com.google.gson.JsonObject
import org.slf4j.LoggerFactory
import java.util.concurrent.Executor
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * The mod's requests to the BVC server in external mode.
 *
 * Requests go through [transport]; the `*Async` methods run it on [executor] and the others
 * block their caller, which is never the server thread. A TLS failure goes to [reporter],
 * which tells the operator once; every successful answer clears it.
 */
class HttpRequestHandler(
    private val transport: BvcHttpTransport,
    private val reporter: TlsFailureReporter,
    private val executor: Executor,
    val health: LinkHealth = LinkHealth()
) {
    companion object {
        private val GSON = Gson()
        private val LOGGER = LoggerFactory.getLogger("Bedrock Voice Chat")
        private const val JSON = "application/json"
    }

    private val latestPosition = AtomicReference<String?>(null)
    private val positionInFlight = AtomicBoolean(false)

    private fun exchange(
        method: String,
        path: String,
        body: String? = null,
        accept: String? = null,
        contentType: String? = null
    ): TransportResult {
        val result = transport.send(method, path, body, accept, contentType)
        when (result) {
            is TransportResult.Response -> {
                reporter.success()
                health.recordOk()
            }
            is TransportResult.Failure -> {
                if (result.report.isTls) reporter.failure(result.report)
                health.recordError(result.report.message)
            }
        }
        return result
    }

    private fun postJson(path: String, body: String): TransportResult =
        exchange("POST", path, body, JSON, JSON)

    private fun async(work: () -> Unit) = executor.execute(work)

    /**
     * Sends the newest positions. Only the latest payload is kept and at most one post is in
     * flight: a server that is slow or down must not build a queue of positions that arrive
     * minutes late, oldest first, ahead of every other request.
     */
    fun sendAsync(payload: Payload) {
        latestPosition.set(GSON.toJson(payload))
        drainPositions()
    }

    private fun drainPositions() {
        if (!positionInFlight.compareAndSet(false, true)) return
        async {
            try {
                while (true) {
                    val body = latestPosition.getAndSet(null) ?: break
                    postPosition(body)
                }
            } finally {
                positionInFlight.set(false)
            }
            // A payload set after the loop saw none but before the flag cleared would wait for
            // the next tick; picking it up here keeps it from waiting.
            if (latestPosition.get() != null) drainPositions()
        }
    }

    private fun postPosition(body: String) {
        when (val result = postJson("/api/position", body)) {
            is TransportResult.Response -> if (result.isSuccess) {
                LOGGER.debug("BVC server responded: {}", result.status)
            } else {
                LOGGER.warn("BVC server returned error: {} - {}", result.status, result.body)
            }
            is TransportResult.Failure -> if (!result.report.isTls) {
                LOGGER.error("Failed to send to BVC server: {}", result.report.message)
            }
        }
    }

    fun audioPlayAsync(playJson: String, callback: (String?) -> Unit) {
        async {
            when (val result = postJson("/api/audio/event", playJson)) {
                is TransportResult.Response -> if (result.isSuccess) {
                    callback(result.body)
                } else {
                    LOGGER.warn("BVC server returned error: {} - {}", result.status, result.body)
                    callback(null)
                }
                is TransportResult.Failure -> {
                    if (!result.report.isTls) {
                        LOGGER.error("Failed to start audio playback: {}", result.report.message)
                    }
                    callback(null)
                }
            }
        }
    }

    /**
     * The identities holding a live voice connection to the BVC server.
     *
     * Null distinguishes "could not ask" from an empty list. They are not the same:
     * an empty list means suppress nobody, and a failed request means we do not know
     * — and a caller that conflated them would silently stop suppressing whenever
     * the server was briefly unreachable.
     */
    fun liveClients(): List<String>? {
        val body = getBody("/api/clients/live") ?: return null
        return try {
            GSON.fromJson(body, Array<String>::class.java).toList()
        } catch (e: Exception) {
            LOGGER.debug("Failed to read live clients: {}", e.toString())
            null
        }
    }

    /**
     * This server's peer link, or null when it does not peer.
     *
     * `/api/config` is unauthenticated, so this works before the mod has an access token
     * and on a server that has never seen this mod.
     */
    fun serverPeerLink(): String? {
        val body = getBody("/api/config") ?: return null
        return try {
            val json = GSON.fromJson(body, JsonObject::class.java)
            json.get("peer_link")?.takeIf { !it.isJsonNull }?.asString
        } catch (e: Exception) {
            LOGGER.debug("Failed to read the server config: {}", e.toString())
            null
        }
    }

    /**
     * POSTs a host capability report. Fire and forget, and never retried: a host that cannot
     * deliver a measurement should not spend anything trying.
     */
    fun hostCapabilityAsync(reportJson: String) {
        async {
            val result = postJson("/api/telemetry/host-capability", reportJson)
            if (result is TransportResult.Response && !result.isSuccess) {
                LOGGER.debug("BVC server returned {} on host capability report", result.status)
            }
        }
    }

    /**
     * POSTs a group link action and waits for the answer. groupCode carries the new channel id
     * after a CreateLinked. Called from the bridge's link thread, never the server thread.
     */
    fun groupLinkAction(actionJson: String): ControlSendResult =
        when (val result = postJson("/api/group-link", actionJson)) {
            is TransportResult.Response -> if (result.isSuccess) {
                ControlSendResult(true, GroupLinkClient.parseCreatedId(result.body))
            } else {
                LOGGER.warn("BVC server refused a group link action: {}", result.status)
                ControlSendResult(false)
            }
            is TransportResult.Failure -> {
                LOGGER.warn("Failed to send a group link action: {}", result.report.message)
                ControlSendResult(false)
            }
        }

    /** The JSON `GroupLinkDrain` after [after], or null when the server cannot be read. */
    fun groupLinkEvents(after: Long): String? = getBody("/api/group-link/events?after=$after")

    /** The JSON array of non-protected channels, or null when the server cannot be read. */
    fun groupLinkChannels(): String? = getBody("/api/group-link/channels")

    private fun getBody(path: String): String? =
        when (val result = exchange("GET", path, accept = JSON)) {
            is TransportResult.Response -> if (result.isSuccess) {
                result.body
            } else {
                LOGGER.debug("BVC server returned {} for {}", result.status, path)
                null
            }
            is TransportResult.Failure -> {
                LOGGER.debug("Failed to read {}: {}", path, result.report.message)
                null
            }
        }

    /**
     * POSTs a ClientAction; [onResult] (optional) receives the outcome and — for a
     * successful CreateGroup — the new group's share code, invoked from [executor].
     */
    fun controlAsync(clientActionJson: String, onResult: ((ControlSendResult) -> Unit)? = null) {
        async {
            val outcome = control(clientActionJson)
            onResult?.invoke(outcome)
        }
    }

    /**
     * POSTs a ClientAction and waits for the answer. For a caller that needs its actions applied
     * in the order it sent them, which [controlAsync] does not promise. Never the server thread.
     */
    fun controlBlocking(clientActionJson: String): ControlSendResult = control(clientActionJson)

    private fun control(clientActionJson: String): ControlSendResult =
        when (val result = postJson("/api/control", clientActionJson)) {
            is TransportResult.Response -> {
                // A protected join: 202 handed to the player's BVC app, 409 no app session.
                val outcome = ControlOutcome.fromHttpStatus(result.status)
                if (outcome != null) {
                    ControlSendResult(outcome == ControlOutcome.FORWARDED, outcome = outcome)
                } else if (result.isSuccess) {
                    ControlSendResult(true, parseGroupCode(result.body))
                } else {
                    LOGGER.warn("BVC server returned error on control: {} - {}", result.status, result.body)
                    ControlSendResult(false)
                }
            }
            is TransportResult.Failure -> {
                LOGGER.warn("Failed to send control action: {}", result.report.message)
                ControlSendResult(false)
            }
        }

    // The control route replies with the new group's share code (a bare JSON
    // string) for CreateGroup and `null` for everything else.
    private fun parseGroupCode(body: String): String? = try {
        val element = com.google.gson.JsonParser.parseString(body)
        if (element.isJsonPrimitive && element.asJsonPrimitive.isString) element.asString else null
    } catch (_: Exception) {
        null
    }

    fun audioStopAsync(eventId: String) {
        async {
            val result = exchange("DELETE", "/api/audio/event/$eventId")
            when (result) {
                is TransportResult.Response -> if (!result.isSuccess) {
                    LOGGER.warn("BVC server returned error stopping audio: {} - {}", result.status, result.body)
                }
                is TransportResult.Failure -> if (!result.report.isTls) {
                    LOGGER.error("Failed to stop audio playback: {}", result.report.message)
                }
            }
        }
    }
}
