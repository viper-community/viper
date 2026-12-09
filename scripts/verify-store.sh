#!/usr/bin/env bash
# Verify live viper-mods.com catalog integrity, Ed25519 signature, and store-v1.toml sync.
#
# Checks:
#   1. Fetches live mods.json, releases/latest/store-v1.toml, and store-v1.toml.sig (cache-busted).
#   2. Verifies the Ed25519 signature of store-v1.toml via ./target/release/viper-release verify.
#   3. Verifies EVERY mod in mods.json (official + community) returns HTTP 200 with exact size & sha256.
#   4. Verifies EVERY mod in mods.json matches store-v1.toml (version, size, sha256) with no drift.
#
# Exit codes:
#   0  All checks passed.
#   1  Signature invalid, download error, or DLL size/sha256 mismatch.
#   2  STORE_INDEX_DRIFT (mods.json and store-v1.toml are out of sync; run with --fix to re-sign).
#
# Usage:
#   ./scripts/verify-store.sh [--fix] [--base-url https://viper-mods.com]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$ROOT"

BASE_URL="${VIPER_STORE_BASE_URL:-https://viper-mods.com}"
FIX=0

die() { echo "verify-store.sh: $*" >&2; exit 1; }
log() { printf '\n==> %s\n' "$*"; }

while [ $# -gt 0 ]; do
  case "$1" in
    --fix) FIX=1 ;;
    --base-url)
      [ $# -ge 2 ] || die "--base-url requires a value"
      BASE_URL="${2%/}"
      shift
      ;;
    -h|--help)
      sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

VR="${VIPER_RELEASE_BIN:-$ROOT/target/release/viper-release}"
if [ ! -x "$VR" ]; then
  log "Building viper-release"
  cargo build --release -p viper-release
fi

run_verify() {
  local stage
  stage="$(mktemp -d)"
  # Clean up on function return
  trap 'rm -rf "$stage"' RETURN

  local bust
  bust="$(date +%s)-$$"

  log "Fetching live catalog & signed store index from $BASE_URL"
  curl -fsSL --max-time 30 -o "$stage/mods.json" "$BASE_URL/mods.json?t=$bust"
  curl -fsSL --max-time 30 -o "$stage/store-v1.toml" "$BASE_URL/releases/latest/store-v1.toml?t=$bust"
  curl -fsSL --max-time 30 -o "$stage/store-v1.toml.sig" "$BASE_URL/releases/latest/store-v1.toml.sig?t=$bust"

  log "Verifying Ed25519 signature on store-v1.toml"
  "$VR" verify "$stage/store-v1.toml"

  log "Verifying live mod downloads and store-v1.toml parity"
  local py_rc=0
  python3 - "$stage/mods.json" "$stage/store-v1.toml" "$stage" <<'PY' || py_rc=$?
import hashlib, json, os, subprocess, sys, tomllib

mods_json_path, store_toml_path, stage_dir = sys.argv[1], sys.argv[2], sys.argv[3]

catalog = json.loads(open(mods_json_path, "r", encoding="utf-8").read())
mods = catalog.get("mods", [])
if not mods:
    print("ERROR: mods.json contains no mods", file=sys.stderr)
    sys.exit(1)

store_doc = tomllib.loads(open(store_toml_path, "r", encoding="utf-8").read())
store_mods_list = store_doc.get("mod", [])
store_by_id = {}
duplicate_store_ids = []
for sm in store_mods_list:
    sid = (sm.get("id") or "").strip()
    if sid in store_by_id:
        duplicate_store_ids.append(sid)
    store_by_id[sid] = sm

download_errors = []
drift_errors = []
if duplicate_store_ids:
    drift_errors.append(f"duplicate mod ids in store-v1.toml: {', '.join(duplicate_store_ids)}")

total = len(mods)
catalog_ids = set()

for idx, m in enumerate(mods, 1):
    mid = (m.get("id") or "").strip()
    version = (m.get("version") or "").strip()
    url = (m.get("url") or "").strip()
    expected_sha = (m.get("sha256") or "").strip().lower()
    expected_size = int(m.get("size") or 0)
    catalog_ids.add(mid)

    if not mid or not version or not url or len(expected_sha) != 64 or expected_size <= 0:
        download_errors.append(
            f"{mid or '<missing-id>'}: incomplete metadata in mods.json "
            f"(version={version!r}, url={url!r}, size={expected_size}, sha256_len={len(expected_sha)})"
        )
        continue

    out_path = os.path.join(stage_dir, f"mod-{idx}.bin")
    proc = subprocess.run(
        ["curl", "-sSL", "--max-time", "30", "-o", out_path, "-w", "%{http_code}", url],
        capture_output=True,
        text=True,
    )
    http_code = proc.stdout.strip()
    if proc.returncode != 0 or http_code != "200":
        err_detail = proc.stderr.strip() or f"HTTP {http_code}"
        download_errors.append(f"{mid} v{version}: GET {url} failed ({err_detail})")
        continue

    blob = open(out_path, "rb").read()
    os.remove(out_path)
    got_size = len(blob)
    got_sha = hashlib.sha256(blob).hexdigest()

    if got_size != expected_size or got_sha != expected_sha:
        download_errors.append(
            f"{mid} v{version}: blob mismatch at {url} "
            f"(expected size={expected_size} sha={expected_sha[:12]}.., "
            f"got size={got_size} sha={got_sha[:12]}..)"
        )
        continue

    # Check store-v1.toml parity
    sm = store_by_id.get(mid)
    if sm is None:
        drift_errors.append(f"{mid} v{version}: missing from store-v1.toml")
        status = "DRIFT"
    else:
        sm_ver = str(sm.get("version") or "").strip()
        sm_size = int(sm.get("size") or 0)
        sm_sha = str(sm.get("sha256") or "").strip().lower()
        mismatches = []
        if sm_ver != version:
            mismatches.append(f"version mods.json={version} vs store={sm_ver}")
        if sm_size != expected_size:
            mismatches.append(f"size mods.json={expected_size} vs store={sm_size}")
        if sm_sha != expected_sha:
            mismatches.append(f"sha256 mods.json={expected_sha[:12]}.. vs store={sm_sha[:12]}..")
        if mismatches:
            drift_errors.append(f"{mid}: " + "; ".join(mismatches))
            status = "DRIFT"
        else:
            status = "OK"

    print(f"  [{idx:2d}/{total}] {status:5s} {mid:28s} v{version:12s} ({got_size} bytes, {got_sha[:12]}..)")

for sid in sorted(store_by_id.keys()):
    if sid not in catalog_ids:
        drift_errors.append(f"{sid}: present in store-v1.toml but missing from mods.json")

if download_errors:
    print("\nINTEGRITY CHECK FAILED:", file=sys.stderr)
    for e in download_errors:
        print(f"  - {e}", file=sys.stderr)
    if drift_errors:
        print("\nSTORE_INDEX_DRIFT (also detected):", file=sys.stderr)
        for e in drift_errors:
            print(f"  - {e}", file=sys.stderr)
    sys.exit(1)

if drift_errors:
    print("\nSTORE_INDEX_DRIFT:", file=sys.stderr)
    for e in drift_errors:
        print(f"  - {e}", file=sys.stderr)
    print(
        "\nRun './scripts/verify-store.sh --fix' or './scripts/publish-store-index.sh --from-kv' to re-sign store-v1.toml.",
        file=sys.stderr,
    )
    sys.exit(2)

print(f"\nALL {total}/{total} MODS + Ed25519 SIGNATURE + store-v1.toml PARITY VERIFIED OK!")
PY
  return "$py_rc"
}

rc=0
run_verify || rc=$?

if [ "$rc" -eq 2 ] && [ "$FIX" -eq 1 ]; then
  log "STORE_INDEX_DRIFT detected with --fix: running ./scripts/publish-store-index.sh --from-kv"
  "$ROOT/scripts/publish-store-index.sh" --from-kv
  log "Re-running store verification after re-sign"
  run_verify
  exit 0
fi

exit "$rc"
