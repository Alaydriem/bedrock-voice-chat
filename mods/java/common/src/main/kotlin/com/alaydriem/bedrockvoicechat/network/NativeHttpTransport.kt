package com.alaydriem.bedrockvoicechat.network

import com.alaydriem.bedrockvoicechat.native.BvcNative
import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport
import com.google.gson.Gson
import com.google.gson.JsonObject
import com.google.gson.JsonSyntaxException
import com.sun.jna.Pointer

/**
 * [BvcHttpTransport] over the native library's client, so the mod trusts exactly what the
 * BVC apps trust (play names included) and finds the port the way they do.
 *
 * Owns the native client handle through a [NativeClientGuard], so the handle is freed only
 * after every request and chat dial in flight has returned. A chat socket opened on it must
 * be closed first.
 */
class NativeHttpTransport private constructor(
    private val client: Pointer,
    private val server: String
) : BvcHttpTransport, AutoCloseable {

    companion object {
        private val GSON = Gson()

        /**
         * Creates the native client. Makes no network call. The native library must already
         * be loaded. Returns the failure report when the client cannot be created.
         */
        fun open(server: String, accessToken: String): Result<NativeHttpTransport> {
            val config = GSON.toJson(mapOf("server" to server, "access_token" to accessToken))
            val client = BvcNative.clientCreate(config)
                ?: return Result.failure(ClientCreateException(failureReport(server)))
            return Result.success(NativeHttpTransport(client, server))
        }

        private fun failureReport(server: String): ModClientErrorReport =
            BvcNative.lastErrorReport()
                ?: ModClientErrorReport("protocol", server, null, BvcNative.getLastError() ?: "unknown failure")
    }

    /** The native client could not be created; [report] says why. */
    class ClientCreateException(val report: ModClientErrorReport) : Exception(report.message)

    private val guard = NativeClientGuard(client) { BvcNative.clientDestroy(it) }

    private fun closedReport() = ModClientErrorReport("protocol", server, null, "the native client is closed")

    /**
     * Runs [use] with the native client handle, holding it open until [use] returns. Null
     * when the client is already closed.
     */
    internal fun <T> withClient(use: (Pointer) -> T): T? = guard.use(use)

    override fun send(
        method: String,
        path: String,
        body: String?,
        accept: String?,
        contentType: String?
    ): TransportResult {
        val request = GSON.toJson(
            mapOf(
                "method" to method,
                "path" to path,
                "body" to body,
                "accept" to accept,
                "content_type" to contentType
            )
        )
        // The reply and any error report are read inside the lock: the report lives in the
        // native library's per-thread slot and must be taken before another call.
        return withClient { handle ->
            val reply = BvcNative.clientRequest(handle, request)
                ?: return@withClient TransportResult.Failure(failureReport(server))
            parse(reply)
        } ?: TransportResult.Failure(closedReport())
    }

    private fun parse(reply: String): TransportResult = try {
        val json = GSON.fromJson(reply, JsonObject::class.java)
        TransportResult.Response(json.get("status").asInt, json.get("body")?.asString ?: "")
    } catch (e: JsonSyntaxException) {
        TransportResult.Failure(ModClientErrorReport("protocol", server, null, "an unreadable reply from the native client"))
    }

    /** Waits for every request and dial in flight, then frees the native client. */
    override fun close() = guard.close()
}
