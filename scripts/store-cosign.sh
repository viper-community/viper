#!/usr/bin/env bash
# Adds a release-key signature line to a store index the marketplace server signed with the
# store-only key, so launchers older than keys/store.pub keep accepting new indexes, and copies
# the result to the GitLab, Codeberg and GitHub releases (launchers read the index from GitLab
# first). Runs on the maintainer's machine from a launchd job every couple of minutes; the
# release key never leaves the Keychain.
#
# Before it co-signs, it checks:
#   * the index on viper-mods.com verifies with the store key and parses as a store index;
#   * both KV copies (store-v1.toml, releases/latest/store-v1.toml) are the same document;
#   * every DLL whose entry changed since the index last mirrored to GitLab downloads with the
#     listed size and SHA-256 and passes scripts/pe-check.py --strict.
# Then it writes the two-line .sig back only while the document is unchanged (kv.sh put-if),
# so it never pairs a signature with a newer index.
#
# Usage: ./scripts/store-cosign.sh [--dry-run]
# Environment:
#   VIPER_SIGNING_KEY     release key (default: macOS Keychain "viper-update-signing")
#   VIPER_RELEASE_BIN     a viper-release that knows keys/store.pub (default: target/release/viper-release)
#   VIPER_STORE_BASE_URL  default https://viper-mods.com
#   STORE_COSIGN_TEST_PREFIX  read the index from <prefix>store-v1.toml etc. instead (testing; implies --dry-run)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$ROOT"
BASE_URL="${VIPER_STORE_BASE_URL:-https://viper-mods.com}"
GITLAB_INDEX="https://gitlab.com/viper-mods-group/viper/-/releases/permalink/latest/downloads/store-v1.toml"
DRY_RUN=0
[ "${1:-}" = "--dry-run" ] && DRY_RUN=1
P="${STORE_COSIGN_TEST_PREFIX:-}"
[ -n "$P" ] && DRY_RUN=1

die() { echo "store-cosign: $*" >&2; exit 1; }
log() { echo "store-cosign: $*"; }

VR="${VIPER_RELEASE_BIN:-$ROOT/target/release/viper-release}"
[ -x "$VR" ] || die "no viper-release at $VR (build it, or set VIPER_RELEASE_BIN)"
"$VR" --help | grep -q "store-only" || die "$VR predates keys/store.pub; rebuild it"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

# 1. The live document and signature, straight from the KV store.
"$ROOT/hosting/kv.sh" get "${P}store-v1.toml" "$STAGE/store-v1.toml"
"$ROOT/hosting/kv.sh" get "${P}store-v1.toml.sig" "$STAGE/store-v1.toml.sig"
"$ROOT/hosting/kv.sh" get "${P}releases/latest/store-v1.toml" "$STAGE/rl.toml"
cmp -s "$STAGE/store-v1.toml" "$STAGE/rl.toml" || die "store-v1.toml and releases/latest/store-v1.toml differ; run scripts/verify-store.sh"
DOC_SHA="$(shasum -a 256 "$STAGE/store-v1.toml" | cut -c1-64)"

# 2. Which keys signed it: one line per key; is there a release-key line yet?
cat > "$STAGE/sigkeys.mjs" <<'JS'
import fs from "node:fs";
import { createPublicKey, verify } from "node:crypto";
const [doc, sig, rel, sto] = process.argv.slice(2).map((f) => fs.readFileSync(f));
const keys = (b) => b.toString().split("\n").map((l) => l.split("#")[0].trim()).filter(Boolean)
  .map((h) => createPublicKey({ key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), Buffer.from(h, "hex")]), format: "der", type: "spki" }));
const lines = sig.toString().split("\n").map((l) => l.trim()).filter((l) => /^[0-9a-f]{128}$/i.test(l)).map((l) => Buffer.from(l, "hex"));
const by = (ks) => lines.some((s) => ks.some((k) => verify(null, doc, k, s))) ? 1 : 0;
console.log(by(keys(rel)), by(keys(sto)));
JS
KEYS_OUT="$(node "$STAGE/sigkeys.mjs" "$STAGE/store-v1.toml" "$STAGE/store-v1.toml.sig" keys/update.pub keys/store.pub)" || die "cannot check the signature lines"
has_release_line="${KEYS_OUT% *}"
store_line_ok="${KEYS_OUT#* }"
case "$KEYS_OUT" in [01]\ [01]) ;; *) die "unexpected signature check output: $KEYS_OUT" ;; esac

# 3. Mirrors: GitLab is what launchers read first.
curl -fsSL --max-time 30 -o "$STAGE/gitlab.toml" "$GITLAB_INDEX" 2>/dev/null || : > "$STAGE/gitlab.toml"
if [ "$has_release_line" = 1 ]; then
  if cmp -s "$STAGE/store-v1.toml" "$STAGE/gitlab.toml"; then
    exit 0 # nothing new
  fi
  log "index already co-signed; mirroring (serial $(sed -n 's/^serial = //p' "$STAGE/store-v1.toml" | head -1))"
  [ "$DRY_RUN" = 1 ] && exit 0
  mkdir -p "$STAGE/m" && cp "$STAGE/store-v1.toml" "$STAGE/m/store-v1.toml" && cp "$STAGE/store-v1.toml.sig" "$STAGE/m/store-v1.toml.sig"
  VIPER_RELEASE_BIN="$VR" "$ROOT/scripts/publish-store-index.sh" --mirror-from "$STAGE/m"
  exit 0
fi
[ "$store_line_ok" = 1 ] || die "the live store index has no valid signature line"
log "new store-key index (serial $(sed -n 's/^serial = //p' "$STAGE/store-v1.toml" | head -1)); checking changed mods"

# 4. Changed entries since the last mirrored index: download and PE-check them.
python3 - "$STAGE/store-v1.toml" "$STAGE/gitlab.toml" "$STAGE" "$ROOT/scripts/pe-check.py" <<'PY'
import hashlib, subprocess, sys, tomllib, os
new = tomllib.load(open(sys.argv[1], "rb"))
try:
    old = tomllib.load(open(sys.argv[2], "rb"))
except Exception:
    old = {"mod": []}
before = {m["id"]: m for m in old.get("mod", [])}
changed = [m for m in new.get("mod", []) if before.get(m["id"], {}).get("sha256") != m["sha256"]]
if len(changed) > 10:
    sys.exit(f"{len(changed)} entries changed at once; co-sign by hand after checking (scripts/publish-store-index.sh)")
for m in changed:
    out = os.path.join(sys.argv[3], "dl.bin")
    subprocess.run(["curl", "-fsSL", "--max-time", "60", "-o", out, m["url"]], check=True)
    blob = open(out, "rb").read()
    if len(blob) != m["size"] or hashlib.sha256(blob).hexdigest() != m["sha256"]:
        sys.exit(f"{m['id']} v{m['version']}: download does not match the index")
    r = subprocess.run(["python3", sys.argv[4], "--strict", out], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"{m['id']} v{m['version']}: {r.stderr.strip() or r.stdout.strip()}")
    print(f"store-cosign:   ok {m['id']} v{m['version']}")
PY

# 5. Release-key line, appended to the store-key line(s).
if [ -z "${VIPER_SIGNING_KEY:-}" ] && command -v security >/dev/null 2>&1; then
  VIPER_SIGNING_KEY="$(security find-generic-password -s viper-update-signing -w 2>/dev/null || true)"
fi
[ -n "${VIPER_SIGNING_KEY:-}" ] || die "no release key (Keychain viper-update-signing)"
mkdir -p "$STAGE/r"
cp "$STAGE/store-v1.toml" "$STAGE/r/store-v1.toml"
VIPER_SIGNING_KEY="$VIPER_SIGNING_KEY" "$VR" sign "$STAGE/r/store-v1.toml" >/dev/null 2>&1 || die "viper-release sign failed"
unset VIPER_SIGNING_KEY
cat "$STAGE/store-v1.toml.sig" "$STAGE/r/store-v1.toml.sig" | grep -v '^[[:space:]]*$' > "$STAGE/r/combined.sig"
mv "$STAGE/r/combined.sig" "$STAGE/r/store-v1.toml.sig"
"$VR" verify "$STAGE/r/store-v1.toml" >/dev/null || die "the combined signature does not verify"
[ "$DRY_RUN" = 1 ] && { log "dry run: would write $(wc -l < "$STAGE/r/store-v1.toml.sig" | tr -d ' ') signature lines"; exit 0; }

# 6. Write back only while the document is the one we signed.
for k in store-v1.toml releases/latest/store-v1.toml; do
  if ! VIPER_SIGNED_PUBLISH=1 "$ROOT/hosting/kv.sh" put-if "$k.sig" "$STAGE/r/store-v1.toml.sig" "$k" "$DOC_SHA" >/dev/null; then
    die "$k changed while co-signing; the next run picks up the new one"
  fi
done
log "co-signed serial $(sed -n 's/^serial = //p' "$STAGE/store-v1.toml" | head -1)"

# 7. Mirrors.
VIPER_RELEASE_BIN="$VR" "$ROOT/scripts/publish-store-index.sh" --mirror-from "$STAGE/r"
