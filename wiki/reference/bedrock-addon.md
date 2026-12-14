---
title: "Bedrock Addon"
description: "Every setting of the Bedrock Voice Chat Addon for Bedrock Dedicated Server, and the no-net Addon for Realms."
source: https://www.bedrockvoicechat.com/wiki/reference/bedrock-addon/
---
The Bedrock Voice Chat Addon sends player positions from a Bedrock server to BVC server. For setup steps, see [Bedrock Dedicated Server](/wiki/server/bds/), [Aternos](/wiki/server/aternos/), or [Realms](/wiki/server/realms/).

## Variants

| Variant | Use on | Behavior pack UUID |
|---|---|---|
| Full | Bedrock Dedicated Server, Aternos, hosts that allow `@minecraft/server-net` | `6fb24263-357a-407c-aebe-681f50b2de50` |
| No-net | Realms, hosts without `@minecraft/server-net` | `508a43ed-b95e-40cf-98eb-d78f2d72caa4` |

Download both from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases) (tags that start with `mods-`) or [CurseForge](https://www.curseforge.com/minecraft-bedrock/addons/bedrock-voice-chat). Copy the pack version from the `manifest.json` file in the pack that you downloaded. The version changes with each release.

## Install location

Copy the `behavior_packs` and `resource_packs` directories of the Full Addon into the directories with the same names on the server. Add both packs to the world's behavior pack and resource pack lists.

:::danger
Do not put the Addon in `worlds/`. A shared or exported world then contains your BVC server URL and access token.
:::

## variables.json

File: `config/default/variables.json`.

```json
{
    "bvc_access_token": "<MUST MATCH server.minecraft.access_token>",
    "bvc_server": "http://127.0.0.1:28280",
    "bvc_minimum_players": 1,
    "bvc_world_name": "My SMP"
}
```

| Key | Default | Description |
|---|---|---|
| `bvc_access_token` | None | Must match `server.minecraft.access_token` in the BVC server's `config.hcl`. Get it with `bvc-server admin token mint --local`. |
| `bvc_server` | None | URL of BVC server, with the port, for example `:28280`. No trailing slash. |
| `bvc_minimum_players` | `1` | Number of players who must be online before the Addon sends positions. |
| `bvc_world_name` | `Minecraft world` | Name of this world in the app's [chat](/wiki/player/chat/) world list. BDS scripts cannot read the level name. |

`bvc_server` takes one of two forms:

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
The default configuration (`play {}`) needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

| BVC server | `bvc_server` |
|---|---|
| Same machine as BDS, with `server.mod_loopback = true` | `http://127.0.0.1:<server.port>`. Works with the [default configuration](/wiki/server/tls/#play-name). |
| A different machine | `https://<your domain>`. Needs a domain and a public certificate. See [when you need a domain](/wiki/server/tls/#when-you-need-a-domain). |

## permissions.json

File: `config/default/permissions.json`. The Addon needs these modules:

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

Aternos sets these modules already. The BVC launcher writes them.

## Beta APIs

The Addon needs [Beta APIs](/wiki/server/beta-apis/) on the world.

## Verify

Set `content-log-console-output-enabled=true` in `server.properties`. When the world loads, the console shows:

```
[BVC] Connecting to: <your server>
```

If the line does not show, the Addon is not running, or `bvc_server` is not set. Check Beta APIs, the world's pack lists, and `permissions.json`.

Then check that the server receives positions:

```bash
curl -H "Authorization: Bearer <your token>" https://<your server>/api/position
```

If the response is empty, BDS does not send positions. If it lists players, BDS sends positions and BVC server receives them. With the default configuration, `curl` does not trust the certificate. Use the `[BVC] Connecting to:` line above, then test with two players in the BVC app. An `access_token` that does not match `config.hcl` gives an empty list with no error.

## Addon features

- [In-game commands](/wiki/player/in-game-commands/bedrock/).
- The [jukebox](/wiki/player/using-the-jukebox/) block.
- [Chat](/wiki/player/chat/) sync.

## No-net Addon

The no-net Addon runs where `@minecraft/server-net` is not allowed, such as [Realms](/wiki/server/realms/). The BVC app runs a local Bedrock server. Minecraft connects to the app, and the app sends all game traffic to the real host and reads player positions from it.

- The Addon is **locked to one protocol version**. It does not work with a different Bedrock version.
- Support for each Minecraft release comes after the release. If the host updates Minecraft automatically, voice chat stops on the day of the update. See [version support](/wiki/platforms/version-support/).
- `bvc_world_name` does not apply. Chat needs no configuration.

These limits do not apply to the Full Addon on a Bedrock Dedicated Server.