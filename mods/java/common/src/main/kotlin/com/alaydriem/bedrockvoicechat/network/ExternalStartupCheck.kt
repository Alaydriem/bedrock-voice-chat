package com.alaydriem.bedrockvoicechat.network

/**
 * One request to the BVC server when external mode starts, so a broken setup is named in
 * the log at startup rather than discovered later. Never throws, and never stops the mod
 * from starting: a server that is down now may be up in a minute.
 */
class ExternalStartupCheck(
    private val transport: BvcHttpTransport,
    private val reporter: TlsFailureReporter,
    private val warn: (String) -> Unit
) {
    fun run() {
        when (val result = transport.send("GET", "/api/config", accept = "application/json")) {
            is TransportResult.Response -> reporter.success()
            is TransportResult.Failure -> {
                val report = result.report
                if (report.isTls) {
                    reporter.failure(report)
                    return
                }
                val endpoint = report.port?.let { "${report.host}:$it" } ?: report.host
                warn("Cannot reach the BVC server at $endpoint yet; the mod will keep trying. (${report.message})")
            }
        }
    }
}
