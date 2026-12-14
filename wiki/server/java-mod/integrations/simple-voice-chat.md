---
title: "Simple Voice Chat"
description: "Connect Simple Voice Chat and Bedrock Voice Chat on a Fabric or Paper server."
source: https://www.bedrockvoicechat.com/wiki/server/java-mod/integrations/simple-voice-chat/
---
For [Fabric](/wiki/server/fabric/) and [Paper](/wiki/server/paper/) servers.

[Simple Voice Chat](https://modrinth.com/plugin/simple-voice-chat) (SVC) is a voice mod for Java players. Bedrock Voice Chat connects to it. Java players on Simple Voice Chat and players in the BVC app hear each other in the same world.

1. Download Simple Voice Chat from [Modrinth](https://modrinth.com/plugin/simple-voice-chat) for your platform.
2. Put it in the same directory as Bedrock Voice Chat: `mods` on Fabric, `plugins` on Paper.
3. Restart the server.

When BVC server runs inside the game server, BVC connects to Simple Voice Chat by itself.

### Groups

Groups in Simple Voice Chat and in BVC are linked. A linked pair is one group: Java players in Simple Voice Chat and players in the BVC app hear each other in it at full volume.

| Group | On the other side |
|---|---|
| Open group made in Simple Voice Chat | An open BVC group with the same name |
| Normal or isolated group made in Simple Voice Chat | A BVC group with the same name. Players near its members cannot hear them. |
| Simple Voice Chat group with a password, or hidden | Not linked |
| Group made in the BVC app | An open Simple Voice Chat group with the same name |
| BVC [Private Group](/wiki/player/groups/#private-groups) | Not linked |

When a player joins or leaves a linked group on one side, BVC moves them on the other side. Every 10 seconds, BVC compares both sides and corrects any difference.

:::caution
A Java player who also runs the BVC app must join groups in the BVC app. A group joined from the Simple Voice Chat menu is undone within 10 seconds.
:::

In an isolated group, Simple Voice Chat members hear only the group. Members in the BVC app also hear players near them.

### With a separate BVC server

When the mod uses a BVC server on another machine ([external mode](/wiki/reference/java-mod/#external-mode)), connect the two servers with peer links. A peer link is a code that lets two servers trust each other.

1. Start the game server. The console shows a `peers` block with the game server's peer link:

   ```
   peers "svc-bridge" {
     peerlink = "bvcpeer..."
   }
   ```

2. Add this block inside the `server` block of `config.hcl` on BVC server. Restart BVC server.

   ```hcl
   server {
      peers "svc-bridge" {
         peerlink = "bvcpeer..."
      }
   }
   ```

3. Get the peer link of BVC server. It is in the BVC server log at startup (`this server's peer link`), or run:

   ```
   bvc-server relay peerlink
   ```

4. Set `svc-bridge-peerlink` to that peer link in the mod's configuration file, and restart the game server:

   ```
   svc-bridge-peerlink: "bvcpeer...the-link-from-the-bvc-server"
   ```

`svc-bridge-peerlink` is ignored when BVC server runs inside the game server.