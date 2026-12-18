package com.alaydriem.bedrockvoicechat.server

import com.google.gson.annotations.SerializedName

/** The last play preflight attempt, as the native server reports it. */
data class PreflightStatus(
    val attempt: Int = 0,
    val max: Int = 3,
    @SerializedName("last_outcome") val lastOutcome: String? = null,
    @SerializedName("retry_in_secs") val retryInSecs: Long? = null,
    val counted: Boolean = false,
    // The port the registry probed; differs from the listen port behind a proxy.
    @SerializedName("probed_port") val probedPort: Int? = null,
)
