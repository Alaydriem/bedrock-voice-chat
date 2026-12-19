package com.alaydriem.bedrockvoicechat.paper.commands

import com.alaydriem.bedrockvoicechat.server.StatusColour
import com.alaydriem.bedrockvoicechat.server.StatusReport
import com.mojang.brigadier.Command
import com.mojang.brigadier.builder.LiteralArgumentBuilder
import io.papermc.paper.command.brigadier.CommandSourceStack
import io.papermc.paper.command.brigadier.Commands
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.format.NamedTextColor
import org.bukkit.entity.Player

/** `/bvc status`: the voice server's state, for operators and the console. */
@Suppress("UnstableApiUsage")
class StatusCommand(private val report: () -> StatusReport) {

    fun addTo(bvc: LiteralArgumentBuilder<CommandSourceStack>) {
        bvc.then(
            Commands.literal("status")
                .requires { it.sender.hasPermission("bvc.status") }
                .executes { ctx ->
                    val sender = ctx.source.sender
                    val status = report()
                    status.lines.forEachIndexed { index, line ->
                        val colour = if (index == 0 && sender is Player) colourOf(status.colour) else null
                        sender.sendMessage(Component.text(line, colour))
                    }
                    Command.SINGLE_SUCCESS
                }
        )
    }

    private fun colourOf(colour: StatusColour): NamedTextColor = when (colour) {
        StatusColour.GREEN -> NamedTextColor.GREEN
        StatusColour.YELLOW -> NamedTextColor.YELLOW
        StatusColour.RED -> NamedTextColor.RED
    }
}
