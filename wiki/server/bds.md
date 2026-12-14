---
title: "Bedrock Dedicated Server"
description: "Install Bedrock Voice Chat on a Bedrock Dedicated Server. BVC runs on the same machine as BDS."
source: https://www.bedrockvoicechat.com/wiki/server/bds/
---
:::tip[Need hosting?]
Follow the [Nodecraft guide](/wiki/platforms/nodecraft/bedrock/). Nodecraft runs the game server and BVC together.
:::

Bedrock Voice Chat runs on the same machine as your Bedrock Dedicated Server (BDS). On Linux, the BVC launcher starts BDS and BVC server together, installs the Addon, and enables Beta APIs.

## What you need

- A Linux x64 machine that runs BDS all the time, with a public IP address. For Windows, see [Windows](#windows).
- `bvc-launcher-linux-x64` from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases).
- TCP port `28280` and UDP port `28280` open in the firewall, next to the BDS game port. On a home network, forward both on the router.

:::caution
BVC and BDS **MUST** run on the same machine. With BVC on another machine, use [your own domain](/wiki/server/tls/#when-you-need-a-domain).
:::

:::caution[Reachability]
The BVC registry connects to your server on TCP `28280` before it gives the server an address. If it cannot connect, your server gets no address.
:::

## Install

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

1. Stop BDS. In the BDS directory, rename `bedrock_server` to `bedrock_server_vanilla`.
2. Put `bvc-launcher-linux-x64` in the same directory, rename it to `bedrock_server`, and make it executable: `chmod +x bedrock_server`.
3. Create `config/bvc.hcl`:

   ```hcl
   server {
       port = 28280
       quic_port = 28280
       mod_loopback = true

       tls {
           play {}
       }
   }
   ```

4. Start BDS the usual way, with `./bedrock_server`. The launcher downloads BVC server and the Addon, adds the Addon to your world, enables Beta APIs, and starts BDS.

:::caution
Keep both ports at 28280. The launcher stores its certificate authority in `bvc/`. Back up this directory. If you delete it, every player must sign in again.
:::

## Find your server address

Your server address will appear in the log line next to `Play name assigned`, and should be shared with Bedrock players to connect to your voice chat server. On Windows, the line is in the BVC server terminal.

## Make yourself an admin

Run this in the server console. Use your Xbox gamertag, without quotes.

```
bvc admin grant <Gamertag>
```

To remove admin, run `bvc admin revoke <Gamertag>`. On Windows, see step 7 of [Windows](#windows).

## Let players in

<!-- shared:let-players-in -->
A player can sign in after they join your game server once, or after you [add them](/wiki/server/players-and-permissions/). Send your players to [Downloads](/wiki/start/downloads/). They sign in with your server's address.
<!-- /shared:let-players-in -->

Players in `allowlist.json` can sign in before they join the world for the first time.

## Something wrong?

| Symptom | Fix |
|---|---|
| No `Play name assigned` line | Open TCP `28280` from the internet. |
| The log says the address is private or wrong | Set `address` in the `play` block to the server's public IP address. Behind carrier-grade NAT, use a host with a public IP address. See [reachability](/wiki/server/tls/#reachability). |
| Players sign in, but nobody hears anyone | Each player must join the game once, or you must [add them](/wiki/server/players-and-permissions/). Then check UDP `28280`. |
| No positions when you test alone | `bvc_minimum_players` in `config/default/variables.json` is above 1. Set it to 1. |
| The console has no `[BVC] Connecting to:` line | Set `content-log-console-output-enabled=true` in `server.properties`. If the line is still missing, see [verify the Addon](/wiki/reference/bedrock-addon/#verify). |

The Addon is mandatory. Without it, BVC receives no positions. See [server troubleshooting](/wiki/server/troubleshooting/).

## Windows

The launcher runs on Linux only. On Windows, run the native BVC server next to BDS and install the Addon yourself.

1. Download the Windows BVC server (`bvc-server` for Windows) and the Full Addon (`.mcaddon`) from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases).
2. Put BVC server in its own directory with a `config.hcl` that has the same contents as `config/bvc.hcl` above. Open a terminal in that directory and start it with `bvc-server`. In a second terminal in the same directory, get the access token: `bvc-server admin token mint --local -c config.hcl`.
3. Extract the Addon. Copy `behavior_packs` and `resource_packs` into the BDS directories with the same names, and add both packs to your world.
4. In BDS, create `config/default/variables.json`:

   ```json
   {
       "bvc_access_token": "<the access token>",
       "bvc_server": "http://127.0.0.1:28280",
       "bvc_world_name": "My SMP"
   }
   ```

5. In BDS, set `config/default/permissions.json`:

   ```json
   {
       "allowed_modules": [
           "@minecraft/server",
           "@minecraft/server-admin",
           "@minecraft/server-net",
           "@minecraft/server-ui"
       ]
   }
   ```

6. Enable Beta APIs on the world. See [Beta APIs](/wiki/server/beta-apis/).
7. Start BDS. In the BVC server directory, make yourself an admin with `bvc-server admin bootstrap -p <YourGamertag>`.

## Other options

- Every Addon setting: [Bedrock Addon reference](/wiki/reference/bedrock-addon/).
- BVC on a different machine from BDS: a [standalone server](/wiki/server/installation/#use-a-domain-instead) with a domain.
- Use your own domain and certificate: [Domains and certificates](/wiki/server/tls/#your-own-domain).
- In-game commands: [Bedrock commands](/wiki/player/in-game-commands/bedrock/).