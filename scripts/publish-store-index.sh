#!/usr/bin/env bash
# Generate, sign, and publish store-v1.toml (+ store-v1.toml.sig) from live mods.json.
#
# Run this after any mods.json update (or during a release) so `viper store` and the
# launcher's signed-store path stay in sync with the live Marketplace catalog.
#
# Usage:
#   ./scripts/publish-store-index.sh [--from-kv] [--skip-download-check] [--dry-run]
#   ./scripts/publish-store-index.sh --mirror-from DIR
#       only copy an already signed and published DIR/store-v1.toml (+ .sig) to the GitLab,
#       Codeberg and GitHub releases (scripts/store-cosign.sh uses this)
#
# Environment overrides:
#   VIPER_SIGNING_KEY     Ed25519 release signing key (default: macOS Keychain "viper-update-signing")
#   GITLAB_TOKEN          GitLab API token (default: macOS Keychain "viper-gitlab-token")
#   CODEBERG_TOKEN        Codeberg API token (default: macOS Keychain "viper-codeberg-token")
#   GH_CONFIG_DIR         gh login for GitHub release (default: ~/.config/gh-viper)
#   GITLAB_PROJECT        GitLab project (default: viper-mods-group/viper)
#   CODEBERG_REPO         Codeberg repo (default: viper-community/viper)
#   GITHUB_REPO           GitHub repo (default: viper-community/viper)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
cd "$ROOT"

# mods.json is read from KV (the CDN copy can be a minute stale and would sign an index that reverts
# what the publisher just wrote); --from-cdn reads the public URL instead.
FROM_KV=1
SKIP_DOWNLOAD_CHECK=0
DRY_RUN=0
MIRROR_FROM=""

CF_BASE="https://viper-mods.com"
GITLAB_PROJECT="${GITLAB_PROJECT:-viper-mods-group/viper}"
CODEBERG_REPO="${CODEBERG_REPO:-viper-community/viper}"
GITHUB_REPO="${GITHUB_REPO:-viper-community/viper}"
GH_CONFIG_DIR="${GH_CONFIG_DIR:-$HOME/.config/gh-viper}"

die() { echo "publish-store-index.sh: $*" >&2; exit 1; }
log() { printf '\n==> %s\n' "$*"; }

while [ $# -gt 0 ]; do
  case "$1" in
    --from-kv) FROM_KV=1 ;;
    --from-cdn) FROM_KV=0 ;;
    --skip-download-check) SKIP_DOWNLOAD_CHECK=1 ;;
    --dry-run) DRY_RUN=1 ;;
    --mirror-from) [ $# -ge 2 ] || die "--mirror-from needs a directory"; MIRROR_FROM="$2"; shift ;;
    -h|--help) sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

# Read signing key & tokens from env or macOS Keychain (never printed).
if [ -z "${VIPER_SIGNING_KEY:-}" ] && command -v security >/dev/null 2>&1; then
  VIPER_SIGNING_KEY="$(security find-generic-password -s "viper-update-signing" -w 2>/dev/null || true)"
fi
if [ -z "$MIRROR_FROM" ]; then
  [ -n "${VIPER_SIGNING_KEY:-}" ] || die "VIPER_SIGNING_KEY not set and not found in Keychain (viper-update-signing)"
  export VIPER_SIGNING_KEY
fi

if [ -z "${GITLAB_TOKEN:-}" ] && command -v security >/dev/null 2>&1; then
  GITLAB_TOKEN="$(security find-generic-password -s "viper-gitlab-token" -w 2>/dev/null || true)"
fi
if [ -z "${CODEBERG_TOKEN:-}" ] && command -v security >/dev/null 2>&1; then
  CODEBERG_TOKEN="$(security find-generic-password -s "viper-codeberg-token" -w 2>/dev/null || true)"
fi

VR="${VIPER_RELEASE_BIN:-$ROOT/target/release/viper-release}"
if [ ! -x "$VR" ]; then
  log "Building viper-release"
  cargo build --release -p viper-release
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

if [ -n "$MIRROR_FROM" ]; then
  log "Mirroring the signed store index from $MIRROR_FROM"
  mkdir -p dist
  "$VR" verify "$MIRROR_FROM/store-v1.toml"
  cp "$MIRROR_FROM/store-v1.toml" dist/store-v1.toml
  cp "$MIRROR_FROM/store-v1.toml.sig" dist/store-v1.toml.sig
  SERIAL="$(sed -n 's/^serial = //p' dist/store-v1.toml | head -1)"
  [ -n "$SERIAL" ] || die "could not read serial from dist/store-v1.toml"
else
# 1. Fetch live mods.json.
if [ "$FROM_KV" = 1 ]; then
  log "Fetching mods.json directly from KV store"
  "$ROOT/hosting/kv.sh" get mods.json "$STAGE/mods.json"
else
  log "Fetching live mods.json from $CF_BASE/mods.json"
  curl -fsSL -o "$STAGE/mods.json" "$CF_BASE/mods.json"
fi

# 2. Verify live download size + SHA-256 (unless skipped) and convert mods.json -> store source TOML.
log "Converting mods.json -> store source TOML (verify_downloads=$((1 - SKIP_DOWNLOAD_CHECK)))"
python3 - "$STAGE/mods.json" "$STAGE/source-mods.toml" "$SKIP_DOWNLOAD_CHECK" <<'PY'
import hashlib, json, subprocess, sys

mods_json_path, out_toml_path, skip_check = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
catalog = json.loads(open(mods_json_path, "r", encoding="utf-8").read())
mods = catalog.get("mods", [])
if not mods:
    sys.exit("mods.json contains no mods")

def toml_str(val: str) -> str:
    return json.dumps(str(val or ""), ensure_ascii=False)

def semver_key(v):
    # SemVer 2.0 precedence (X.Y.Z-beta.N < X.Y.Z); None when not SemVer.
    import re
    m = re.fullmatch(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?", str(v or "").strip())
    if not m:
        return None
    pre = m.group(4)
    ids = [(0, int(x), "") if x.isdigit() else (1, 0, x) for x in pre.split(".")] if pre else []
    return (int(m.group(1)), int(m.group(2)), int(m.group(3)), 0 if pre else 1, ids)

def check_blob(what, url, size, sha256):
    # Returns an error string, or None when the live download matches.
    try:
        blob = subprocess.check_output(["curl", "-fsSL", "--max-time", "30", url], stderr=subprocess.PIPE)
    except subprocess.CalledProcessError as e:
        return f"{what}: download failed from {url}: {e.stderr.decode(errors='replace').strip()}"
    got_sha = hashlib.sha256(blob).hexdigest()
    if len(blob) != size or got_sha != sha256:
        return (f"{what}: live download mismatch at {url} "
                f"(expected size={size} sha={sha256[:12]}.., got size={len(blob)} sha={got_sha[:12]}..)")
    return None

lines = [
    "# Auto-generated from live mods.json by scripts/publish-store-index.sh",
    "",
]

seen_ids = set()
seen_files = set()
failures = []

for m in mods:
    mid = (m.get("id") or "").strip()
    name = (m.get("name") or mid).strip()
    version = (m.get("version") or "").strip()
    author_raw = m.get("author")
    if isinstance(author_raw, dict):
        author = (author_raw.get("name") or "Unknown").strip()
    else:
        author = str(author_raw or "Unknown").strip()
    description = (m.get("description") or "").strip()
    file_name = (m.get("file") or "").strip()
    url = (m.get("url") or "").strip()
    sha256 = (m.get("sha256") or "").strip().lower()
    size = int(m.get("size") or 0)
    abi = int(m.get("abi") or 2)
    source = (m.get("source") or "").strip()
    license_str = (m.get("license") or "").strip()

    if not mid or not version or not file_name or not url or len(sha256) != 64 or size <= 0:
        failures.append(f"{mid or '<missing-id>'}: incomplete metadata (version={version!r}, file={file_name!r}, size={size}, sha256_len={len(sha256)})")
        continue
    if mid in seen_ids or file_name.lower() in seen_files:
        failures.append(f"{mid}: duplicate id or file {file_name}")
        continue
    seen_ids.add(mid)
    seen_files.add(file_name.lower())

    if not skip_check:
        try:
            blob = subprocess.check_output(["curl", "-fsSL", "--max-time", "30", url], stderr=subprocess.PIPE)
            got_sha = hashlib.sha256(blob).hexdigest()
            got_size = len(blob)
            if got_size != size or got_sha != sha256:
                failures.append(
                    f"{mid} v{version}: live download mismatch at {url} "
                    f"(expected size={size} sha={sha256[:12]}.., got size={got_size} sha={got_sha[:12]}..)"
                )
                continue
            print(f"  OK  {mid:28s} v{version:12s} ({size} bytes)")
        except subprocess.CalledProcessError as e:
            failures.append(f"{mid} v{version}: download failed from {url}: {e.stderr.decode(errors='replace').strip()}")
            continue
    else:
        print(f"  ADD {mid:28s} v{version:12s} ({size} bytes)")

    # A beta build for players who opted in (`beta` in mods.json), while it is ahead of the release.
    beta_line = None
    b = m.get("beta") if isinstance(m.get("beta"), dict) else None
    if b:
        bv = (b.get("version") or "").strip()
        burl = (b.get("url") or "").strip()
        bsha = (b.get("sha256") or "").strip().lower()
        bsize = int(b.get("size") or 0)
        babi = int(b.get("abi") or abi)
        if semver_key(bv) is None or semver_key(version) is None:
            failures.append(f"{mid}: beta version {bv!r} or version {version!r} is not SemVer")
            continue
        if semver_key(bv) > semver_key(version):
            if not burl or len(bsha) != 64 or bsize <= 0:
                failures.append(f"{mid}: incomplete beta metadata (version={bv!r})")
                continue
            if not skip_check:
                err = check_blob(f"{mid} beta v{bv}", burl, bsize, bsha)
                if err:
                    failures.append(err)
                    continue
            beta_line = (f"beta = {{ version = {toml_str(bv)}, url = {toml_str(burl)}, "
                         f"sha256 = {toml_str(bsha)}, size = {bsize}, abi = {babi} }}")
            print(f"  BETA {mid:27s} v{bv}")

    lines.extend([
        "[[mod]]",
        f"id = {toml_str(mid)}",
        f"name = {toml_str(name)}",
        f"version = {toml_str(version)}",
        f"author = {toml_str(author)}",
        f"description = {toml_str(description)}",
        f"file = {toml_str(file_name)}",
        f"url = {toml_str(url)}",
        f"sha256 = {toml_str(sha256)}",
        f"size = {size}",
        f"abi = {abi}",
        f"source = {toml_str(source)}",
        f"license = {toml_str(license_str)}",
    ])
    if beta_line:
        lines.append(beta_line)
    lines.append("")

# Mods merged into another one: `replaced` in mods.json -> [[replaced]] (skipped while the id or
# its file is listed again).
for r in catalog.get("replaced", []) or []:
    rid = (r.get("id") or "").strip()
    rfile = (r.get("file") or "").strip()
    if not rid or rid in seen_ids or rfile.lower() in seen_files:
        continue
    shas = sorted({str(h).strip().lower() for h in (r.get("sha256s") or []) if str(h).strip()})
    lines.extend([
        "[[replaced]]",
        f"id = {toml_str(rid)}",
        f"name = {toml_str(r.get('name') or rid)}",
        f"file = {toml_str(rfile)}",
        f"replaced_by = {toml_str(r.get('replacedBy'))}",
        "sha256s = [" + ", ".join(toml_str(h) for h in shas) + "]",
        f"reason = {toml_str(r.get('reason'))}",
    ])
    renames = r.get("keys") or {}
    if renames:
        lines.append("keys = { " + ", ".join(f"{k} = {toml_str(v)}" for k, v in renames.items()) + " }")
    lines.append("")
    print(f"  REPLACED {rid:23s} -> {r.get('replacedBy')}")

if failures:
    print("ERROR: refusing to sign store-v1.toml due to errors:", file=sys.stderr)
    for f in failures:
        print(f"  - {f}", file=sys.stderr)
    sys.exit(1)

open(out_toml_path, "w", encoding="utf-8").write("\n".join(lines))
print(f"Generated {len(seen_ids)} mod entries -> {out_toml_path}")
PY

# 3. Build, sign, and verify store-v1.toml.
log "Generating, signing, and verifying dist/store-v1.toml"
mkdir -p dist
"$VR" store-index --source "$STAGE/source-mods.toml" --tag latest --out "$STAGE/store-v1.toml"
"$VR" sign "$STAGE/store-v1.toml"
"$VR" verify "$STAGE/store-v1.toml"

cp "$STAGE/store-v1.toml" dist/store-v1.toml
cp "$STAGE/store-v1.toml.sig" dist/store-v1.toml.sig
SERIAL="$(sed -n 's/^serial = //p' dist/store-v1.toml | head -1)"
[ -n "$SERIAL" ] || die "could not read serial from dist/store-v1.toml"
echo "Signed store-v1.toml (serial=$SERIAL)"

if [ "$DRY_RUN" = 1 ]; then
  log "DRY RUN complete — signed artifacts written to dist/store-v1.toml and dist/store-v1.toml.sig"
  ls -lh dist/store-v1.toml dist/store-v1.toml.sig
  exit 0
fi

# 4. Publish to viper-mods.com KV store.
log "Uploading store-v1.toml (+ .sig) to viper-mods.com"
for kv_key in releases/latest/store-v1.toml store-v1.toml; do
  VIPER_SIGNED_PUBLISH=1 "$ROOT/hosting/kv.sh" put "$kv_key" dist/store-v1.toml >/dev/null
  echo "  site: $kv_key"
  VIPER_SIGNED_PUBLISH=1 "$ROOT/hosting/kv.sh" put "${kv_key}.sig" dist/store-v1.toml.sig >/dev/null
  echo "  site: ${kv_key}.sig"
done
fi

# 5. Publish to GitLab latest release (primary source for viper-patch::store).
if [ -n "${GITLAB_TOKEN:-}" ]; then
  log "Publishing store-v1.toml (+ .sig) to GitLab latest release ($GITLAB_PROJECT)"
  GL_ENC="$(printf '%s' "$GITLAB_PROJECT" | sed 's#/#%2F#g')"
  GL_API="https://gitlab.com/api/v4/projects/$GL_ENC"
  GL_AUTH=(-H "PRIVATE-TOKEN: $GITLAB_TOKEN")

  GL_LATEST_JSON="$(curl -fsS "${GL_AUTH[@]}" "$GL_API/releases?per_page=1")"
  GL_TAG="$(printf '%s' "$GL_LATEST_JSON" | python3 -c 'import sys,json; print(json.load(sys.stdin)[0]["tag_name"])')"
  GL_TAG_ENC="$(python3 -c 'import sys,urllib.parse; print(urllib.parse.quote(sys.argv[1], safe=""))' "$GL_TAG")"
  echo "  GitLab latest release: $GL_TAG"

  # Remove any previous store-v1.toml / store-v1.toml.sig asset links on this release.
  for link_id in $(printf '%s' "$GL_LATEST_JSON" | python3 -c '
import sys, json
links = json.load(sys.stdin)[0].get("assets", {}).get("links", [])
for l in links:
    if l.get("name") in ("store-v1.toml", "store-v1.toml.sig"):
        print(l["id"])
'); do
    curl -fsS -X DELETE "${GL_AUTH[@]}" "$GL_API/releases/$GL_TAG_ENC/assets/links/$link_id" >/dev/null
    echo "  gl: - old link #$link_id"
  done

  # Upload fresh files to generic package registry under this serial and attach as direct release assets.
  for asset in dist/store-v1.toml dist/store-v1.toml.sig; do
    name="$(basename "$asset")"
    pkg_url="$GL_API/packages/generic/viper-store/$SERIAL/$name"
    curl -fsS -X PUT "${GL_AUTH[@]}" --upload-file "$asset" "$pkg_url" >/dev/null
    link_body="$(python3 -c 'import sys,json; print(json.dumps({"name": sys.argv[1], "url": sys.argv[2], "direct_asset_path": "/" + sys.argv[1]}))' "$name" "$pkg_url")"
    curl -fsS -X POST "${GL_AUTH[@]}" -H "Content-Type: application/json" -d "$link_body" "$GL_API/releases/$GL_TAG_ENC/assets/links" >/dev/null
    echo "  gl: + $name -> $GL_TAG"
  done
else
  echo "Skipping GitLab upload (GITLAB_TOKEN not set and not in Keychain)"
fi

# 6. Publish to Codeberg latest release (best-effort; warn on auth error so GitHub & verification still run).
if [ -n "${CODEBERG_TOKEN:-}" ]; then
  log "Publishing store-v1.toml (+ .sig) to Codeberg latest release ($CODEBERG_REPO)"
  CB_API="https://codeberg.org/api/v1/repos/$CODEBERG_REPO"
  CB_AUTH=(-H "Authorization: token $CODEBERG_TOKEN")
  if CB_LATEST_JSON="$(curl -fsS "${CB_AUTH[@]}" "$CB_API/releases/latest" 2>&1)"; then
    CB_REL_ID="$(printf '%s' "$CB_LATEST_JSON" | python3 -c 'import sys,json; print(json.load(sys.stdin)["id"])')"
    CB_ASSETS="$(curl -fsS "${CB_AUTH[@]}" "$CB_API/releases/$CB_REL_ID/assets")"
    for asset in dist/store-v1.toml dist/store-v1.toml.sig; do
      name="$(basename "$asset")"
      old_id="$(printf '%s' "$CB_ASSETS" | python3 -c 'import sys,json; name=sys.argv[1]; print(next((str(a["id"]) for a in json.load(sys.stdin) if a["name"]==name), ""))' "$name")"
      if [ -n "$old_id" ]; then
        curl -fsS -X DELETE "${CB_AUTH[@]}" "$CB_API/releases/$CB_REL_ID/assets/$old_id" >/dev/null
      fi
      curl -fsS "${CB_AUTH[@]}" -F "attachment=@$asset" "$CB_API/releases/$CB_REL_ID/assets?name=$name" >/dev/null
      echo "  cb: + $name (release #$CB_REL_ID)"
    done
  else
    echo "  WARNING: Codeberg upload skipped ($CB_LATEST_JSON)" >&2
  fi
else
  echo "Skipping Codeberg upload (CODEBERG_TOKEN not set and not in Keychain)"
fi

# 7. Publish to GitHub latest release.
if command -v gh >/dev/null 2>&1 && GH_CONFIG_DIR="$GH_CONFIG_DIR" gh auth status >/dev/null 2>&1; then
  log "Publishing store-v1.toml (+ .sig) to GitHub latest release ($GITHUB_REPO)"
  GH_LATEST="$(GH_CONFIG_DIR="$GH_CONFIG_DIR" gh release view -R "$GITHUB_REPO" --json tagName -q .tagName)"
  GH_CONFIG_DIR="$GH_CONFIG_DIR" gh release upload "$GH_LATEST" -R "$GITHUB_REPO" --clobber dist/store-v1.toml dist/store-v1.toml.sig
  echo "  gh: + store-v1.toml, store-v1.toml.sig -> $GH_LATEST"
else
  echo "Skipping GitHub upload (gh not logged in with GH_CONFIG_DIR=$GH_CONFIG_DIR)"
fi

# 8. Verify live endpoints.
log "Verifying live store-v1.toml endpoints"
verify_live() {
  local label="$1" url="$2"
  curl -fsSL -o "$STAGE/check-${label}.toml" "$url"
  curl -fsSL -o "$STAGE/check-${label}.toml.sig" "${url}.sig"
  "$VR" verify "$STAGE/check-${label}.toml"
}
verify_live "site-releases" "$CF_BASE/releases/latest/store-v1.toml"
verify_live "site-root" "$CF_BASE/store-v1.toml"
if [ -n "${GITLAB_TOKEN:-}" ]; then
  verify_live "gitlab" "https://gitlab.com/$GITLAB_PROJECT/-/releases/permalink/latest/downloads/store-v1.toml"
fi

log "Published signed store-v1.toml (serial=$SERIAL) successfully!"
