package com.alaydriem.bedrockvoicechat.fabric.commands

import com.alaydriem.bedrockvoicechat.server.StatusColour
import com.alaydriem.bedrockvoicechat.server.StatusReport
import com.mojang.brigadier.Command
import net.fabricmc.fabric.api.command.v2.CommandRegistrationCallback
import net.minecraft.ChatFormatting
import net.minecraft.commands.Commands
import net.minecraft.network.chat.Component
import net.minecraft.server.permissions.Permission
import net.minecraft.server.permissions.PermissionLevel

/** `/bvc status`: the voice server's state, for operators and the console. */
object StatusCommand {
    fun register(report: () -> StatusReport) {
        CommandRegistrationCallback.EVENT.register { dispatcher, _, _ ->
            dispatcher.register(
                Commands.literal("bvc")
                    .then(
                        Commands.literal("status")
                            .requires {
                                it.permissions().hasPermission(Permission.HasCommandLevel(PermissionLevel.GAMEMASTERS))
                            }
                            .executes { ctx ->
                                val status = report()
                                val inGame = ctx.source.player != null
                                status.lines.forEachIndexed { index, line ->
                                    val text = Component.literal(line)
                                    if (index == 0 && inGame) {
                                        text.withStyle(formatting(status.colour))
                                    }
                                    ctx.source.sendSystemMessage(text)
                                }
                                Command.SINGLE_SUCCESS
                            }
                    )
            )
        }
    }

    fun formatting(colour: StatusColour): ChatFormatting = when (colour) {
        StatusColour.GREEN -> ChatFormatting.GREEN
        StatusColour.YELLOW -> ChatFormatting.YELLOW
        StatusColour.RED -> ChatFormatting.RED
    }
}
