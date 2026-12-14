---
title: "Hosts without server-net"
description: "Run BVC on hosts that do not allow @minecraft/server-net, with the no-net Addon and Bedrock Voice Chat Connect."
source: https://www.bedrockvoicechat.com/wiki/platforms/no-net-hosts/
---
Some hosts do not allow the `@minecraft/server-net` module. On these hosts, the standard Addon cannot send player positions to BVC server. Use the no-net Addon and Bedrock Voice Chat Connect. Supported since 1.0.0-beta.15.

The BVC app runs a local Bedrock server. Minecraft connects to the app, and the app connects to your host.

If your host allows `@minecraft/server-net`, use the standard Bedrock Addon instead. [Aternos](/wiki/server/aternos/) allows it. For a Realm, see [Realms](/wiki/server/realms/).

:::caution
Support for each Minecraft release comes after the release. If your host updates Minecraft automatically, voice chat **stops** on the day of the update. Check [version support](/wiki/platforms/version-support/) before you move your server to a no-net host.
:::

## Before you start

1. Run a [standalone BVC server](/wiki/server/installation/). This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later.
2. Install the [BVC app](/wiki/start/downloads/).
3. Build the no-net world. Follow [Build the world](/wiki/server/realms/#build-the-world) on the Realms page.

## Upload the world

1. Find the `.mcworld` file that you exported. If your host accepts only `.zip` files, change the extension to `.zip`.
2. Upload the world with your host's control panel.
3. Set the server version to the Minecraft version that the Addon supports. Each Addon works with one Minecraft version only. If the versions do not match, voice chat does not work.

Check [version support](/wiki/platforms/version-support/) for the version to select.

## Connect

1. Sign in to the BVC app with the address of BVC server from [Before you start](#before-you-start).
2. Select the Settings cog at the bottom left. Then select **Voice Chat Connect** in the sidebar. The first time, the app asks you to sign in again.
3. Select the add button at the top. Enter your server's domain and port.

   <div class="window"><img src="/assets/wiki/settings-connect-aternos-edit.jpg" alt="Bedrock Voice Chat Connect add-server dialog with a server address" /></div>

4. Select **Connect**. The app shows the connection details.

   <div class="window"><img src="/assets/wiki/settings-connect-aternos-connected.jpg" alt="Bedrock Voice Chat Connect showing connection information for a connected server" /></div>

## Open Minecraft

The BVC app shows the session on your local network. Minecraft lists it under **Worlds**.

1. Open Minecraft on the same network as the device that runs BVC.
2. Go to **Worlds**.
3. Select the entry with the name of your server. The second line shows your gamertag and **Bedrock Voice Chat**.

Desktop, mobile and console all connect this way. Consoles need no extra setup. See [console and mobile](/wiki/platforms/console-and-mobile/).

:::danger
Join the world from the **Worlds** tab. If you connect to your server directly, Minecraft works but voice chat does not.
:::

:::note
On desktop and mobile, if the session is not in **Worlds**, open the **Servers** tab and add `127.0.0.1` with port `28282`.
:::