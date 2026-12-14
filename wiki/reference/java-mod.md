---
title: "Java mod and PowerNukkitX plugin"
description: "Every setting of the Bedrock Voice Chat mod for Fabric and Paper, and the plugin for PowerNukkitX."
source: https://www.bedrockvoicechat.com/wiki/reference/java-mod/
---
The Bedrock Voice Chat mod for Fabric and Paper, and the plugin for PowerNukkitX, send player positions to a BVC server, or run BVC server inside the game server. For setup steps, see [Fabric](/wiki/server/fabric/), [Paper](/wiki/server/paper/), or [PowerNukkitX](/wiki/server/powernukkitx/).

## Files

| Platform | Download | Directory | Configuration file |
|---|---|---|---|
| Fabric | [Modrinth](https://modrinth.com/mod/bedrock-voice-chat), with [fabric-api](https://modrinth.com/mod/fabric-api) | `mods/` | `config/bedrock-voice-chat.json` |
| Paper | [Modrinth](https://modrinth.com/mod/bedrock-voice-chat) | `plugins/` | `plugins/BedrockVoiceChat/config.yml` |
| PowerNukkitX | `bedrock-voice-chat-powernukkitx-<version>-bundled.jar` from [GitHub Releases](https://github.com/Alaydriem/bedrock-voice-chat/releases) | `plugins/` | `plugins/BedrockVoiceChat/config.yml` |

The mod writes its configuration file the first time the server starts. Stop the server, edit the file, and start the server again.

PowerNukkitX needs `--add-opens java.base/java.lang=ALL-UNNAMED` in its Java options. The PowerNukkitX Docker image sets this option.

## Embedded mode

The mod runs BVC server inside the game server's JVM. You do not run a separate service. Use embedded mode on a host that runs all the time and has enough memory.

`embedded-config` takes the same keys and nesting as the BVC server's `config.hcl`. A key that is not set uses the server default. See the [configuration reference](/wiki/reference/configuration/).

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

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

The Fabric JSON form is the same structure: `"tls": { "play": {} }`.

| Key | Note |
|---|---|
| `server.port` | TCP. Use `28280`. |
| `server.quic_port` | UDP voice. Use `28280`. On PowerNukkitX, do not use `19132`. The game uses it. |
| `server.tls` | One [certificate source](/wiki/server/tls/). With a domain, the [ACME](/wiki/server/tls/#acme) keys go here in the same nesting, for example `tls.names` and `tls.acme.api_token`. |

:::caution
On low-end hosts, or hosts that suspend idle servers, audio quality and performance in embedded mode can be bad. These problems are difficult to trace. If you see them, move BVC to a [standalone server](/wiki/server/installation/).
:::

### Certificate authority

The mod keeps its certificate authority (the key that signs player certificates) in `config/bedrock-voice-chat/` on Fabric and `plugins/BedrockVoiceChat/` on Paper and PowerNukkitX. Back up this directory. If you delete it, all client certificates that the server issued become invalid, and every player must sign in again.

### Older keys

- Releases before 1.0.0-beta.21 used flat keys in `embedded-config`. [Upgrading to beta.21](/wiki/upgrading/beta-21/#java-mod) has the table of old keys and new keys.
- Earlier Paper releases used `embedded:` for this block. The plugin ignores `embedded:`. Rename it to `embedded-config:`.

## External mode

The mod sends player positions to a [standalone BVC server](/wiki/server/installation/). External mode works with the default configuration, a domain, or your own certificate.

```yaml
bvc-server: "quiet-otter-harbor-0420.play.bedrockvc.stream"
access-token: "<server.minecraft.access_token from config.hcl>"
```

| Key | Description |
|---|---|
| `bvc-server` | The address that players type into the BVC app. The port is optional. Without a port, the mod uses the server's `_bvc._tcp` SRV record, then port 443 or 28280. |
| `access-token` | Must be the same as `server.minecraft.access_token` in the BVC server's `config.hcl`. If the values are different, BVC server rejects each position update. |

Both keys are required. Fabric uses the same keys in `config/bedrock-voice-chat.json`.

### TLS errors in external mode

The mod checks BVC server when it starts. If TLS stops the connection, the server log shows one of these errors. The mod logs the error again only after a request succeeds in between.

| Error starts with | Cause | Fix |
| --- | --- | --- |
| `The BVC server at … does not offer TLS 1.3` | A reverse proxy or server offers only TLS 1.2. | Turn on TLS 1.3 in the reverse proxy. |
| `The certificate for … is not trusted` | The certificate is self-signed, or chains to a root that only your Java runtime trusts. | Use the [default configuration or ACME](/wiki/server/tls/) on BVC server. |
| `The certificate for … does not include that name` | `bvc-server` names a host that the certificate does not list. | Set `bvc-server` to a name on the certificate. |
| `The certificate for … has expired` | The certificate is out of date. | Renew it, or use the default configuration or ACME, which renew automatically. |
| `The certificate for … is not valid for that name` | The certificate from the default configuration is used for another name, or a `*.play.bedrockvc.stream` address has a certificate that BVC did not issue. | Use the address and certificate that BVC gave the server. |

If BVC server is down when the mod starts, the log shows `Cannot reach the BVC server at … yet`. The mod keeps trying.

## Environment variables

The embedded server reads the `BVC_*` [environment variables](/wiki/reference/environment-variables/). They take precedence over `embedded-config`. You can set the certificate source with variables only, for example `BVC_PLAY=true`, and leave `tls` out of the file.

## Chat sync

To read and send in-game [chat](/wiki/player/chat/) from the BVC app on Fabric and Paper, set this line in `server.properties` and restart the server:

```properties
enforce-secure-profile=false
```

PowerNukkitX needs no setting.

## Integrations

See [integrations](/wiki/server/java-mod/integrations/). The mod detects [Geyser and Floodgate](/wiki/server/java-mod/integrations/geyser-and-floodgate/) and [Simple Voice Chat](/wiki/server/java-mod/integrations/simple-voice-chat/) at startup.