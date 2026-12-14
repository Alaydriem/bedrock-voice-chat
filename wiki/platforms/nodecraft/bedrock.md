---
title: "Bedrock on Nodecraft"
description: "Run Bedrock Voice Chat and Bedrock Dedicated Server together on Nodecraft with the BVC launcher."
source: https://www.bedrockvoicechat.com/wiki/platforms/nodecraft/bedrock/
---
Install Bedrock Voice Chat on a Nodecraft Pro server that runs Minecraft: Bedrock Edition.

On Nodecraft, a custom launcher runs the Bedrock Voice Chat server next to your Bedrock Dedicated Server (BDS). When your Nodecraft Pro server starts, the launcher installs the Bedrock Voice Chat server and the BDS Addon, enables Beta APIs for your world, and sets up BDS.

## Before you start

You need a Nodecraft Pro server. See [Nodecraft](/wiki/platforms/nodecraft/).

:::caution
You **MUST** use a Pro server. Lite servers stop when nobody plays. Bedrock Voice Chat then stops too.
:::

## Install Bedrock

1. Create a new **Pro** game server.
2. During server setup, select **Minecraft: Bedrock Edition**.
3. Select **Create and Deploy**. Wait for the installation to complete.

   <div class="shot"><span>Nodecraft game selection with Minecraft: Bedrock Edition</span></div>

## Upload the launcher

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

1. Download `bvc-launcher-linux-x64` from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases).
2. In **Server Files** > **File Manager**, rename `bedrock_server` to `bedrock_server_vanilla`.
3. Select **Upload**, and upload `bvc-launcher-linux-x64` to the same directory. Rename it to `bedrock_server`.

   <div class="shot"><span>Nodecraft File Manager with bedrock_server and bedrock_server_vanilla</span></div>

4. In the Pro Panel, select **Overview**. Copy the **Dedicated IP**.
5. Create `config/bvc.hcl`. Replace `<REPLACE_WITH_YOUR_IP>` with your Dedicated IP:

   ```hcl
   server {
       port = 28280
       quic_port = 28280
       mod_loopback = true

       tls {
           play {
               address = "<REPLACE_WITH_YOUR_IP>"
           }
       }
   }
   ```

6. Restart the server.

:::caution
1. Keep both ports at 28280. Do not change them.
2. Do not give players your Nodecraft hostname. They use the address that BVC gives the server.
3. The launcher stores its certificate authority (the key that signs player certificates) in `bvc/`. Download a copy of this directory from **Server Files** and keep it. If you delete it, all players must sign in again.
:::

## Allowlist

Players in `allowlist.json` can sign in to Bedrock Voice Chat before they join the world for the first time. Other players can sign in after they join the world one time. If you remove a player from `allowlist.json`, they can still sign in to Bedrock Voice Chat.

## Connect

Your server address will appear in the log line next to `Play name assigned`, and should be shared with Bedrock players to connect to your voice chat server. See [signing in](/wiki/player/signing-in/).

## Next steps

1. Make yourself an admin from the server console:

   ```
   bvc admin grant <Gamertag>
   ```

   Use your Xbox gamertag, without quotes. To remove admin, run `bvc admin revoke <Gamertag>`.

2. Send your players to [Downloads](/wiki/start/downloads/). They can then sign in.

To use your own domain, see [Domains and certificates](/wiki/server/tls/). To run BDS on your own machine, see [Bedrock Dedicated Server](/wiki/server/bds/).