---
title: "Aternos"
description: "Install Bedrock Voice Chat on an Aternos server. BVC server runs on your own machine, with a domain."
source: https://www.bedrockvoicechat.com/wiki/server/aternos/
---
:::tip[Need hosting?]
Follow the [Nodecraft Bedrock guide](/wiki/platforms/nodecraft/bedrock/). Nodecraft runs the game server and BVC together. No domain needed.
:::

:::caution[A domain is REQUIRED on Aternos]
Run BVC server on your own machine, with your own domain.
:::

Bedrock Voice Chat works on Aternos with the standard Bedrock Addon. BVC server runs on your own machine or VPS.

## What you need

- A Linux server, Windows computer, or VPS that runs Docker all the time, with a public IP address.
- A domain name, with DNS at a provider that supports ACME DNS-01.
- The Full Addon (`.mcaddon`) from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases) or [CurseForge](https://www.curseforge.com/minecraft-bedrock/addons/bedrock-voice-chat).

## Install

### Run BVC server

:::note
These steps use Cloudflare as the example. Any DNS provider works through acme-dns. See [ACME](/wiki/server/tls/#acme).
:::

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

6. Get the access token:

   ```bash
   docker exec -it bvc bvc-server admin token mint --local -c /data/config.hcl
   ```

### Install the Addon on Aternos

Use the standard (Full) Addon, the same pack as on Bedrock Dedicated Server. Do not use the no-net Addon. It is for Realms only.

1. Extract the `.mcaddon`. It is a zip file. In the Aternos file manager, copy its `behavior_packs` and `resource_packs` directories into the directories with the same names on the server.
2. Add both packs to your world's behavior pack and resource pack lists. The behavior pack UUID is `6fb24263-357a-407c-aebe-681f50b2de50`. Copy the version from the pack's `manifest.json`.
3. In the Aternos file manager, create or edit `config/default/variables.json`:

   ```json
   {
       "bvc_access_token": "<the access token>",
       "bvc_server": "https://bvc.example.com:28280",
       "bvc_world_name": "My SMP"
   }
   ```

4. In the Aternos control panel, turn on the **Beta APIs** experiment. See [Beta APIs](/wiki/server/beta-apis/).
5. Start the Aternos server.

Aternos already sets `config/default/permissions.json`. Do not change it.

## Find your server address

Your server address is your domain, for example `bvc.example.com`. Players type it to sign in.

:::danger
Do not give players your Aternos address. Bedrock Voice Chat **will not work** with it.
:::

## Make yourself an admin

```bash
docker exec -it bvc bvc-server admin bootstrap -p <YourGamertag>
```

## Let players in

<!-- shared:let-players-in -->
A player can sign in after they join your game server once, or after you [add them](/wiki/server/players-and-permissions/). Send your players to [Downloads](/wiki/start/downloads/). They sign in with your server's address.
<!-- /shared:let-players-in -->

## Something wrong?

| Symptom | Fix |
|---|---|
| Players cannot sign in | Check the `A` record and that it is **DNS only** in Cloudflare. Run `docker logs bvc` for certificate errors. |
| No positions reach BVC | `bvc_access_token` does not match the token you minted, or `bvc_server` has a trailing slash. |
| Players sign in, but nobody hears audio | Open UDP `28280` on the BVC machine. |
| You used `play {}` from another guide | It does not work on Aternos. Use the domain setup above. |

See [server troubleshooting](/wiki/server/troubleshooting/).

## Other options

- Every Addon setting: [Bedrock Addon reference](/wiki/reference/bedrock-addon/).
- acme-dns or your own certificate files: [Domains and certificates](/wiki/server/tls/).
- More about BVC server: [Standalone BVC server](/wiki/server/installation/).