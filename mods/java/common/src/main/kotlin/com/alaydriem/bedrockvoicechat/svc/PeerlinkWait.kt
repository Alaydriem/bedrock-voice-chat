package com.alaydriem.bedrockvoicechat.svc

/**
 * Waits for a [PeerlinkSource] to have a link to give.
 *
 * There is no attempt cap. A first boot that has to obtain a certificate can take
 * minutes, and a bridge that gives up first never connects. It stops only when the
 * source says no link will come, or when its thread is interrupted.
 */
class PeerlinkWait(
    private val source: PeerlinkSource,
    private val sleep: (Long) -> Unit,
    private val info: (String) -> Unit,
    private val warn: (String) -> Unit,
) {

    fun await(): String? {
        var announced = false
        while (true) {
            when (val answer = source.ask()) {
                is PeerlinkAnswer.Ready -> return answer.link
                is PeerlinkAnswer.Unavailable -> {
                    warn(answer.reason)
                    return null
                }
                PeerlinkAnswer.Pending -> {
                    if (!announced) {
                        info(WAITING)
                        announced = true
                    }
                    try {
                        sleep(RETRY_MS)
                    } catch (e: InterruptedException) {
                        Thread.currentThread().interrupt()
                        return null
                    }
                }
            }
        }
    }

    private companion object {
        const val RETRY_MS: Long = 1000
        const val WAITING = "Simple Voice Chat bridge is waiting for Bedrock Voice Chat to start"
    }
}
