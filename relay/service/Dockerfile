# The BVC registry.
#
# An iroh endpoint that assigns hostnames to entitled members, answers address
# observations, and hands out enrollment tokens over HTTPS. It relays nothing: two
# peers that cannot reach each other directly do not connect.
#
# The binary is built on the runner and copied in, the same way the server image is
# assembled. Compiling here instead would need credentials for the private git
# dependency `common` carries — cargo loads that source while resolving the workspace
# even though this crate never compiles it — and a build container cannot see the ones
# the workflow sets up. It would also put arm64 under QEMU.

FROM debian:bookworm-slim

ARG TARGETARCH

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libcap2-bin \
 && groupadd --system --gid 10001 bvc-relay \
 && useradd --system --uid 10001 --gid 10001 --no-create-home --shell /usr/sbin/nologin bvc-relay \
 && rm -rf /var/lib/apt/lists/*

# The example config sets logger.path to /var/log/bvc-relay. The image runs as UID 10001,
# which cannot create that directory, so it is made here.
RUN mkdir -p /var/log/bvc-relay && chown 10001:10001 /var/log/bvc-relay

COPY binaries/${TARGETARCH}/bvc-relay-service /usr/local/bin/bvc-relay-service

# The file capability lets a non-root process bind 443. Compose `cap_add` does not do this
# for a non-root user, and under `network_mode: host` the container cannot lower
# `net.ipv4.ip_unprivileged_port_start`.
RUN setcap cap_net_bind_service=+ep /usr/local/bin/bvc-relay-service \
 && apt-get purge -y libcap2-bin \
 && apt-get autoremove -y

# The registry endpoint and the operator-facing HTTPS surface.
EXPOSE 443/tcp 28286/udp

# The play intermediate key is mounted from the host and must belong to this UID.
USER 10001:10001

ENTRYPOINT ["/usr/local/bin/bvc-relay-service"]
CMD ["/etc/bvc-relay/config.hcl"]
