package com.alaydriem.bedrockvoicechat.network

import com.alaydriem.bedrockvoicechat.native.BvcNative
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * Everything external mode needs to reach its BVC server: one native client, the TLS
 * failure reporter, and the request handler built on them. Each platform opens one and
 * shares it, so the mod holds one client and reports a broken TLS setup once.
 */
class ExternalServerLink private constructor(
    val server: String,
    val transport: NativeHttpTransport,
    val reporter: TlsFailureReporter,
    val handler: HttpRequestHandler,
    private val executor: ExecutorService
) : AutoCloseable {

    companion object {
        private const val WORKERS = 2

        /**
         * Loads the native library, creates the client, and starts the startup check on a
         * background thread. Returns null after logging one error when either step fails;
         * external mode then stays off, as embedded mode does when its server cannot start.
         */
        fun open(
            server: String,
            accessToken: String,
            error: (String) -> Unit,
            warn: (String) -> Unit
        ): ExternalServerLink? {
            try {
                BvcNative.load()
            } catch (e: Exception) {
                error("External mode needs the BVC native library, which could not be loaded: ${e.message}")
                return null
            }

            val transport = NativeHttpTransport.open(server, accessToken).getOrElse { failure ->
                val reason = (failure as? NativeHttpTransport.ClientCreateException)?.report?.message
                    ?: failure.message
                error("Cannot use bvc-server \"$server\": $reason")
                return null
            }

            val reporter = TlsFailureReporter(error)
            val executor = Executors.newFixedThreadPool(WORKERS) { runnable ->
                Thread(runnable, "bvc-http").apply { isDaemon = true }
            }
            executor.execute { ExternalStartupCheck(transport, reporter, warn).run() }

            return ExternalServerLink(server, transport, reporter, HttpRequestHandler(transport, reporter, executor), executor)
        }
    }

    /** Stops the request threads and frees the native client. Close the chat channel first. */
    override fun close() {
        executor.shutdown()
        executor.awaitTermination(2, TimeUnit.SECONDS)
        transport.close()
    }
}
