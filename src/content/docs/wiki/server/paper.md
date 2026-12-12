---
title: Paper
description: Install Bedrock Voice Chat on a Paper server, with Geyser, Floodgate and Simple Voice Chat.
sidebar:
  label: Paper
  order: 3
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

<!-- include:server/java-mod/integrations/_geyser-floodgate.md -->

## Simple Voice Chat

<!-- include:server/java-mod/integrations/_simple-voice-chat.md -->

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
