package com.alaydriem.bedrockvoicechat.server

import com.alaydriem.bedrockvoicechat.update.UpdateStatus

/**
 * The text `/bvc status` prints. Plain lines; each platform colours the first one from
 * [colour]. A failure points to the wiki and never says how to fix it.
 */
object StatusFormatter {
    const val GENERAL_HELP = "https://www.bedrockvoicechat.com/wiki/server/troubleshooting/"
    private const val NOT_CONFIGURED =
        "Bedrock Voice Chat is not configured. See embedded-config in config.yml."
    private val PROBE_OUTCOMES = setOf("Refused", "TimedOut", "WrongService", "AddressCgnat", "AddressNotPublic")

    fun header(status: ServerStatus): String =
        "BVC ${status.version} (protocol ${shortProtocol(status.protocol)}) — ${phaseLabel(status.phase)}"

    fun colour(phase: String): StatusColour = when (phase) {
        "running" -> StatusColour.GREEN
        "failed", "stopped" -> StatusColour.RED
        else -> StatusColour.YELLOW
    }

    fun lines(status: ServerStatus): List<String> {
        val lines = mutableListOf(header(status))
        when (status.phase) {
            "running" -> lines += running(status)
            "preflight" -> lines += preflight(status)
            "claiming_name" -> status.address?.let {
                lines += "Preflight passed: $it TCP ${status.tcpPort}."
            }
            "issuing_certificate" -> status.playName?.let { lines += "Name:     $it" }
            "failed" -> lines += failed(status)
        }
        return lines
    }

    fun external(url: String, lastOkSecsAgo: Long?, lastError: String?, lastErrorSecsAgo: Long?): List<String> {
        val linked = lastOkSecsAgo != null && (lastErrorSecsAgo == null || lastOkSecsAgo < lastErrorSecsAgo)
        if (linked) {
            return listOf(
                "BVC (external) — LINKED",
                "Server:   $url",
                "Last OK:  ${ago(lastOkSecsAgo!!)} ago",
            )
        }
        val lines = mutableListOf("BVC (external) — NOT LINKED", "Server:   $url")
        if (lastError != null) {
            val since = lastErrorSecsAgo?.let { " (${ago(it)} ago)" } ?: ""
            lines += "Last error: $lastError$since"
        }
        return lines
    }

    fun notConfigured(): List<String> = listOf(NOT_CONFIGURED)

    /** The available update, or null when [update] names no newer release. */
    fun updateLine(update: UpdateStatus): String? =
        update.latest?.let { "Update:   $it is available (you have ${update.current})" }

    /** What a failed preflight found, as one clause. */
    fun outcomePhrase(kind: String?, address: String?, tcp: Int, udp: Int): String {
        val at = address ?: "this server's address"
        return when (kind) {
            "Refused" -> "nothing accepted TCP $tcp at $at"
            "TimedOut" -> "the registry could not reach TCP $tcp or UDP $udp at $at"
            "WrongService" -> "another service answered on TCP $tcp at $at"
            "AddressCgnat" -> "$at is behind CGNAT"
            "AddressNotPublic" -> "$at is not a public address"
            "RequestRefused" -> "the registry refused the request"
            else -> "the registry did not answer"
        }
    }

    private fun running(status: ServerStatus): List<String> {
        val lines = mutableListOf<String>()
        status.connect?.let { lines += "Connect:  $it" }
        lines += ports(status)
        if (status.tlsSource == "play" && status.address != null) {
            lines += "Address:  ${status.address} (seen by the registry)"
        }
        val until = status.certificateExpires?.take(10)?.let { ", certificate valid until $it" } ?: ""
        lines += "TLS:      ${tlsLabel(status.tlsSource)}$until"
        status.playersConnected?.let { lines += "Players:  $it connected" }
        return lines
    }

    private fun preflight(status: ServerStatus): List<String> {
        val preflight = status.preflight ?: return emptyList()
        val retry = preflight.retryInSecs
        if (!preflight.counted) {
            val why = if (preflight.lastOutcome == "RateLimited") "Registry asked to wait." else "Registry did not answer."
            val wait = retry?.let { " Retrying in ${it}s" } ?: ""
            return listOf("$why$wait (does not count toward ${preflight.max}).")
        }
        val lines = mutableListOf(
            "Attempt ${preflight.attempt}/${preflight.max} failed: " +
                outcomePhrase(preflight.lastOutcome, status.address, probedPort(status), status.quicPort)
        )
        retry?.let { lines += "Retrying in ${it}s." }
        return lines
    }

    private fun failed(status: ServerStatus): List<String> {
        val preflight = status.preflight
        val help = "Help:     ${status.helpUrl ?: GENERAL_HELP}"
        if (preflight != null && preflight.counted && preflight.attempt >= preflight.max &&
            preflight.lastOutcome in PROBE_OUTCOMES
        ) {
            return listOf(
                "Preflight ${preflight.attempt}/${preflight.max}: " +
                    outcomePhrase(preflight.lastOutcome, status.address, probedPort(status), status.quicPort),
                ports(status),
                help,
            )
        }
        return listOf("Problem:  ${problem(status.reason)}", help)
    }

    // The report's own "Problem:" line when it has one, else its first line. The rest of the
    // report stays in the console banner.
    private fun problem(reason: String?): String {
        val lines = reason?.lines()?.map { it.trim() }?.filter { it.isNotEmpty() } ?: emptyList()
        val problem = lines.firstOrNull { it.startsWith("Problem:") }?.removePrefix("Problem:")?.trim()
        return problem ?: lines.firstOrNull() ?: "Bedrock Voice Chat did not start, and gave no reason."
    }

    /** The TCP port the registry probed, else the listen port. */
    fun probedPort(status: ServerStatus): Int = status.preflight?.probedPort ?: status.tcpPort

    private fun ports(status: ServerStatus): String =
        "Ports:    TCP ${status.tcpPort} (HTTPS), UDP ${status.quicPort} (voice)"

    private fun tlsLabel(source: String): String = when (source) {
        "play" -> "play name"
        "acme" -> "ACME"
        "enrolled" -> "enrolled name"
        else -> "manual certificate"
    }

    private fun phaseLabel(phase: String): String = phase.replace('_', ' ').uppercase()

    private fun shortProtocol(protocol: String): String = protocol.split('.').take(2).joinToString(".")

    private fun ago(secs: Long): String = when {
        secs < 60 -> "${secs}s"
        secs < 3600 -> "${secs / 60}m"
        else -> "${secs / 3600}h"
    }
}
