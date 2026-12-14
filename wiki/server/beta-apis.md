---
title: "Enabling Beta APIs"
description: "Turning on the Beta APIs experiment for a Bedrock server world."
source: https://www.bedrockvoicechat.com/wiki/server/beta-apis/
---
The Bedrock Voice Chat Addon uses beta script modules. You **MUST** enable the **Beta APIs** experiment on the world that runs the Addon.

## New world

1. In the Minecraft Bedrock **client**, create a new world.
2. Open **Settings → Experiments** and turn on **Beta APIs**.
3. Add the BVC Addon to the world's behavior packs and resource packs.
4. Create the world, then leave it.
5. Open **Settings**, then select **Export World**. Save the `.mcworld` file.
6. Put the world on your server:
   - **BDS**: rename the file to `.zip`. Extract it into `worlds/<your world name>/`. Set `level-name` in `server.properties` to the same name.
   - **A host with a control panel**: upload the file with the host's world upload feature.

## Existing world

Use one of these:

- **Your host's control panel.** Aternos and some other hosts have experiment switches.
- **The client.** Copy the world from the server, open it in the Bedrock client, turn on Beta APIs under Experiments, and copy the world back.
- **An NBT editor.** Back up the world. In `level.dat`, copy the experiment flags from a test world that has Beta APIs on.

## Check

Set `content-log-console-output-enabled=true` in `server.properties`. When the world loads, the console shows:

```
[BVC] Connecting to: <your server>
```

If the line does not show:

1. Beta APIs are not on in the world that `level-name` points to.
2. The Addon is not in the world's pack lists.
3. A module is missing from `config/default/permissions.json`. See [permissions.json](/wiki/reference/bedrock-addon/#permissionsjson).
4. `bvc_server` is not set in `variables.json`.