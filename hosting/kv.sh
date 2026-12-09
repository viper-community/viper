#!/usr/bin/env bash
# Local wrapper for the server's KV store.
#   hosting/kv.sh put <key> <file> | get <key> [out] | delete <key> | list [prefix]
#   hosting/kv.sh put-if <key> <file> <guard-key> <sha256>
#       put only while <guard-key> still holds bytes with that SHA-256 (exit 3 otherwise)
set -euo pipefail
HOST="${VIPER_HOST:-adrohqnt@is1.flokinet.is}"
KEY="${VIPER_SSH_KEY:-$HOME/.ssh/viper_flokinet}"
RUN="cd ~/viper-hosting && ~/nodevenv/viper-hosting/24/bin/node --no-warnings kv-cli.mjs"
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
      ssh -i "$KEY" -o BatchMode=yes "$HOST" "$RUN put-if $(q "$2") $(q "$4") $(q "$5")" < "$3"
    else
      ssh -i "$KEY" -o BatchMode=yes "$HOST" "$RUN put $(q "$2")" < "$3"
    fi
    ;;
  get) if [ -n "${3:-}" ]; then ssh -i "$KEY" -o BatchMode=yes "$HOST" "$RUN get $(q "$2")" > "$3"; else ssh -i "$KEY" -o BatchMode=yes "$HOST" "$RUN get $(q "$2")"; fi ;;
  delete) ssh -i "$KEY" -o BatchMode=yes "$HOST" "$RUN delete $(q "$2")" ;;
  list) ssh -i "$KEY" -o BatchMode=yes "$HOST" "$RUN list $(q "${2:-}")" ;;
  *) echo "usage: $0 put <key> <file> | put-if <key> <file> <guard-key> <sha256> | get <key> [out] | delete <key> | list [prefix]" >&2; exit 1 ;;
esac
