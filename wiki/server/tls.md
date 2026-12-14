---
title: "Domains and certificates"
description: "The default configuration needs no domain. Use your own domain and certificate when your setup needs one."
source: https://www.bedrockvoicechat.com/wiki/server/tls/
---
Bedrock Voice Chat needs an address and a valid TLS certificate. The configuration in each [setup guide](/wiki/server/) gets both for you.

Use your own domain only when your setup needs one. See [when you need a domain](#when-you-need-a-domain).

:::danger
Self-signed certificates **will not work**. The app refuses the connection, and you cannot turn this check off.
:::

<a id="play-name"></a>

## Default configuration

:::note[Bedrock Voice Chat 1.0.0-beta.30 or later]
This setup needs Bedrock Voice Chat 1.0.0-beta.30 or later on the server and on the Java mod or plugin.
:::

```hcl
server {
    tls {
        play {}
    }
}
```

The empty block is a complete configuration. BVC gives the server an address, for example `quiet-otter-harbor-0420.play.bedrockvc.stream`, and a certificate for it. The certificate renews without a restart. You do not need a domain, a DNS provider, or an open port 80.

:::caution
In a YAML config, write `play: {}` with the braces. `play:` with nothing after it does nothing.
:::

To find the address, look in the server log for the line `Play name assigned`. The server keeps the same address after a restart. Players type the address. They do not need a port.

### Reachability

Before BVC gives an address, it connects to the server at its public IP address and TCP port. The port must be open from the internet.

- On a home network, forward the server's TCP port (`server.port`) and UDP voice port (`server.quic_port`) on the router.
- Behind carrier-grade NAT (`100.64.x.x`), BVC cannot connect and gives no address. Use a host with a public IP address.

If players reach the server at a different IP address from the one BVC sees, set it:

```hcl
server {
    tls {
        play {
            address = "<REPLACE_WITH_YOUR_IP>"
        }
    }
}
```

Use a public IP address. Do not use a hostname or a private address such as `192.168.x.x`. The server does not start with either.

### Address changes

- The server checks in every hour. If BVC is not available, the server continues to run with the certificate that it has.
- If the address is released, the server gets a new one. The log says so. Give your players the new address.
- You cannot choose the address. To use a name that you choose, use [your own domain](#your-own-domain).

### Environment variables

`BVC_PLAY=true` turns on the default configuration. `BVC_PLAY_ADDRESS` sets the IP address. See [environment variables](/wiki/reference/environment-variables/#play-name).

### Bedrock Addon on the same machine

When the Bedrock Addon runs on the same machine as BVC server, set `server.mod_loopback = true`. The Addon then connects to `http://127.0.0.1:<port>` and needs no certificate. See [Bedrock Dedicated Server](/wiki/server/bds/).

```hcl
server {
    mod_loopback = true

    tls {
        play {}
    }
}
```

## When you need a domain

| Setup | Default works | Use instead |
|---|---|---|
| Bedrock Addon on a different machine from BVC server | No | [Your own domain](#your-own-domain) |
| [Aternos](/wiki/server/aternos/) | No | [Your own domain](#your-own-domain) |
| You want a name that you choose | No | [Your own domain](#your-own-domain) |
| The server has no public IP address | No | [Your own domain](#your-own-domain), or [your own certificate](#your-own-certificate) |
| You already have a certificate | Not needed | [Your own certificate](#your-own-certificate) |

The Bedrock Addon sends positions through `@minecraft/server-net`. That module trusts only public certificate authorities, such as Let's Encrypt. The default certificate is trusted by the BVC apps and mods only.

## Your own domain

Use only one certificate source. If you configure more than one, the server does not start.

Point an `A` record for your BVC name at the server's IP address. In Cloudflare, set the record's proxy status to **DNS only**.

### ACME

BVC gets and renews a Let's Encrypt certificate. It uses a DNS record to prove that you control the domain (ACME DNS-01). You do not need to open port 80. BVC supports two DNS providers.

#### Cloudflare

```hcl
server {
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

:::caution[Use a scoped API token]
Create an API token on Cloudflare's **API Tokens** page. Limit it to one zone, with **DNS edit** permission. Do not use the global API key. It gives BVC control of your whole Cloudflare account.
:::

#### acme-dns

Use acme-dns when your DNS provider has no supported API, or when you do not want to give BVC credentials for your main DNS zone.

Add a CNAME that points your `_acme-challenge` record to the acme-dns server. BVC writes only to the acme-dns server. It does not change your DNS zone.

```hcl
server {
    tls {
        names = ["bvc.example.com"]

        acme {
            email      = "you@example.com"
            provider   = "acme-dns"
            server_url = "https://auth.acme-dns.io"
            username   = "${env.ACME_DNS_USERNAME}"
            password   = "${env.ACME_DNS_PASSWORD}"
            subdomain  = "${env.ACME_DNS_SUBDOMAIN}"
        }
    }
}
```

Register with the acme-dns server first. Registration gives you the username, the password, the subdomain, and the CNAME to add.

### Your own certificate

```hcl
server {
    tls {
        names       = ["bvc.example.com"]
        certificate = "/etc/bvc/fullchain.pem"
        key         = "/etc/bvc/privkey.pem"
    }
}
```

:::caution[Use the full chain]
Use `fullchain.pem`. A certificate without the intermediate certificate works on a computer that already has the intermediate cached. It fails on a new phone.
:::

If you use your own certificate files, replace them before they expire.

## Assigned hostname

Assigned hostnames give a server a name under `bedrockvc.stream` through a membership enrollment. They are in development. See [assigned hostnames](/wiki/server/enrollment/).