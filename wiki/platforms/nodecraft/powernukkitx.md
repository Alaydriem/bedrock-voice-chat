---
title: "PowerNukkitX on Nodecraft"
description: "Run Bedrock Voice Chat on a Nodecraft PowerNukkitX server with the embedded BVC server."
source: https://www.bedrockvoicechat.com/wiki/platforms/nodecraft/powernukkitx/
---
Install Bedrock Voice Chat on a Nodecraft Pro server that runs PowerNukkitX. BVC server runs inside the Minecraft server (embedded mode). For the full list of plugin settings, see the [Java mod and plugin reference](/wiki/reference/java-mod/).

## Before you start

You need a Nodecraft Pro server. See [Nodecraft](/wiki/platforms/nodecraft/).

:::caution
You **MUST** use a Pro server. Lite servers stop when nobody plays. Bedrock Voice Chat then stops too.
:::

## Install PowerNukkitX

<!-- TODO: confirm the Nodecraft panel steps and labels for a PowerNukkitX server. -->

1. Create a new **Pro** game server.
2. During server setup, select **PowerNukkitX**.
3. Select **Create and Deploy**. Wait for the installation to complete.
4. Add `--add-opens java.base/java.lang=ALL-UNNAMED` to the server's Java startup options.

   <div class="shot"><span>Nodecraft server setup with PowerNukkitX selected</span></div>

:::caution
Without `--add-opens java.base/java.lang=ALL-UNNAMED`, the plugin does not enable.
:::

## Upload the plugin

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

1. Download `bedrock-voice-chat-powernukkitx-<version>-bundled.jar` from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases).
2. In **Server Files** > **File Manager**, open the `plugins` directory.
3. Select **Upload**, and upload the `.jar` file that you downloaded.

   <div class="shot"><span>Nodecraft File Manager showing the plugins directory with the Bedrock Voice Chat jar</span></div>

4. In the Pro Panel, select **Overview**. Copy the **Dedicated IP**.
5. Create `plugins/BedrockVoiceChat/config.yml`. Replace `<REPLACE_WITH_YOUR_IP>` with your Dedicated IP:

   ```yaml
   minimum-players: 1
   use-embedded-server: true
   embedded-config:
     server:
       port: 28280
       quic_port: 28280
       tls:
         play:
           address: "<REPLACE_WITH_YOUR_IP>"
   ```

6. Restart the server.

:::caution
1. Keep both ports at 28280. Do not change them.
2. Do not give players your Nodecraft hostname. They use the address that BVC gives the server.
3. The plugin stores its certificate authority (the key that signs player certificates) in `plugins/BedrockVoiceChat/`. Download a copy of this directory from **Server Files** and keep it. If you delete it, all players must sign in again.
:::

## Chat sync

The plugin sends in-game chat to the BVC app, and messages from the app to the game. No server setting is needed. See [chat](/wiki/player/chat/).

## Connect

Your server address will appear in the log line next to `Play name assigned`, and should be shared with Bedrock players to connect to your voice chat server. See [signing in](/wiki/player/signing-in/).

## Next steps

1. Make yourself an admin from the server console:

   ```
   bvc admin grant <Gamertag>
   ```

   Use your Xbox gamertag. See [Java commands](/wiki/player/in-game-commands/java/#admin).

2. Send your players to [Downloads](/wiki/start/downloads/). They can then sign in.

To use your own domain, see [Domains and certificates](/wiki/server/tls/). To run PowerNukkitX on your own machine, see [PowerNukkitX](/wiki/server/powernukkitx/).