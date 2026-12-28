package com.alaydriem.bedrockvoicechat.update

import com.google.gson.Gson
import com.google.gson.JsonParseException

/** The running BVC version and, when one is out, the newer release, as `bvc_update_check` reports them. */
data class UpdateStatus(
    val current: String = "",
    val latest: String? = null,
) {
    companion object {
        private val GSON = Gson()

        /** The status in [json], or null when it does not parse. */
        @JvmStatic
        fun parse(json: String?): UpdateStatus? {
            if (json.isNullOrBlank()) return null
            return try {
                GSON.fromJson(json, UpdateStatus::class.java)
            } catch (e: JsonParseException) {
                null
            }
        }
    }
}
