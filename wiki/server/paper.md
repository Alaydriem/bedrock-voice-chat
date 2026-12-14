---
title: "Paper"
description: "Install Bedrock Voice Chat on a Paper server, with Geyser, Floodgate and Simple Voice Chat."
source: https://www.bedrockvoicechat.com/wiki/server/paper/
---
:::tip[Need hosting?]
Follow the [Nodecraft guide](/wiki/platforms/nodecraft/papermc/). Nodecraft runs the game server and BVC together.
:::

The Bedrock Voice Chat plugin for Paper runs BVC server inside your Minecraft server.

## What you need

- A Paper server that runs all the time, with a public IP address.
- The Bedrock Voice Chat plugin from [Modrinth](https://modrinth.com/mod/bedrock-voice-chat), for your Minecraft version.
- TCP and UDP port `28280` open in the firewall. On a home network, forward both on the router.
- For Bedrock players: [Geyser and Floodgate](#geyser-and-floodgate). For Java players on Simple Voice Chat: [Simple Voice Chat](#simple-voice-chat).

:::caution[Reachability]
The BVC registry connects to your server on TCP `28280` before it gives the server an address. If it cannot connect, your server gets no address.
:::

## Install

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

1. Put the Bedrock Voice Chat `.jar` in the server's `plugins` directory.
2. Create `plugins/BedrockVoiceChat/config.yml`:

   ```yaml
   use-embedded-server: true
   embedded-config:
     server:
       port: 28280
       quic_port: 28280
       tls:
         play: {}
   ```

   :::caution
   Write `play: {}` with the braces. `play:` alone does nothing.
   :::

3. Start the server.

:::caution
Back up `plugins/BedrockVoiceChat/`.
:::

## Find your server address

Your server address will appear in the log line next to `Play name assigned`, and should be shared with Bedrock players to connect to your voice chat server.

## Make yourself an admin

Run this in the server console. Put the gamertag in quotes if it has a space.

```
/bvc admin grant <Gamertag>
```

See [Java commands](/wiki/player/in-game-commands/java/#admin).

## Let players in

<!-- shared:let-players-in -->
A player can sign in after they join your game server once, or after you [add them](/wiki/server/players-and-permissions/). Send your players to [Downloads](/wiki/start/downloads/). They sign in with your server's address.
<!-- /shared:let-players-in -->

## Geyser and Floodgate

Geyser lets Bedrock players join your Java server. Floodgate lets them join without a Java account. Java and Bedrock players hear each other in the same world, with no Geyser settings.

1. Download Geyser and Floodgate from [GeyserMC](https://geysermc.org/download). Use the Fabric versions on Fabric, and the Paper versions on Paper.
2. Put both files in the same directory as Bedrock Voice Chat: `mods` on Fabric, `plugins` on Paper.
3. Restart the server.

Bedrock Voice Chat finds Floodgate when the server starts. It matches each Bedrock player to their Xbox gamertag, and removes the Floodgate prefix from the name. Bedrock players sign in to the BVC app with their gamertag.

:::caution
Without Floodgate, the mod uses the Java username and logs:

```
Floodgate API not found on classpath — prefix-strip path disabled
```

Bedrock players must then sign in with their Java username, not their gamertag. Install Floodgate.
:::

If audio gets worse as players join, run BVC server on its own machine with [external mode](/wiki/reference/java-mod/#external-mode).

Every player needs the BVC app, on Java and on Bedrock. Console players use the mobile app on a phone or tablet. See [console and mobile](/wiki/platforms/console-and-mobile/).

## Simple Voice Chat

[Simple Voice Chat](https://modrinth.com/plugin/simple-voice-chat) (SVC) is a voice mod for Java players. Bedrock Voice Chat connects to it. Java players on Simple Voice Chat and players in the BVC app hear each other in the same world.

1. Download Simple Voice Chat from [Modrinth](https://modrinth.com/plugin/simple-voice-chat) for your platform.
2. Put it in the same directory as Bedrock Voice Chat: `mods` on Fabric, `plugins` on Paper.
3. Restart the server.

When BVC server runs inside the game server, BVC connects to Simple Voice Chat by itself.

### Groups

Groups in Simple Voice Chat and in BVC are linked. A linked pair is one group: Java players in Simple Voice Chat and players in the BVC app hear each other in it at full volume.

| Group | On the other side |
|---|---|
| Open group made in Simple Voice Chat | An open BVC group with the same name |
| Normal or isolated group made in Simple Voice Chat | A BVC group with the same name. Players near its members cannot hear them. |
| Simple Voice Chat group with a password, or hidden | Not linked |
| Group made in the BVC app | An open Simple Voice Chat group with the same name |
| BVC [Private Group](/wiki/player/groups/#private-groups) | Not linked |

When a player joins or leaves a linked group on one side, BVC moves them on the other side. Every 10 seconds, BVC compares both sides and corrects any difference.

:::caution
A Java player who also runs the BVC app must join groups in the BVC app. A group joined from the Simple Voice Chat menu is undone within 10 seconds.
:::

In an isolated group, Simple Voice Chat members hear only the group. Members in the BVC app also hear players near them.

### With a separate BVC server

When the mod uses a BVC server on another machine ([external mode](/wiki/reference/java-mod/#external-mode)), connect the two servers with peer links. A peer link is a code that lets two servers trust each other.

1. Start the game server. The console shows a `peers` block with the game server's peer link:

   ```
   peers "svc-bridge" {
     peerlink = "bvcpeer..."
   }
   ```

2. Add this block inside the `server` block of `config.hcl` on BVC server. Restart BVC server.

   ```hcl
   server {
      peers "svc-bridge" {
         peerlink = "bvcpeer..."
      }
   }
   ```

3. Get the peer link of BVC server. It is in the BVC server log at startup (`this server's peer link`), or run:

   ```
   bvc-server relay peerlink
   ```

4. Set `svc-bridge-peerlink` to that peer link in the mod's configuration file, and restart the game server:

   ```
   svc-bridge-peerlink: "bvcpeer...the-link-from-the-bvc-server"
   ```

`svc-bridge-peerlink` is ignored when BVC server runs inside the game server.

## Something wrong?

| Symptom | Fix |
|---|---|
| No `Play name assigned` line | Check that `play: {}` has its braces. Open TCP `28280` from the internet. |
| The log says the address is private or wrong | Set `address` in the `play` block to the server's public IP address. Behind carrier-grade NAT, use a host with a public IP address. See [reachability](/wiki/server/tls/#reachability). |
| The plugin ignores `embedded-config` | An old config uses `embedded:`. Rename it to `embedded-config:`. |
| Players sign in, but nobody hears audio | Open UDP `28280`. |
| Bedrock players must use their Java name | Install Floodgate. See [Geyser and Floodgate](#geyser-and-floodgate). |
| Audio gets worse as players join | Move BVC to a [standalone server](/wiki/server/installation/). |

See [server troubleshooting](/wiki/server/troubleshooting/).

## Other options

- Every plugin setting: [Java mod reference](/wiki/reference/java-mod/).
- Run BVC on a separate machine: [external mode](/wiki/reference/java-mod/#external-mode) and a [standalone server](/wiki/server/installation/).
- Use your own domain and certificate: [Domains and certificates](/wiki/server/tls/#your-own-domain).
- In-game chat in the app: [chat sync](/wiki/reference/java-mod/#chat-sync).