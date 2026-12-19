package com.alaydriem.bedrockvoicechat.server

import com.google.gson.Gson
import com.google.gson.JsonParseException
import com.google.gson.annotations.SerializedName

/** The embedded server's status, as `bvc_server_status` reports it. */
data class ServerStatus(
    val phase: String = "starting",
    val version: String = "",
    val protocol: String = "",
    @SerializedName("tls_source") val tlsSource: String = "manual",
    @SerializedName("play_name") val playName: String? = null,
    val connect: String? = null,
    val address: String? = null,
    @SerializedName("tcp_port") val tcpPort: Int = 0,
    @SerializedName("quic_port") val quicPort: Int = 0,
    @SerializedName("certificate_expires") val certificateExpires: String? = null,
    @SerializedName("players_connected") val playersConnected: Long? = null,
    val preflight: PreflightStatus? = null,
    val reason: String? = null,
    @SerializedName("help_url") val helpUrl: String? = null,
) {
    companion object {
        private val GSON = Gson()

        /** The status in [json], or null when it does not parse. */
        @JvmStatic
        fun parse(json: String?): ServerStatus? {
            if (json.isNullOrBlank()) return null
            return try {
                GSON.fromJson(json, ServerStatus::class.java)
            } catch (e: JsonParseException) {
                null
            }
        }
    }
}
