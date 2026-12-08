#!/usr/bin/env bash
# Runs bench-in-container.sh directly on a WSL (or any Linux) host, without LXD.
# Must run as root: the bench script owns /root/bin and /root/bench.
#
#   sudo ./wsl_drive.sh <bvc-server binary> [broadcast binary]
#
# MODE, SHAPES, MERS, WINDOW, FRAME_MS, P, S, TRACE_SECS and BATCH_WAIT_MICROS pass
# through to the bench script, as lxd_drive.py does. BVC_CA names the directory
# holding ca.crt and ca.key (default server/server/certificates); the bench script
# signs the server certificate with openssl, so the CA must be one the host's openssl
# can load. BVC_CURL_BIN names a curl linked against OpenSSL 3.5 or newer, which the
# server's ML-DSA certificate requires.
#
# DIAL9_* variables are applied to the `server` process only. The bench script also
# runs the binary for `admin generate-code`; those short-lived processes would
# otherwise each write a trace of their own into the same directory.
set -euo pipefail

[ "$(id -u)" = 0 ] || { echo "FATAL: run as root (the bench script uses /root)"; exit 1; }
[ $# -ge 1 ] || { echo "usage: $0 <bvc-server> [broadcast]"; exit 1; }

HERE=$(cd "$(dirname "$0")" && pwd)
SERVER_BIN=$1
BROADCAST_BIN=${2:-${BVC_BROADCAST_BIN:-}}
CA=${BVC_CA:-server/server/certificates}

for f in "$SERVER_BIN" "$BROADCAST_BIN" "$CA/ca.crt" "$CA/ca.key" "$HERE/bench-in-container.sh"; do
  [ -n "$f" ] && [ -e "$f" ] || { echo "FATAL: missing ${f:-broadcast binary}"; exit 1; }
done

mkdir -p /root/bin
rm -f /root/bin/bvc-server /root/bin/bvc-server.bin
install -m 0755 "$BROADCAST_BIN" /root/bin/broadcast
install -m 0644 "$CA/ca.crt" /root/bin/ca.crt
install -m 0600 "$CA/ca.key" /root/bin/ca.key
tr -d '\r' < "$HERE/bench-in-container.sh" > /root/bench.sh
rm -f /root/bin/curl
if [ -n "${BVC_CURL_BIN:-}" ]; then
  install -m 0755 "$BVC_CURL_BIN" /root/bin/curl
fi

DIAL9_VARS=$(env | grep '^DIAL9_' || true)
if [ -n "$DIAL9_VARS" ]; then
  install -m 0755 "$SERVER_BIN" /root/bin/bvc-server.bin
  {
    echo '#!/bin/sh'
    echo 'if [ "$1" = server ]; then'
    printf '%s\n' "$DIAL9_VARS" | while IFS= read -r kv; do
      printf '  export %q\n' "$kv"
    done
    echo 'fi'
    echo 'exec /root/bin/bvc-server.bin "$@"'
  } > /root/bin/bvc-server
  chmod 0755 /root/bin/bvc-server
  # Keep the variables out of the bench script's own environment.
  for kv in $DIAL9_VARS; do unset "${kv%%=*}"; done
else
  install -m 0755 "$SERVER_BIN" /root/bin/bvc-server
fi

echo "== server: $(sha256sum "$SERVER_BIN" | cut -c1-16) $SERVER_BIN"
echo "== broadcast: $(sha256sum "$BROADCAST_BIN" | cut -c1-16) $BROADCAST_BIN"
[ -n "$DIAL9_VARS" ] && echo "== dial9: $(printf '%s ' $DIAL9_VARS)"

export HOME=/root
cd /root
exec bash /root/bench.sh
