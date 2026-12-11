package com.alaydriem.bedrockvoicechat.native

/**
 * A failed request or chat socket, as the native library reports it through
 * `bvc_get_last_error`. Mirrors `common::structs::mod_client::ModClientErrorReport`.
 *
 * [kind] is one of `tls13_unsupported`, `certificate_untrusted`, `certificate_name_mismatch`,
 * `certificate_expired`, `certificate_invalid`, `resolve`, `connect`, `timeout`, `protocol`.
 */
data class ModClientErrorReport(
    val kind: String,
    val host: String,
    val port: Int?,
    val message: String
) {
    val isTls: Boolean
        get() = kind in TLS_KINDS

    companion object {
        val TLS_KINDS: Set<String> = setOf(
            "tls13_unsupported",
            "certificate_untrusted",
            "certificate_name_mismatch",
            "certificate_expired",
            "certificate_invalid"
        )
    }
}
