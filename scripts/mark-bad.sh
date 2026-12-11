#!/usr/bin/env bash
# mark-bad.sh VERSION...
#
# Marks launcher versions as known-bad in the live update manifest (releases/latest/update-v1.toml
# on viper-mods.com). Copies running one of them move to the newest good release for their channel
# at their next start, without a click (the only update that is applied without asking); none of
# them is offered again. The list is signed with the rest of the manifest.
#
#   1. fetches the live manifest straight from KV (hosting/kv.sh get) and checks its signature;
#   2. adds the versions (viper-release mark-bad, which refuses to mark a version it offers);
#   3. signs it with the release key from the Keychain (never printed) and verifies it;
#   4. uploads the .toml and the .sig together (releases/latest only);
#   5. fetches the live pair back and verifies it.
#
# VR names a viper-release binary (default: built from this checkout).
set -euo pipefail
cd "$(dirname "$0")/.."
[ $# -ge 1 ] || { sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
die() { echo "mark-bad.sh: $*" >&2; exit 1; }

if [ -z "${VR:-}" ]; then
  cargo build -q --release -p viper-release || die "cannot build viper-release"
  VR="$PWD/target/release/viper-release"
fi
[ -x "$VR" ] || die "no viper-release at $VR"
KEY="$(security find-generic-password -s viper-update-signing -w 2>/dev/null)" || die "no release key in the Keychain (viper-update-signing)"
[ -n "$KEY" ] || die "the Keychain release key is empty"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
hosting/kv.sh get releases/latest/update-v1.toml "$work/update-v1.toml" >/dev/null || die "cannot fetch the live manifest"
hosting/kv.sh get releases/latest/update-v1.toml.sig "$work/update-v1.toml.sig" >/dev/null || die "cannot fetch the live signature"
"$VR" verify "$work/update-v1.toml" || die "the live manifest does not verify: fix that first"
mkdir -p "$work/orig" && cp "$work/update-v1.toml" "$work/update-v1.toml.sig" "$work/orig/"

"$VR" mark-bad "$work/update-v1.toml" "$@" || die "mark-bad refused"
VIPER_SIGNING_KEY="$KEY" "$VR" sign "$work/update-v1.toml" >/dev/null || die "signing failed"
unset KEY
"$VR" verify "$work/update-v1.toml" || die "the new manifest does not verify; nothing uploaded"
grep '^bad' "$work/update-v1.toml"

hosting/kv.sh put releases/latest/update-v1.toml "$work/update-v1.toml" >/dev/null || die "upload of the manifest failed"
if ! hosting/kv.sh put releases/latest/update-v1.toml.sig "$work/update-v1.toml.sig" >/dev/null; then
  # A manifest without its signature is refused by every copy: put the original pair back.
  hosting/kv.sh put releases/latest/update-v1.toml "$work/orig/update-v1.toml" >/dev/null &&
    hosting/kv.sh put releases/latest/update-v1.toml.sig "$work/orig/update-v1.toml.sig" >/dev/null &&
    die "the signature upload failed; the original manifest and signature are back (nothing changed)"
  die "the signature upload failed AND restoring the original failed: re-run this script now"
fi

mkdir -p "$work/live"
hosting/kv.sh get releases/latest/update-v1.toml "$work/live/update-v1.toml" >/dev/null
hosting/kv.sh get releases/latest/update-v1.toml.sig "$work/live/update-v1.toml.sig" >/dev/null
"$VR" verify "$work/live/update-v1.toml" || die "the live pair does not verify!"
cmp -s "$work/live/update-v1.toml" "$work/update-v1.toml" || die "the live manifest is not the one uploaded"
echo "mark-bad.sh: live releases/latest/update-v1.toml now lists $(grep '^bad' "$work/update-v1.toml")"
