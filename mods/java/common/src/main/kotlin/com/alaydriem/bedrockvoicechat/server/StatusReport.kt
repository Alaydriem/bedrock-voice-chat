package com.alaydriem.bedrockvoicechat.server

import com.alaydriem.bedrockvoicechat.network.LinkHealth
import com.alaydriem.bedrockvoicechat.update.UpdateStatus

/** What `/bvc status` prints on every platform, and the colour of its first line. */
data class StatusReport(val lines: List<String>, val colour: StatusColour) {
    companion object {
        /**
         * [embedded] is the embedded server's status when the mod runs one. [externalServer]
         * and [health] describe external mode. Neither means nothing is configured. [update] is
         * the available update, which adds the last line.
         */
        @JvmStatic
        fun build(
            embedded: ServerStatus?,
            externalServer: String?,
            health: LinkHealth?,
            update: UpdateStatus? = null,
        ): StatusReport {
            val report = server(embedded, externalServer, health)
            val line = update?.let(StatusFormatter::updateLine) ?: return report
            return report.copy(lines = report.lines + line)
        }

        private fun server(embedded: ServerStatus?, externalServer: String?, health: LinkHealth?): StatusReport {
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
