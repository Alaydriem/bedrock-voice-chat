package com.alaydriem.bedrockvoicechat.network

import com.alaydriem.bedrockvoicechat.native.ModClientErrorReport
import java.util.concurrent.atomic.AtomicReference

/**
 * Tells the operator, once, why the BVC server's TLS setup stops the mod from reaching it.
 *
 * A failure of the same kind is logged again only after a request has succeeded in between,
 * so a setup that is fixed and later breaks again is reported again, and a broken one does
 * not repeat on every position update.
 */
class TlsFailureReporter(private val log: (String) -> Unit) {
    private val reported = AtomicReference<String?>(null)

    fun failure(report: ModClientErrorReport) {
        val text = message(report) ?: return
        if (reported.getAndSet(report.kind) != report.kind) {
            log(text)
        }
    }

    fun success() {
        reported.set(null)
    }

    /** The operator message for a TLS failure, or null for any other kind. */
    fun message(report: ModClientErrorReport): String? {
        val host = report.host
        val endpoint = report.port?.let { "$host:$it" } ?: host
        return when (report.kind) {
            "tls13_unsupported" ->
                "The BVC server at $endpoint does not offer TLS 1.3. BVC needs TLS 1.3; update the reverse proxy in front of it."
            "certificate_untrusted" ->
                "The certificate for $host is not trusted. Use a certificate from a public CA (tls.acme) or play mode (tls.play)."
            "certificate_name_mismatch" ->
                "The certificate for $host does not include that name. Set bvc-server to a name on the certificate."
            "certificate_expired" ->
                "The certificate for $host has expired."
            "certificate_invalid" ->
                "The certificate for $host is not valid for that name."
            else -> null
        }
    }
}
