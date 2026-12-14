---
title: "Standalone BVC server"
description: "Run BVC server on its own machine with Docker."
source: https://www.bedrockvoicechat.com/wiki/server/installation/
---
Standalone BVC server runs on its own machine. Use it for [Realms](/wiki/server/realms/), [Aternos](/wiki/server/aternos/), and Java servers in external mode. For Aternos, follow [Use a domain instead](#use-a-domain-instead).

:::tip[Need hosting?]
Follow the [Nodecraft guide](/wiki/platforms/nodecraft/). Nodecraft runs the game server and BVC together.
:::

## Requirements

1. A Linux server, a Windows computer, or a hosting platform that runs Docker containers.
2. A public IP address. A home connection works if you can forward ports on the router.

A server with 1 CPU core and 512 MB of memory supports about 5 players at the same time. If audio stutters, add CPU cores, or change to a plan with dedicated CPU cores.

:::tip[Hosting providers]
These links support development:

- [DigitalOcean](https://m.do.co/c/15e066af535c): referral credit after you spend $25.
- [Hetzner](https://hetzner.cloud/?ref=StImwLqshuwn): $25 credit when you sign up.
:::

## Firewall

| Port | Protocol | Purpose |
|------|----------|---------|
| 28280 | TCP | HTTP API, WebSocket, and WebSocket voice when UDP is blocked. |
| 28280 | UDP | Voice traffic (QUIC). |
| 28284 | UDP | Peering with other BVC servers. Open it only if you use [peering](/wiki/reference/peering/). |

:::caution[Reachability]
The BVC registry connects to your server on TCP `28280` before it gives the server an address. If it cannot connect, your server gets no address.
:::

## Install

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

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

5. Get the access token. The Bedrock Addon and the Java mod in external mode need it.

   ```bash
   docker exec -it bvc bvc-server admin token mint --local -c /data/config.hcl
   ```

6. Make yourself the first admin. The command creates your player record if it does not exist.

   ```bash
   docker exec -it bvc bvc-server admin bootstrap -p <YourGamertag>
   ```

7. Sign in to the Bedrock Voice Chat app with the server's address.

All configuration keys are in the [configuration reference](/wiki/reference/configuration/). To configure the server with environment variables only, see [Docker](/wiki/server/docker/).

## Use a domain instead

A Bedrock Addon on a different machine, such as on [Aternos](/wiki/server/aternos/), needs your own domain. See [when you need a domain](/wiki/server/tls/#when-you-need-a-domain). With a domain at Cloudflare, do these steps in place of steps 1 to 4 above, then continue with the access token step:

<!-- shared:standalone-acme -->
1. Open TCP and UDP port `28280` in the firewall.

2. At your DNS provider, add an `A` record for your BVC name, for example `bvc.example.com`, with the server's IP address as its value. In Cloudflare, set the record's proxy status to **DNS only**.

3. Create a Cloudflare API token on the **API Tokens** page. Limit it to your domain's zone, with **DNS edit** permission.

4. Create `config.hcl` in an empty directory. Replace `bvc.example.com` and the email:

   ```hcl
   server {
       port = 28280

       tls {
           names = ["bvc.example.com"]

           acme {
               email     = "you@example.com"
               provider  = "cloudflare"
               api_token = "${env.CF_API_TOKEN}"
           }
       }
   }
   ```

5. Start BVC server from that directory. Replace `your_cloudflare_api_token`:

   ```bash
   docker run -d --restart=always --name bvc \
     -p 28280:28280/tcp -p 28280:28280/udp \
     -e CF_API_TOKEN="your_cloudflare_api_token" \
     -v ${PWD}:/data \
     ghcr.io/alaydriem/bedrock-voice-chat/server:1.0.0-beta.30
   ```

   BVC gets the certificate the first time it starts. This can take one minute.
<!-- /shared:standalone-acme -->

For acme-dns or your own certificate files, see [Domains and certificates](/wiki/server/tls/).

## Native binary

Download the native server binary from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases). Run it from the directory that holds `config.hcl`. The `admin` commands are the same, without the `docker exec -it bvc` prefix.

## Next steps

1. Install the Addon or mod for your platform. Start at [Running a server](/wiki/server/).
2. Let your players in. A player can sign in after they join your game server once, or after you [add them](/wiki/server/players-and-permissions/).
3. Send your players to [Downloads](/wiki/start/downloads/).