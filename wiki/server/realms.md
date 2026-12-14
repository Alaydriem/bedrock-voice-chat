---
title: "Realms"
description: "Install Bedrock Voice Chat on a Minecraft Realm with the no-net Addon, Bedrock Voice Chat Connect, and a BVC server."
source: https://www.bedrockvoicechat.com/wiki/server/realms/
---
:::tip[Need hosting?]
Tired of voice chat stopping after Minecraft updates? A [Nodecraft Bedrock server](/wiki/platforms/nodecraft/bedrock/) runs BVC with no update delay.
:::

Bedrock Voice Chat works on a Realm with the no-net Addon and Bedrock Voice Chat Connect in the BVC app. BVC server runs on your own machine or VPS.

:::caution
Realms update automatically. After a Minecraft update, voice chat on your Realm **stops** until a matching Bedrock Voice Chat version is available. Check [version support](/wiki/platforms/version-support/) first.
:::

## What you need

- A Linux server, Windows computer, or VPS that runs Docker all the time, with a public IP address.
- The BVC app on your device. See [Downloads](/wiki/start/downloads/).
- `no-net.mcaddon` from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases) (tags that start with `mods-`) or [CurseForge](https://www.curseforge.com/minecraft-bedrock/addons/bedrock-voice-chat).

:::caution[Reachability]
The BVC registry connects to your server on TCP `28280` before it gives the server an address. If it cannot connect, your server gets no address.
:::

## Install

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

### Run BVC server

<!-- shared:standalone-play -->
1. Open TCP and UDP port `28280` in the firewall. On a home network, forward both on the router.

2. Create `config.hcl` in an empty directory:

   ```hcl
   server {
       port = 28280

       tls {
           play {}
       }
   }
   ```

3. Start BVC server from that directory:

   ```bash
   docker run -d --restart=always --name bvc \
     -p 28280:28280/tcp -p 28280:28280/udp \
     -v ${PWD}:/data \
     ghcr.io/alaydriem/bedrock-voice-chat/server:1.0.0-beta.30
   ```

4. Run `docker logs bvc`. Your server address will appear in the log line next to `Play name assigned`, and should be shared with Bedrock players to connect to your voice chat server.
<!-- /shared:standalone-play -->

### Build the world

1. Double-click `no-net.mcaddon` to install it in your Minecraft Bedrock client. Use the `no-net` variant. The full Addon does not work on Realms.

2. Create a new world. Under **Behavior Packs**, enable the **Bedrock Voice Chat (Realms + No-Net Servers)** pack.

   <div class="window"><img src="/assets/wiki/mc-packs-active.jpg" alt="Pack list with the Bedrock Voice Chat (Realms + No-Net Servers) pack active" /></div>

3. Under **Experiments**, enable **Beta APIs**.

   <div class="window"><img src="/assets/wiki/mc-experiments.jpg" alt="Experiments toggle showing Beta APIs enabled" /></div>

4. Create the world, then exit it immediately.

5. Open the world's settings and export the world. Save the `.mcworld` file where you can find it again.

   <div class="window"><img src="/assets/wiki/mc-export-world.jpg" alt="World settings with the Export World option at the bottom" /></div>

### Upload to the Realm

1. In Minecraft, open the settings of your Realm.
2. Replace the Realm world with the world that you built.
3. When the Realm has saved the world, leave the Realm.

### Connect

1. Sign in to the BVC app with your server's address.
2. Select the Settings cog at the bottom left. Then select **Voice Chat Connect** in the sidebar. The first time, the app asks you to sign in again.
3. Select your Realm.

   <div class="window"><img src="/assets/wiki/settings-connect.jpg" alt="Voice Chat Connect page with a Realm selected" /></div>

4. Open Minecraft on the same network as the device that runs BVC. Go to **Worlds**, and select the entry with the name of your Realm. The second line shows your gamertag and **Bedrock Voice Chat**.

:::danger
Join the world from the **Worlds** tab. If you connect to your Realm directly, Minecraft works but voice chat does not.
:::

## Find your server address

Run `docker logs bvc`. Your server address will appear in the log line next to `Play name assigned`, and should be shared with Bedrock players to connect to your voice chat server.

## Make yourself an admin

```bash
docker exec -it bvc bvc-server admin bootstrap -p <YourGamertag>
```

## Let players in

Add each Realm player on BVC server. See [players and permissions](/wiki/server/players-and-permissions/). Send your players to [Downloads](/wiki/start/downloads/). They sign in with your server's address, then use Voice Chat Connect the same way.

## Something wrong?

| Symptom | Fix |
|---|---|
| The session is not in **Worlds** | On desktop and mobile, open the **Servers** tab and add `127.0.0.1` with port `28282`. |
| Connect fails right after you disconnected | Wait about five minutes. Realms do not accept a new connection during this time. |
| Voice stopped after a Minecraft update | Wait for a matching BVC version. See [version support](/wiki/platforms/version-support/). |
| No `Play name assigned` line | Open TCP `28280` from the internet. |
| The log says the address is private or wrong | Set `address` in the `play` block to the server's public IP address. Behind carrier-grade NAT, use a host with a public IP address. See [reachability](/wiki/server/tls/#reachability). |

Console players connect the same way, with the BVC app on a phone or tablet. See [console and mobile](/wiki/platforms/console-and-mobile/). For more, see [server troubleshooting](/wiki/server/troubleshooting/).

## Other options

- Other hosts that do not allow Addons to use the network: [no-net hosts](/wiki/platforms/no-net-hosts/).
- No-net Addon limits: [Bedrock Addon reference](/wiki/reference/bedrock-addon/#no-net-addon).
- More about BVC server: [Standalone BVC server](/wiki/server/installation/).