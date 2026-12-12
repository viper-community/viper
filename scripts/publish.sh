#!/usr/bin/env bash
# Publishes a VIper release on GitHub, choosing whether installed copies are offered it.
#
#   scripts/publish.sh release TAG ZIP [--ota] [--notes TEXT] [--dry-run]
#       Creates release TAG (the tag must already be pushed) with ZIP (viper-<version>-windows.zip)
#       and the viper.exe inside it. It becomes the latest release, so it is what new players
#       download. With --ota, installed copies are offered it too: a new update-v1.toml for this
#       release is signed and published with it. Without --ota, the update documents the latest
#       release serves now are carried over unchanged, so installed copies see nothing new.
#
#   scripts/publish.sh ota TAG [--notes TEXT] [--dry-run]
#
#   Both run the Windows gate (scripts/windows-gate.sh) on the exact viper.exe first and publish
#   nothing if it fails; --gate-host NAME picks the PC (default: the first in the hosts file that answers).
#       Offers an already published release TAG to installed copies: signs an update-v1.toml for
#       its viper.exe and puts it on the latest release (and on TAG).
#
# Installed copies read update-v1.toml from the latest release and install the version it names
# when it is newer than theirs (asking first), so the document on the latest release alone decides
# what they update to. --ota and `ota` need the release key in VIPER_SIGNING_KEY (docs/releasing.md).
# GH names the gh command (default: gh), VIPER_REPO the repository (default: viper-community/viper).
#
# Every file put on GitHub is also mirrored to the GitLab release of the same tag (generic package
# viper/<version>, linked as a release asset with a direct path), so launchers that fall back to
# https://gitlab.com/<project>/-/releases/permalink/latest/downloads/<file> find it. The token comes
# from GITLAB_TOKEN (or the macOS Keychain item viper-gitlab-token); GITLAB_PROJECT names the
# project (default: viper-mods-group/viper). Without a token the GitLab mirror fails the run.
set -euo pipefail
cd "$(dirname "$0")/.."

GH=${GH:-gh}
REPO=${VIPER_REPO:-viper-community/viper}
MANIFEST=(update-v1.toml update-v1.toml.sig)
STORE=(store-v1.toml store-v1.toml.sig)

die() { echo "publish.sh: $*" >&2; exit 1; }
usage() { sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }

[ $# -ge 2 ] || usage
cmd=$1 tag=$2; shift 2
zip='' ota=0 notes='' dry=0 gate_host=''
if [ "$cmd" = release ]; then
  [ $# -ge 1 ] || usage
  zip=$1; shift
fi
while [ $# -gt 0 ]; do
  case $1 in
    --ota) ota=1 ;;
    --notes) [ $# -ge 2 ] || die "--notes needs a text"; notes=$2; shift ;;
    --dry-run) dry=1 ;;
    --gate-host) [ $# -ge 2 ] || die "--gate-host needs a PC name from the gate hosts file"; gate_host=$2; shift ;;
    *) die "unknown option $1" ;;
  esac
  shift
done
case $tag in v[0-9]*) ;; *) die "TAG looks like v0.1.4, not $tag" ;; esac
version=${tag#v}

# Changes on GitHub go through here; --dry-run only shows them.
gh_do() {
  if [ $dry = 1 ]; then echo "would run: $GH $*"; else "$GH" "$@"; fi
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo build -q --release -p viper-release
vr=target/release/viper-release
base="https://github.com/$REPO/releases/download/$tag"

need_key() {
  [ -n "${VIPER_SIGNING_KEY:-}" ] || die "set VIPER_SIGNING_KEY to sign the update documents"
}

# The Windows gate (scripts/windows-gate.sh): the exact viper.exe $1 is about to go out, so it must
# pass --self-test, --self-test-ui (its launcher page renders in WebView2) and a Defender scan on a
# real Windows PC. Nothing is uploaded when it fails, --dry-run included.
gate() {
  local size
  if [ -f crates/viper-play/ui/dist/index.html ]; then
    size=$(wc -c < crates/viper-play/ui/dist/index.html | tr -d ' ')
    echo "publish.sh: launcher page bundle: $size bytes"
    [ "$size" -gt 1500000 ] && echo "publish.sh: !!! the launcher page bundle is over 1.5 MB ($size bytes): it loads (viper://), but check what grew" >&2
  fi
  "$(dirname "$0")/windows-gate.sh" "$1" ${gate_host:+--host "$gate_host"} ||
    die "the Windows gate refused $1: nothing was published (see the lines above)"
}

# Writes and signs a fresh update-v1.toml for $tag, whose viper.exe is $1, into $work/docs.
# The known-bad list of the manifest offered now is carried over (it's signed with the rest).
fresh_manifest() {
  need_key
  mkdir -p "$work/pkg" "$work/docs"
  cp "$1" "$work/pkg/viper.exe"
  local keep=()
  if curl -fsSL -o "$work/live-update-v1.toml" "https://github.com/$REPO/releases/latest/download/update-v1.toml"; then
    keep=(--keep-bad-from "$work/live-update-v1.toml")
  fi
  # One asset per file: every installed updater, the oldest included, reads that.
  "$vr" update-manifest --version "$version" --base-url "$base" --notes "$notes" "${keep[@]}" \
    --out "$work/docs/update-v1.toml" "$work/pkg"
  "$vr" sign "$work/docs/update-v1.toml"
}

# Writes and signs a fresh store-v1.toml from store/mods.toml and the store mods in dist/.
fresh_store() {
  need_key
  mkdir -p "$work/docs"
  "$vr" store-index --source store/mods.toml --tag "$tag" --out "$work/docs/store-v1.toml"
  "$vr" sign "$work/docs/store-v1.toml"
}

# Copies documents ($@) the latest release serves now into $work/docs and checks them.
carry() {
  mkdir -p "$work/docs"
  for f in "$@"; do
    curl -fsSL -o "$work/docs/$f" "https://github.com/$REPO/releases/latest/download/$f" ||
      die "the latest release has no $f to carry over; publish this one with --ota"
  done
  for f in "$@"; do
    case $f in *.sig) ;; *) "$vr" verify "$work/docs/$f" >&2 ;; esac
  done
  local expires now
  for f in "$@"; do
    case $f in *.sig) continue ;; esac
    expires=$(sed -n 's/^expires = //p' "$work/docs/$f")
    now=$(date +%s)
    [ "$expires" -gt $((now + 14 * 86400)) ] ||
      die "the $f being served expires within 14 days; renew it first (docs/releasing.md)"
  done
}

offered() { sed -n 's/^version = "\(.*\)"/\1/p' "$work/docs/update-v1.toml"; }

# Mirrors files ($2...) to the GitLab release $1: each goes to the generic package viper/<version>
# and is linked on the release with direct_asset_path /<name>, which is what makes
# /-/releases/permalink/latest/downloads/<name> resolve (a package file alone is not a release
# asset; 0.2.26's store-v1.toml 404'd that way). Creates the release when it is missing and
# repoints links that already exist.
gitlab_mirror() {
  local gtag=$1; shift
  local proj=${GITLAB_PROJECT:-viper-mods-group/viper}
  local api="https://gitlab.com/api/v4/projects/${proj//\//%2F}"
  local gver=${gtag#v} f name url id code token=${GITLAB_TOKEN:-}
  if [ $dry = 1 ]; then
    for f in "$@"; do echo "would mirror $(basename "$f") to GitLab release $gtag ($proj)"; done
    return
  fi
  if [ -z "$token" ] && command -v security >/dev/null 2>&1; then
    token=$(security find-generic-password -s viper-gitlab-token -w 2>/dev/null || true)
  fi
  [ -n "$token" ] || die "set GITLAB_TOKEN to mirror the release to GitLab"
  local auth=(-H "PRIVATE-TOKEN: $token")
  code=$(curl -s -o /dev/null -w '%{http_code}' "${auth[@]}" "$api/releases/$gtag")
  if [ "$code" = 404 ]; then
    curl -fsS -o /dev/null "${auth[@]}" --data-urlencode "tag_name=$gtag" --data-urlencode "name=VIper $gtag" \
      --data-urlencode "description=Download VIper from https://viper-mods.com/download or the files below." \
      "$api/releases" || die "GitLab: could not create release $gtag"
  fi
  curl -fsS "${auth[@]}" "$api/releases/$gtag/assets/links?per_page=100" > "$work/gl-links.json" ||
    die "GitLab: could not list the links of $gtag"
  for f in "$@"; do
    name=$(basename "$f")
    url="$api/packages/generic/viper/$gver/$name"
    curl -fsS -o /dev/null "${auth[@]}" --upload-file "$f" "$url" || die "GitLab: upload of $name failed"
    id=$(python3 -c 'import json,sys; print(next((str(l["id"]) for l in json.load(open(sys.argv[1])) if l["name"] == sys.argv[2]), ""))' \
      "$work/gl-links.json" "$name")
    if [ -n "$id" ]; then
      curl -fsS -o /dev/null -X PUT "${auth[@]}" --data-urlencode "name=$name" --data-urlencode "url=$url" \
        --data-urlencode "direct_asset_path=/$name" "$api/releases/$gtag/assets/links/$id" || die "GitLab: link $name failed"
    else
      curl -fsS -o /dev/null "${auth[@]}" --data-urlencode "name=$name" --data-urlencode "url=$url" \
        --data-urlencode "direct_asset_path=/$name" --data-urlencode "link_type=other" \
        "$api/releases/$gtag/assets/links" || die "GitLab: link $name failed"
    fi
    echo "GitLab $gtag: $name"
  done
}

case $cmd in
  release)
    [ -f "$zip" ] || die "no file $zip"
    # Installed copies self-test the new viper.exe and expect it to report $version.
    [ "$(basename "$zip")" = "viper-$version-windows.zip" ] ||
      die "$zip is not viper-$version-windows.zip: release $tag must carry VIper $version"
    unzip -q -o "$zip" viper.exe -d "$work/zip" || die "$zip holds no viper.exe"
    exe="$work/zip/viper.exe"
    gate "$exe"
    assets=("$zip" "$exe")
    if [ $ota = 1 ]; then
      fresh_manifest "$exe"
    else
      carry "${MANIFEST[@]}"
    fi
    if [ $ota = 1 ] && [ -f dist/viper_waypoint.dll ]; then
      # This build's store mods, listed in a fresh store index.
      fresh_store
      assets+=(dist/viper_waypoint.dll)
    else
      carry "${STORE[@]}"
    fi
    for f in "${MANIFEST[@]}" "${STORE[@]}"; do assets+=("$work/docs/$f"); done
    gh_do release create "$tag" -R "$REPO" --verify-tag --latest --title "VIper $tag" \
      --notes "## Download here 👇" "${assets[@]}"
    gitlab_mirror "$tag" "${assets[@]}"
    if [ $ota = 1 ]; then
      echo "published $tag; installed copies are offered $version"
    else
      echo "published $tag without an update: installed copies are still offered $(offered)"
    fi
    ;;
  ota)
    latest=$("$GH" release view -R "$REPO" --json tagName -q .tagName)
    carry "${MANIFEST[@]}"
    was=$(offered)
    "$GH" release download "$tag" -R "$REPO" -p viper.exe -D "$work/rel" ||
      die "release $tag has no viper.exe"
    gate "$work/rel/viper.exe"
    fresh_manifest "$work/rel/viper.exe"
    if [ "$(printf '%s\n%s\n' "$was" "$version" | sort -V | tail -1)" != "$version" ]; then
      echo "publish.sh: note: $version is older than $was, which was offered until now; copies on $was keep it (nothing is downgraded)" >&2
    fi
    docs=("$work/docs/update-v1.toml" "$work/docs/update-v1.toml.sig")
    # On the latest release, where installed copies look; on $tag too, so it stays complete.
    gh_do release upload "$latest" -R "$REPO" --clobber "${docs[@]}"
    if [ "$latest" != "$tag" ]; then
      gh_do release upload "$tag" -R "$REPO" --clobber "${docs[@]}"
    fi
    gitlab_mirror "$latest" "${docs[@]}"
    if [ "$latest" != "$tag" ]; then gitlab_mirror "$tag" "${docs[@]}"; fi
    echo "installed copies are now offered $version instead of $was (from $tag; the latest release is $latest)"
    ;;
  *) usage ;;
esac
