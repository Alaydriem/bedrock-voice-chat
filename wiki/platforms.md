---
title: "Where BVC works"
description: "Compatibility across Bedrock Dedicated Server, Java, Realms, Aternos, Geyser, consoles, and LAN."
source: https://www.bedrockvoicechat.com/wiki/platforms/
---
Bedrock Voice Chat works on every Minecraft server where you can install an Addon or a mod.

:::caution
Worlds that the Minecraft game client hosts are **not** supported. These are LAN worlds, locally hosted worlds, and single-player worlds. See [LAN and local worlds](/wiki/platforms/lan-and-local-worlds/).
:::

## Compatibility

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
With Bedrock Voice Chat 1.0.0-beta.30 or later, BVC gives the server an address and a certificate. No domain is needed, except on Aternos.
:::

| Setup | Supported | Requirements |
|---|---|---|
| **Bedrock Dedicated Server** | Yes | BVC on the same machine. No delay after Minecraft updates. [Guide](/wiki/server/bds/). |
| **Fabric** | Yes | The Java mod. [Guide](/wiki/server/fabric/). |
| **Paper** | Yes | The Java plugin. [Guide](/wiki/server/paper/). |
| **PowerNukkitX** | Yes | The plugin. [Guide](/wiki/server/powernukkitx/). |
| **Geyser / Floodgate** | Yes | The Java mod. The mod detects Floodgate automatically. No BVC settings for Geyser. [Details](/wiki/server/java-mod/integrations/geyser-and-floodgate/). |
| **Realms** | Yes | The no-net Addon, Bedrock Voice Chat Connect in the app, and a BVC server on your own machine. [Guide](/wiki/server/realms/). |
| **Nodecraft** | Yes | A Pro server. No domain needed. [Guide](/wiki/platforms/nodecraft/). |
| **Aternos** | Yes | The standard Addon, and a BVC server on your own machine. **Domain required.** [Guide](/wiki/server/aternos/). |
| **Other hosts without `@minecraft/server-net`** | Yes | The no-net Addon and Bedrock Voice Chat Connect. [Details](/wiki/platforms/no-net-hosts/). |
| **Consoles** | Yes | The mobile app on a phone or tablet. [Details](/wiki/platforms/console-and-mobile/). |
| **LAN worlds** | No | There is no server to install the Addon on. See [LAN and local worlds](/wiki/platforms/lan-and-local-worlds/). |
| **Locally hosted / single-player worlds** | No | There is no server to install the Addon on. See [LAN and local worlds](/wiki/platforms/lan-and-local-worlds/). |

See [version support](/wiki/platforms/version-support/) for the Bedrock versions that BVC supports on Realms and other hosts that use the no-net Addon.