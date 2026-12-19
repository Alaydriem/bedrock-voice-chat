package com.alaydriem.bedrockvoicechat.server

import com.alaydriem.bedrockvoicechat.network.LinkHealth

/** What `/bvc status` prints on every platform, and the colour of its first line. */
data class StatusReport(val lines: List<String>, val colour: StatusColour) {
    companion object {
        /**
         * [embedded] is the embedded server's status when the mod runs one. [externalServer]
         * and [health] describe external mode. Neither means nothing is configured.
         */
        @JvmStatic
        fun build(embedded: ServerStatus?, externalServer: String?, health: LinkHealth?): StatusReport {
            if (embedded != null) {
                return StatusReport(StatusFormatter.lines(embedded), StatusFormatter.colour(embedded.phase))
            }
            if (externalServer != null && health != null) {
                val lines = StatusFormatter.external(
                    externalServer,
                    health.secsSinceOk(),
                    health.lastError,
                    health.secsSinceError(),
                )
                val colour = if (lines.first().endsWith("— LINKED")) StatusColour.GREEN else StatusColour.RED
                return StatusReport(lines, colour)
            }
            return StatusReport(StatusFormatter.notConfigured(), StatusColour.RED)
        }
    }
}
