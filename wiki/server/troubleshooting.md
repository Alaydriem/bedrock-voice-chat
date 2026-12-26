---
title: "Troubleshooting"
description: "Diagnosing a BVC deployment from the operator side."
source: https://www.bedrockvoicechat.com/wiki/server/troubleshooting/
---
Check a Bedrock Voice Chat deployment from the outside in. Do the checks in order.

## 1. Server reachability

```bash
curl https://bvc.example.com:28280/api/config
```

If the response is JSON, the process is running, TLS is valid, and TCP/28280 is open.

:::note
With the [default configuration](/wiki/server/tls/#play-name) (`play {}`), only the BVC apps and mods trust the certificate. `curl` and browsers report a certificate error even when the server works. Check the server log for the line `Play name assigned`, then sign in with the BVC app.
:::

If the response is not JSON, the problem is in the server, its network, or its certificate.

| Symptom | Cause |
|---|---|
| Connection refused | The server is not running, or the port is not published. |
| Timeout | Firewall or port forwarding. |
| Certificate error | See [Domains and certificates](/wiki/server/tls/). A self-signed certificate does not work. |
| 404 | A different service is listening on that address. |

### Default configuration

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
The default configuration (`play {}`) needs Bedrock Voice Chat 1.0.0-beta.30 or later.
:::

| Symptom | Cause |
|---|---|
| No `Play name assigned` line in the log | BVC cannot reach the server's TCP port from the internet. Open or forward it. Behind carrier-grade NAT, use a host with a public IP address. |
| The log says the address is private or wrong | BVC sees the server at a different IP address from the one players use. Set `address` in the `play` block to the server's public IP address. See [reachability](/wiki/server/tls/#reachability). |
| The server does not start | The server is older than 1.0.0-beta.30, or `address` is a private address or a hostname. |
| `play:` in YAML does nothing | Write `play: {}` with the braces. |
| A Bedrock Addon on another machine, or on Aternos, cannot connect | The Addon trusts only public certificates. Use your own domain. See [when you need a domain](/wiki/server/tls/#when-you-need-a-domain). |
| Players lost the server | The server got a new address. The log says so. Give your players the new address. |

## Play preflight

Before BVC gives a server a play name, the BVC registry connects to the server's TCP port from the internet. This check is the play preflight. The registry probes the port players dial: `server.port`, or `server.enrollment.port` when a proxy answers on a different port.

The server tries the preflight 3 times. After the third refusal it stops, and the server console shows the reason and a link to this page. Fix the cause, then restart the server. A registry that does not answer, or that asks the server to wait, does not count toward the 3 tries.

If voice chat does not start, run `/bvc status` in the server console. See [server status](/wiki/player/in-game-commands/java/#server-status).

### Nothing answered on the port

The registry could not open a connection to the server's TCP port, or the connection timed out.

1. Make sure that the server is running and that the port is the one in the message.
2. On a home network, forward the TCP port and the UDP port to this machine on the router.
3. Allow both ports in the machine's firewall.
4. On a hosting panel, allocate a second port to this server for BVC, and use it for both TCP and UDP.

### Another service answers on the port

The registry reached the port, but a different program answered. The router forwards the port to a different machine, or another program on this machine uses the port.

1. Find the program that uses the port, and stop it or move it.
2. Make sure that the router forwards the port to this machine.

### Behind CGNAT

The server's public address is in `100.64.0.0/10`. The network uses carrier-grade NAT, and port forwarding cannot work.

- Host the server on a machine with a public IP address.
- Or, ask your internet provider for a public IP address.

### The address is private

The address the registry saw, or the address in `server.tls.play.address`, is not a public address. Players on the internet cannot reach it.

- Remove `address` from the `play` block, so the registry uses the address it sees.
- Or, set `address` to the server's public IP address.

## 2. UDP port

HTTP uses TCP/28280. Voice uses QUIC on UDP/28280. If TCP is open and UDP is closed, sign-in works and HTTP checks pass, but nobody hears audio.

Make sure that UDP/28280 is published and reachable. Test it separately from TCP. In Docker, publish `-p 28280:28280/udp`.

When a client's network blocks UDP, the client sends voice over WebSocket on TCP/28280.

## 3. Addon position updates

```bash
curl -H "Authorization: Bearer <your token>" https://bvc.example.com:28280/api/position
```

If the response lists players, the game server, the Addon and BVC all work. If the list is empty, the game server does not send positions.

For BDS, set `content-log-console-output-enabled=true`. When the world loads, look for `[BVC] Connecting to:`. If the line is missing, the Addon is not running. Check Beta APIs, the world's pack list, and `permissions.json`.

The most common cause of an empty list is an `access_token` in the Addon that does not match `config.hcl`. BVC rejects each of these position updates without an error.

## 4. Whitelist

```bash
bvc whoami
bvc permission list -p <player> -g minecraft
```

A player can sign in only after they join your game server once, or after an admin adds them. See [players and permissions](/wiki/server/players-and-permissions/).

## Specific symptoms

**Sign-in works, but there is no audio.** The cause is usually a closed UDP port. Go back to step 2.

**Audio works for some players and not for others.** The networks of those players probably block UDP. Make sure that TCP/28280 is open for the WebSocket fallback.

**Everything worked, then stopped after a Minecraft update.** This affects only Realms and other hosts that use the no-net Addon. See [version support](/wiki/platforms/version-support/).

**Console players cannot connect.** The console and the device that runs BVC must be on the same network. In Minecraft, the session shows on the Worlds tab, not the Servers tab. See [console and mobile](/wiki/platforms/console-and-mobile/).

**All players were signed out at the same time.** The database that holds the mTLS certificate authority was lost or replaced. All client certificates are now invalid, and every player must sign in again. If you have a backup of the database, restore it.

**Audio gets worse as more players join.** The server needs more CPU. Add cores. Embedded mode on a shared host often causes this. Move BVC to its own machine.

**A player connects, then goes silent after a few minutes, again and again.** This usually happens on mobile data or behind carrier-grade NAT. The carrier closes the idle UDP mapping, and the player's device reconnects from a new port. QUIC permits only a few port changes for each connection. After that limit, the connection stays open but sends no audio.

The server sends a keepalive every 10 seconds. This is shorter than the carrier timeouts that are known. You cannot change the interval. If the problem continues, record the player's network type and open an issue.

## Debug logging

```hcl
log {
    level = "debug"
}
```

At `debug`, the server logs QUIC path and handshake details. Use it when connections open and then fail. The server writes many lines at this level. Set the level back to `info` when you are done.

## Reporting a problem

Include:

- The output of `/api/config`.
- Whether UDP/28280 is open.
- Whether `/api/position` returns data.
- How you run the server (Docker, bare metal, or embedded).
- What you already checked.

Report on [Discord](https://discord.gg/CdtchD5zxr) or open a [GitHub issue](https://github.com/Alaydriem/bedrock-voice-chat/issues).