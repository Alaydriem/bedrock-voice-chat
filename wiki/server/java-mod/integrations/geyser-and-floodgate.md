---
title: "Geyser and Floodgate"
description: "Let Bedrock players join your Fabric or Paper server and use Bedrock Voice Chat."
source: https://www.bedrockvoicechat.com/wiki/server/java-mod/integrations/geyser-and-floodgate/
---
For [Fabric](/wiki/server/fabric/) and [Paper](/wiki/server/paper/) servers.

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