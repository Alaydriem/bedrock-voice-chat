---
title: "Fabric on Nodecraft"
description: "Run Bedrock Voice Chat on a Nodecraft Fabric server with the embedded BVC server."
source: https://www.bedrockvoicechat.com/wiki/platforms/nodecraft/fabric/
---
Install Bedrock Voice Chat on a Nodecraft Pro server that runs Fabric. BVC server runs inside the Minecraft server (embedded mode). For the full list of mod settings, see the [Java mod reference](/wiki/reference/java-mod/).

## Before you start

You need a Nodecraft Pro server. See [Nodecraft](/wiki/platforms/nodecraft/).

:::caution
You **MUST** use a Pro server. Lite servers stop when nobody plays. Bedrock Voice Chat then stops too.
:::

## Install Fabric

1. Create a new **Pro** game server.
2. During server setup, add a mod for **Fabric**.
3. Select **Create and Deploy**. Wait for the installation to complete.

   <div class="window"><img src="/assets/wiki/nodecraft-install-fabric.jpg" alt="Nodecraft Browse Mod to Install dialog filtered to Fabric" /></div>

## Upload the mods

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

1. Download [fabric-api](https://modrinth.com/mod/fabric-api) and [Bedrock Voice Chat](https://modrinth.com/mod/bedrock-voice-chat) from Modrinth. Select the Fabric versions that match your Minecraft version. To let Bedrock players join, also download the Fabric versions of Geyser and Floodgate. To connect players who use Simple Voice Chat, also download Simple Voice Chat.
2. In **Server Files** > **File Manager**, open the `mods` directory.
3. Select **Upload**, and upload all the `.jar` files.

   <div class="shot"><span>Nodecraft File Manager, mods directory with the BVC jar</span></div>

4. In the Pro Panel, select **Overview**. Copy the **Dedicated IP**.
5. Create `config/bedrock-voice-chat.json`. Replace `<REPLACE_WITH_YOUR_IP>` with your Dedicated IP:

   ```json
   {
     "minimum-players": 1,
     "use-embedded-server": true,
     "embedded-config": {
       "server": {
         "port": 28280,
         "quic_port": 28280,
         "tls": {
           "play": {
             "address": "<REPLACE_WITH_YOUR_IP>"
           }
         }
       }
     }
   }
   ```

6. Restart the server.

:::caution
1. Keep both ports at 28280. Do not change them.
2. Do not give players your Nodecraft hostname. They use the address that BVC gives the server.
3. The mod stores its certificate authority (the key that signs player certificates) in `config/bedrock-voice-chat/`. Download a copy of this directory from **Server Files** and keep it. If you delete it, all players must sign in again.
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

To use your own domain, see [Domains and certificates](/wiki/server/tls/). To run Fabric on your own machine, see [Fabric](/wiki/server/fabric/).