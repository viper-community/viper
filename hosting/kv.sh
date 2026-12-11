#!/usr/bin/env bash
# Local wrapper for the server's KV store.
#   hosting/kv.sh put <key> <file> | get <key> [out] | delete <key> | list [prefix]
#   hosting/kv.sh put-if <key> <file> <guard-key> <sha256>
#       put only while <guard-key> still holds bytes with that SHA-256 (exit 3 otherwise)
set -euo pipefail
HOST="${VIPER_HOST:-adrohqnt@is1.flokinet.is}"
KEY="${VIPER_SSH_KEY:-$HOME/.ssh/viper_flokinet}"
# Every remote command runs under a hard time limit, and ssh gives up on a stalled connection:
# hung kv-cli runs once piled up on the host until the account ran out of processes (2026-12-10/11).
KV_TIMEOUT="${VIPER_KV_TIMEOUT:-600}"
RUN="cd ~/viper-hosting && timeout -k 10 $KV_TIMEOUT ~/nodevenv/viper-hosting/24/bin/node --no-warnings kv-cli.mjs"
SSH_OPTS=(-o BatchMode=yes -o ConnectTimeout=20 -o ServerAliveInterval=15 -o ServerAliveCountMax=4)
q() { printf '%q' "$1"; }
case "${1:-}" in
  put|put-if)
    key_norm="${2#/}"
    case "$key_norm" in
      mods.json|store-v1.toml|store-v1.toml.sig|releases/latest/store-v1.toml|releases/latest/store-v1.toml.sig)
        if [ "${VIPER_SIGNED_PUBLISH:-0}" != "1" ]; then
          cat >&2 <<EOF
ERROR: direct 'hosting/kv.sh put $2' is blocked to prevent unsigned/drifted catalog writes.
  - To publish or update a mod (official or community): ./scripts/publish-mod.sh --id <id> --version <ver> --dll <path> ...
  - To regenerate & sign store-v1.toml (+ .sig):       ./scripts/publish-store-index.sh
(Only those scripts may write '$key_norm' with VIPER_SIGNED_PUBLISH=1.)
EOF
          exit 1
        fi
        ;;
    esac
    if [ "$1" = put-if ]; then
      ssh -i "$KEY" "${SSH_OPTS[@]}" "$HOST" "$RUN put-if $(q "$2") $(q "$4") $(q "$5")" < "$3"
    else
      ssh -i "$KEY" "${SSH_OPTS[@]}" "$HOST" "$RUN put $(q "$2")" < "$3"
    fi
    ;;
  get) if [ -n "${3:-}" ]; then ssh -i "$KEY" "${SSH_OPTS[@]}" "$HOST" "$RUN get $(q "$2")" > "$3"; else ssh -i "$KEY" "${SSH_OPTS[@]}" "$HOST" "$RUN get $(q "$2")"; fi ;;
  delete) ssh -i "$KEY" "${SSH_OPTS[@]}" "$HOST" "$RUN delete $(q "$2")" ;;
  list) ssh -i "$KEY" "${SSH_OPTS[@]}" "$HOST" "$RUN list $(q "${2:-}")" ;;
  *) echo "usage: $0 put <key> <file> | put-if <key> <file> <guard-key> <sha256> | get <key> [out] | delete <key> | list [prefix]" >&2; exit 1 ;;
esac
