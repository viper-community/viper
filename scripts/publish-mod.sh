#!/usr/bin/env bash
# Atomic mod publish/update script for BOTH official and community VIper mods.
#
# This is the ONLY sanctioned way to publish or update a mod in viper-mods.com KV:
#   0. Requires the final source (--source, or the existing entry's) to be
#      https://github.com/<owner>/<repo>[/...]; otherwise nothing is uploaded.
#   1. Verifies PE invariants on --dll (x64 0x8664, ep=0, imports=0, tls=False, VIPER_LINK exported).
#   2. Computes exact size and SHA-256 directly from the DLL bytes on disk.
#   3. Uploads DLL (+ optional UI HTML and thumbnail) to viper-mods.com KV.
#   4. Updates or inserts the mod in mods.json, preserving existing ownerId/tags/author/description/source
#      and enforcing ?v=<version> cache-busters on url, uiUrl, and thumbnailUrl.
#   5. Uploads mods.json with VIPER_SIGNED_PUBLISH=1.
#   6. Regenerates, signs, and publishes store-v1.toml (+ .sig) via ./scripts/publish-store-index.sh.
#   7. Runs ./scripts/verify-store.sh and fails non-zero if anything mismatches.
#
# Usage:
#   ./scripts/publish-mod.sh --id <id> --version <ver> --dll <path> [options]
#
# Required:
#   --id <id>               Catalog mod id (e.g. default-mod, character-swap)
#   --version <ver>         Semver/version string (e.g. 0.2.31)
#   --dll <path>            Path to compiled x64 mod .dll on disk
#
# Optional:
#   --file <filename>       Target filename in mods/ (default: basename of --dll)
#   --ui <path>             Path to launcher UI HTML file (uploaded to ui/<stem>.ui.html)
#   --thumb <path>          Path to thumbnail image (uploaded to thumbnails/<id>.<ext>)
#   --name <name>           Display name
#   --author <author>       Author display name (preserves existing socials when updating)
#   --owner-id <ownerId>    Developer ownerId
#   --description <desc>    Mod description
#   --tags <t1,t2,...>      Comma-separated tags
#   --source <url>          Source URL, must be https://github.com/<owner>/<repo>[/...]
#                           (required unless the existing entry already has one)
#   --license <license>     License identifier (e.g. LGPL-2.1-or-later, MIT)
#   --abi <int>             VIper ABI version (default: existing or 2)
#   --min-viper-version <v> Minimum VIper launcher version
#   --dry-run               Run PE checks and print resulting mods.json entry without uploading
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$ROOT"

BASE_URL="${VIPER_STORE_BASE_URL:-https://viper-mods.com}"

MOD_ID=""
MOD_VERSION=""
DLL_PATH=""
FILE_NAME=""
UI_PATH=""
THUMB_PATH=""
MOD_NAME=""
HAS_NAME=0
MOD_AUTHOR=""
HAS_AUTHOR=0
MOD_OWNER_ID=""
HAS_OWNER_ID=0
MOD_DESCRIPTION=""
HAS_DESCRIPTION=0
MOD_TAGS=""
HAS_TAGS=0
MOD_SOURCE=""
HAS_SOURCE=0
MOD_LICENSE=""
HAS_LICENSE=0
MOD_ABI=""
HAS_ABI=0
MOD_MIN_VIPER=""
HAS_MIN_VIPER=0
MOD_WARNING=""
HAS_WARNING=0
DRY_RUN=0

die() { echo "publish-mod.sh: $*" >&2; exit 1; }
log() { printf '\n==> %s\n' "$*"; }

need_arg() {
  [ $# -ge 2 ] || die "$1 requires a value"
}

while [ $# -gt 0 ]; do
  case "$1" in
    --id) need_arg "$@"; MOD_ID="$2"; shift ;;
    --version) need_arg "$@"; MOD_VERSION="$2"; shift ;;
    --dll) need_arg "$@"; DLL_PATH="$2"; shift ;;
    --file) need_arg "$@"; FILE_NAME="$2"; shift ;;
    --ui) need_arg "$@"; UI_PATH="$2"; shift ;;
    --thumb) need_arg "$@"; THUMB_PATH="$2"; shift ;;
    --name) need_arg "$@"; MOD_NAME="$2"; HAS_NAME=1; shift ;;
    --author) need_arg "$@"; MOD_AUTHOR="$2"; HAS_AUTHOR=1; shift ;;
    --owner-id) need_arg "$@"; MOD_OWNER_ID="$2"; HAS_OWNER_ID=1; shift ;;
    --description) need_arg "$@"; MOD_DESCRIPTION="$2"; HAS_DESCRIPTION=1; shift ;;
    --tags) need_arg "$@"; MOD_TAGS="$2"; HAS_TAGS=1; shift ;;
    --source) need_arg "$@"; MOD_SOURCE="$2"; HAS_SOURCE=1; shift ;;
    --license) need_arg "$@"; MOD_LICENSE="$2"; HAS_LICENSE=1; shift ;;
    --abi) need_arg "$@"; MOD_ABI="$2"; HAS_ABI=1; shift ;;
    --min-viper-version) need_arg "$@"; MOD_MIN_VIPER="$2"; HAS_MIN_VIPER=1; shift ;;
    --warning) need_arg "$@"; MOD_WARNING="$2"; HAS_WARNING=1; shift ;;
    --dry-run) DRY_RUN=1 ;;
    -h|--help)
      sed -n '2,38p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

[ -n "$MOD_ID" ] || die "missing required flag: --id"
[ -n "$MOD_VERSION" ] || die "missing required flag: --version"
[ -n "$DLL_PATH" ] || die "missing required flag: --dll"
[ -f "$DLL_PATH" ] || die "DLL not found: $DLL_PATH"

if [ -n "$UI_PATH" ] && [ ! -f "$UI_PATH" ]; then
  die "UI file not found: $UI_PATH"
fi
if [ -n "$THUMB_PATH" ] && [ ! -f "$THUMB_PATH" ]; then
  die "Thumbnail file not found: $THUMB_PATH"
fi

if [ -z "$FILE_NAME" ]; then
  FILE_NAME="$(basename "$DLL_PATH")"
fi
case "$FILE_NAME" in
  *.dll|*.DLL) ;;
  *) die "--file must end with .dll (got: $FILE_NAME)" ;;
esac
case "$FILE_NAME" in
  */*|*..*) die "invalid --file name: $FILE_NAME" ;;
esac

# 1. Verify PE invariants on --dll (x64 0x8664, ep=0, imports=0, tls=False, VIPER_LINK exported).
log "Verifying PE invariants on $DLL_PATH"
python3 - "$DLL_PATH" <<'PY'
import struct, sys

dll_path = sys.argv[1]
data = open(dll_path, "rb").read()

if len(data) < 0x40 or data[:2] != b"MZ":
    sys.exit(f"PE check failed ({dll_path}): missing MZ header")

pe_off = struct.unpack_from("<I", data, 0x3C)[0]
if pe_off + 24 > len(data) or data[pe_off:pe_off + 4] != b"PE\x00\x00":
    sys.exit(f"PE check failed ({dll_path}): missing PE\\0\\0 signature")

machine, num_sections, _, _, _, opt_hdr_size, _ = struct.unpack_from("<HHIIIHH", data, pe_off + 4)
if machine != 0x8664:
    sys.exit(f"PE check failed ({dll_path}): expected x64 machine 0x8664, got 0x{machine:04x}")

opt_off = pe_off + 24
if opt_off + 112 > len(data):
    sys.exit(f"PE check failed ({dll_path}): truncated optional header")

magic = struct.unpack_from("<H", data, opt_off)[0]
if magic != 0x20B:
    sys.exit(f"PE check failed ({dll_path}): expected PE32+ magic 0x20b, got 0x{magic:x}")

ep = struct.unpack_from("<I", data, opt_off + 16)[0]
if ep != 0:
    sys.exit(f"PE check failed ({dll_path}): expected AddressOfEntryPoint == 0, got 0x{ep:x}")

num_rva_sizes = struct.unpack_from("<I", data, opt_off + 108)[0]
dd_off = opt_off + 112

def data_dir(idx):
    if idx >= num_rva_sizes:
        return (0, 0)
    off = dd_off + idx * 8
    if off + 8 > len(data):
        return (0, 0)
    return struct.unpack_from("<II", data, off)

exp_rva, exp_size = data_dir(0)
imp_rva, imp_size = data_dir(1)
tls_rva, tls_size = data_dir(9)

if imp_rva != 0 or imp_size != 0:
    sys.exit(f"PE check failed ({dll_path}): expected imports=0, got rva=0x{imp_rva:x} size={imp_size}")

if tls_rva != 0 or tls_size != 0:
    sys.exit(f"PE check failed ({dll_path}): expected tls=False (0,0), got rva=0x{tls_rva:x} size={tls_size}")

sec_off = opt_off + opt_hdr_size
sections = []
for i in range(num_sections):
    s = sec_off + i * 40
    if s + 40 > len(data):
        break
    vsize, vaddr, raw_size, raw_ptr = struct.unpack_from("<IIII", data, s + 8)
    sections.append((vaddr, max(vsize, raw_size), raw_ptr, raw_size))

def rva_to_off(rva):
    for vaddr, span, raw_ptr, raw_size in sections:
        if vaddr <= rva < vaddr + span:
            off = raw_ptr + (rva - vaddr)
            if off < len(data):
                return off
    return None

exports = set()
if exp_rva and exp_size:
    eo = rva_to_off(exp_rva)
    if eo is None or eo + 40 > len(data):
        sys.exit(f"PE check failed ({dll_path}): unreadable export directory at RVA 0x{exp_rva:x}")
    num_names = struct.unpack_from("<I", data, eo + 24)[0]
    names_rva = struct.unpack_from("<I", data, eo + 32)[0]
    names_off = rva_to_off(names_rva)
    if names_off is None:
        sys.exit(f"PE check failed ({dll_path}): unreadable export names table")
    for i in range(num_names):
        nrva = struct.unpack_from("<I", data, names_off + i * 4)[0]
        noff = rva_to_off(nrva)
        if noff is None:
            continue
        end = data.find(b"\x00", noff)
        if end != -1:
            exports.add(data[noff:end].decode("ascii", errors="replace"))

if "VIPER_LINK" not in exports:
    sys.exit(f"PE check failed ({dll_path}): required export 'VIPER_LINK' not found (exports={sorted(exports)})")

print(f"  PE OK: machine=0x{machine:04x}, ep=0, imports=0, tls=False, VIPER_LINK exported ({len(exports)} exports)")
PY

# 2. Compute exact size and SHA-256 from bytes on disk.
DLL_SIZE="$(wc -c < "$DLL_PATH" | tr -d '[:space:]')"
DLL_SHA256="$(shasum -a 256 "$DLL_PATH" | awk '{print $1}' | tr '[:upper:]' '[:lower:]')"
echo "  size=$DLL_SIZE bytes"
echo "  sha256=$DLL_SHA256"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

UI_KEY=""
if [ -n "$UI_PATH" ]; then
  STEM="${FILE_NAME%.*}"
  UI_KEY="ui/${STEM}.ui.html"
fi

THUMB_KEY=""
if [ -n "$THUMB_PATH" ]; then
  THUMB_EXT="$(printf '%s' "$THUMB_PATH" | awk -F. '{print tolower($NF)}')"
  case "$THUMB_EXT" in
    png|jpg|jpeg|webp|gif) ;;
    *) THUMB_EXT="png" ;;
  esac
  THUMB_KEY="thumbnails/${MOD_ID}.${THUMB_EXT}"
fi

# 3. Fetch current mods.json from KV and compute the updated entry (before any upload, so a
#    rejected entry uploads nothing).
log "Fetching current mods.json from KV"
if ! "$ROOT/hosting/kv.sh" get mods.json "$STAGE/mods.json" 2>/dev/null || [ ! -s "$STAGE/mods.json" ]; then
  if [ "$DRY_RUN" = 1 ]; then
    echo "  (KV unreachable in dry-run, falling back to live $BASE_URL/mods.json)"
    curl -fsSL --max-time 30 -o "$STAGE/mods.json" "$BASE_URL/mods.json?t=$(date +%s)"
  else
    die "failed to fetch mods.json from KV"
  fi
fi

log "Updating mods.json entry for '$MOD_ID' v$MOD_VERSION"
python3 - "$STAGE/mods.json" "$STAGE/mods.updated.json" \
  "$BASE_URL" "$MOD_ID" "$MOD_VERSION" "$FILE_NAME" "$DLL_SIZE" "$DLL_SHA256" \
  "$UI_KEY" "$THUMB_KEY" \
  "$HAS_NAME" "$MOD_NAME" \
  "$HAS_AUTHOR" "$MOD_AUTHOR" \
  "$HAS_OWNER_ID" "$MOD_OWNER_ID" \
  "$HAS_DESCRIPTION" "$MOD_DESCRIPTION" \
  "$HAS_TAGS" "$MOD_TAGS" \
  "$HAS_SOURCE" "$MOD_SOURCE" \
  "$HAS_LICENSE" "$MOD_LICENSE" \
  "$HAS_ABI" "$MOD_ABI" \
  "$HAS_MIN_VIPER" "$MOD_MIN_VIPER" \
  "$HAS_WARNING" "$MOD_WARNING" <<'PY'
import json, re, sys, urllib.parse

(
    in_path, out_path,
    base_url, mod_id, version, file_name, size_s, sha256,
    ui_key, thumb_key,
    has_name, mod_name,
    has_author, mod_author,
    has_owner_id, mod_owner_id,
    has_desc, mod_desc,
    has_tags, mod_tags,
    has_source, mod_source,
    has_license, mod_license,
    has_abi, mod_abi,
    has_min_viper, mod_min_viper,
    has_warning, mod_warning,
) = sys.argv[1:]

size = int(size_s)
ver_q = urllib.parse.quote(version, safe="")

def with_v(url_str: str) -> str:
    base = url_str.split("?", 1)[0]
    return f"{base}?v={ver_q}"

catalog = json.loads(open(in_path, "r", encoding="utf-8").read())
if not isinstance(catalog, dict) or not isinstance(catalog.get("mods"), list):
    sys.exit("mods.json has invalid structure")

mods = catalog["mods"]
idx = next((i for i, m in enumerate(mods) if isinstance(m, dict) and m.get("id") == mod_id), None)
existing = dict(mods[idx]) if idx is not None else None

if existing is not None:
    entry = dict(existing)
    entry.pop("downloads", None)
    action = "updated"
else:
    entry = {
        "id": mod_id,
        "name": mod_id,
        "version": version,
        "author": {"name": "Unknown"},
        "description": "",
        "file": file_name,
        "url": "",
        "sha256": sha256,
        "size": size,
        "abi": 2,
        "source": "",
        "license": "",
    }
    action = "inserted"

# Always update exact version, file, url, sha256, size.
entry["id"] = mod_id
entry["version"] = version
entry["file"] = file_name
entry["url"] = with_v(f"{base_url}/mods/{file_name}")
entry["sha256"] = sha256
entry["size"] = size

# Optional overrides (preserving existing values when flags are omitted).
if has_name == "1":
    entry["name"] = mod_name
if has_author == "1":
    prev_author = entry.get("author")
    if isinstance(prev_author, dict):
        entry["author"] = {**prev_author, "name": mod_author}
    else:
        entry["author"] = {"name": mod_author}
if has_owner_id == "1":
    if mod_owner_id:
        entry["ownerId"] = mod_owner_id
    else:
        entry.pop("ownerId", None)
if has_desc == "1":
    entry["description"] = mod_desc
if has_tags == "1":
    parsed_tags = [t.strip() for t in mod_tags.split(",") if t.strip()]
    if parsed_tags:
        entry["tags"] = parsed_tags
    else:
        entry.pop("tags", None)
if has_source == "1":
    entry["source"] = mod_source
if has_license == "1":
    entry["license"] = mod_license
if has_abi == "1":
    entry["abi"] = int(mod_abi)
elif "abi" not in entry:
    entry["abi"] = 2
if has_min_viper == "1":
    if mod_min_viper:
        entry["minViperVersion"] = mod_min_viper
    else:
        entry.pop("minViperVersion", None)
if has_warning == "1":
    if mod_warning.strip():
        entry["warning"] = mod_warning.strip()
    else:
        entry.pop("warning", None)

# Cache-bust uiUrl and thumbnailUrl with ?v=<version>.
if ui_key:
    entry["uiUrl"] = with_v(f"{base_url}/{ui_key}")
elif entry.get("uiUrl"):
    entry["uiUrl"] = with_v(entry["uiUrl"])

if thumb_key:
    entry["thumbnailUrl"] = with_v(f"{base_url}/{thumb_key}")
elif entry.get("thumbnailUrl"):
    entry["thumbnailUrl"] = with_v(entry["thumbnailUrl"])

# Every store mod must link its source on GitHub: https://github.com/<owner>/<repo>[/...].
source = str(entry.get("source") or "").strip()
if not re.fullmatch(r"https://github\.com/[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})/[A-Za-z0-9._-]+(?:/\S*)?", source):
    sys.exit(
        f"publish-mod.sh: '{mod_id}' has no GitHub source (got {source!r}); pass "
        "--source https://github.com/<owner>/<repo>[/...] (official mods: "
        "https://github.com/viper-community/viper/tree/main/mods/examples/<dir>)"
    )
entry["source"] = source

if idx is not None:
    mods[idx] = entry
else:
    mods.append(entry)

# Strip any transient downloads field from all entries before persisting.
for m in mods:
    if isinstance(m, dict):
        m.pop("downloads", None)

catalog["version"] = catalog.get("version", 1)
catalog["mods"] = mods

open(out_path, "w", encoding="utf-8").write(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n")
print(f"  {action} {mod_id} v{version}:")
print(json.dumps(entry, indent=2, ensure_ascii=False))
PY

if [ "$DRY_RUN" = 1 ]; then
  log "DRY RUN complete — no changes uploaded."
  exit 0
fi

# 4. Upload blob(s) to viper-mods.com KV.
if [ "$DRY_RUN" = 0 ]; then
  log "Uploading blobs to viper-mods.com KV"
  "$ROOT/hosting/kv.sh" put "mods/$FILE_NAME" "$DLL_PATH" >/dev/null
  echo "  kv: put mods/$FILE_NAME ($DLL_SIZE bytes)"
  if [ -n "$UI_PATH" ]; then
    "$ROOT/hosting/kv.sh" put "$UI_KEY" "$UI_PATH" >/dev/null
    echo "  kv: put $UI_KEY"
  fi
  if [ -n "$THUMB_PATH" ]; then
    "$ROOT/hosting/kv.sh" put "$THUMB_KEY" "$THUMB_PATH" >/dev/null
    echo "  kv: put $THUMB_KEY"
  fi
fi

# 5. Upload mods.json with VIPER_SIGNED_PUBLISH=1.
log "Uploading updated mods.json to KV"
VIPER_SIGNED_PUBLISH=1 "$ROOT/hosting/kv.sh" put mods.json "$STAGE/mods.updated.json" >/dev/null
echo "  kv: put mods.json"

# 6. Regenerate, sign, and publish store-v1.toml (+ .sig).
log "Publishing signed store-v1.toml via scripts/publish-store-index.sh --from-kv"
"$ROOT/scripts/publish-store-index.sh" --from-kv

# 7. Verify live store integrity & parity (fails non-zero if anything mismatches).
log "Running post-publish verification via scripts/verify-store.sh"
"$ROOT/scripts/verify-store.sh"

log "Successfully published $MOD_ID v$MOD_VERSION!"
