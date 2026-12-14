---
title: "PaperMC on Nodecraft"
description: "Run Bedrock Voice Chat on a Nodecraft PaperMC server with the embedded BVC server."
source: https://www.bedrockvoicechat.com/wiki/platforms/nodecraft/papermc/
---
Install Bedrock Voice Chat on a Nodecraft Pro server that runs PaperMC. BVC server runs inside the Minecraft server (embedded mode). For the full list of plugin settings, see the [Java mod reference](/wiki/reference/java-mod/).

## Before you start

You need a Nodecraft Pro server. See [Nodecraft](/wiki/platforms/nodecraft/).

:::caution
You **MUST** use a Pro server. Lite servers stop when nobody plays. Bedrock Voice Chat then stops too.
:::

## Install Paper

1. Create a new **Pro** game server.
2. During server setup, add a mod for **Paper**.
3. Select **Create and Deploy**. Wait for the installation to complete.

   <div class="window"><img src="/assets/wiki/nodecraft-install-paper.jpg" alt="Nodecraft Browse Mod to Install dialog filtered to Paper" /></div>

## Upload the plugin

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

1. Download [Bedrock Voice Chat](https://modrinth.com/mod/bedrock-voice-chat) from Modrinth. Select the Paper version that matches your Minecraft version. To let Bedrock players join, also download Geyser and Floodgate. To connect players who use Simple Voice Chat, also download Simple Voice Chat.
2. In **Server Files** > **File Manager**, open the `plugins` directory.
3. Select **Upload**, and upload the `.jar` files that you downloaded.

   <div class="window"><img src="/assets/wiki/nodecraft-paper-plugins.jpg" alt="Nodecraft File Manager showing the plugins directory with the Bedrock Voice Chat, Geyser, Floodgate, and Simple Voice Chat jars" /></div>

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

To read and send in-game chat from the BVC app, set this line in `server.properties`:

```properties
enforce-secure-profile=false
```

Edit `server.properties` in **Server Files**, then restart the server. See [chat](/wiki/player/chat/).

## Connect

Your server address will appear in the log line next to `Play name assigned`, and should be shared with Bedrock players to connect to your voice chat server. See [signing in](/wiki/player/signing-in/).

## Next steps

1. Make yourself an admin from the server console:

   ```
   /bvc admin grant <Gamertag>
   ```

   Use your Xbox gamertag. Put it in quotes if it contains a space. See [Java commands](/wiki/player/in-game-commands/java/#admin).

2. Send your players to [Downloads](/wiki/start/downloads/). They can then sign in.

To use your own domain, see [Domains and certificates](/wiki/server/tls/). To run Paper on your own machine, see [Paper](/wiki/server/paper/).