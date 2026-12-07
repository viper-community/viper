#!/usr/bin/env bash
# Keeps mods/appearance_menu in step with the Appearance Menu mod's development branch
# (github.com/KucaMeow/viper-appearance-menu, branch dev_custom-models).
#
# Each run:
#   1. fetches the branch into a cache clone (target/upstream/viper-appearance-menu);
#   2. if upstream moved since the commit recorded in mods/appearance_menu/UPSTREAM, mirrors
#      its mod/ folder (the crate), README, CHANGELOG, LICENSE and the custom-models notes;
#   3. builds the mod against this checkout's VIper (release, Windows DLL);
#   4. on success commits only mods/appearance_menu to the current branch (main).
#
# Upstream's framework/*.patch is the menu API it needs from VIper; VIper already carries it.
# When that patch changes, the run stops with NEEDS_FRAMEWORK so the change can be folded into
# VIper by hand (the new patch is left in target/upstream for review).
#
# Usage: scripts/sync-appearance-menu.sh [--force] [--no-commit]
# Output: UP_TO_DATE | SYNCED | BUILD_FAILED | NEEDS_FRAMEWORK | LOCAL_CHANGES, each with the upstream sha
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="${APPEARANCE_MENU_REPO:-https://github.com/KucaMeow/viper-appearance-menu.git}"
BRANCH="${APPEARANCE_MENU_BRANCH:-dev_custom-models}"
CACHE="target/upstream/viper-appearance-menu"
DEST="mods/appearance_menu"
STAMP="$DEST/UPSTREAM"
FORCE=0
COMMIT=1
for a in "$@"; do
  case "$a" in
    --force) FORCE=1 ;;
    --no-commit) COMMIT=0 ;;
    *) echo "usage: $0 [--force] [--no-commit]" >&2; exit 2 ;;
  esac
done

# One run at a time (the scheduled job and a manual run must not interleave).
LOCK="target/upstream/.sync-appearance-menu.lock"
mkdir -p target/upstream
if ! mkdir "$LOCK" 2>/dev/null; then
  echo "another sync is running ($LOCK)" >&2
  exit 1
fi
trap 'rmdir "$LOCK"' EXIT

if [ -d "$CACHE/.git" ]; then
  git -C "$CACHE" fetch -q origin "$BRANCH"
  git -C "$CACHE" checkout -q -B "$BRANCH" "origin/$BRANCH"
  git -C "$CACHE" reset -q --hard "origin/$BRANCH"
  git -C "$CACHE" clean -qfdx
else
  git clone -q --branch "$BRANCH" "$REPO" "$CACHE"
fi
SHA=$(git -C "$CACHE" rev-parse HEAD)
SHORT=${SHA:0:7}

# What main already holds (the committed stamp), so a failed build or commit is retried next run.
field() { git show "HEAD:$STAMP" 2>/dev/null | sed -n "s/^$1=//p" || true; }
OLD_SHA=$(field commit)
OLD_PATCH=$(field framework_patch)

if [ "$FORCE" = 0 ] && [ "$SHA" = "$OLD_SHA" ]; then
  echo "UP_TO_DATE $SHORT"
  exit 0
fi

# The framework patch VIper already carries; a different one means new API to fold in.
PATCH_FILE=$(ls "$CACHE"/framework/*.patch 2>/dev/null | head -1 || true)
PATCH_SUM=""
[ -n "$PATCH_FILE" ] && PATCH_SUM=$(shasum -a 256 "$PATCH_FILE" | cut -d' ' -f1)
if [ -n "$OLD_PATCH" ] && [ "$PATCH_SUM" != "$OLD_PATCH" ] && [ "${APPEARANCE_MENU_PATCH_OK:-0}" != 1 ]; then
  echo "NEEDS_FRAMEWORK $SHORT (upstream changed ${PATCH_FILE#$CACHE/}; fold it into VIper, then rerun with APPEARANCE_MENU_PATCH_OK=1)"
  exit 3
fi

# Edits made in the mirror itself (not committed) would be lost: stop and say so instead.
if [ -n "$(git status --porcelain -- "$DEST")" ] && [ "${APPEARANCE_MENU_OVERWRITE:-0}" != 1 ]; then
  echo "LOCAL_CHANGES $SHORT (uncommitted edits in $DEST; send them upstream or commit them, or rerun with APPEARANCE_MENU_OVERWRITE=1 to drop them)"
  git status --short -- "$DEST" >&2
  exit 5
fi

# Mirror. The crate is upstream's mod/ folder; target/ is ours. Upstream's agent notes
# (docs/custom-models/agent-memory.md) and research scripts (tools/) stay out of VIper.
mkdir -p "$DEST"
rsync -a --delete \
  --exclude '/target/' --exclude '/UPSTREAM' --exclude '/docs/' \
  --exclude '/README.md' --exclude '/CHANGELOG.md' --exclude '/LICENSE' \
  "$CACHE/mod/" "$DEST/"
cp "$CACHE/README.md" "$CACHE/CHANGELOG.md" "$DEST/"
[ -f "$CACHE/LICENSE" ] && cp "$CACHE/LICENSE" "$DEST/"
mkdir -p "$DEST/docs"
rsync -a --delete --exclude 'agent-memory.md' --exclude 'CLAUDE.md' --exclude 'AGENTS.md' \
  "$CACHE/docs/custom-models/" "$DEST/docs/custom-models/"
find "$DEST" \( -name CLAUDE.md -o -name AGENTS.md -o -name '.claude' \) -prune -exec rm -rf {} +

{
  echo "# Mirrored by scripts/sync-appearance-menu.sh; do not edit files here, change them upstream."
  echo "repo=$REPO"
  echo "branch=$BRANCH"
  echo "commit=$SHA"
  echo "framework_patch=$PATCH_SUM"
} > "$STAMP"

LOG="target/upstream/appearance-menu-build.log"
if ! (cd "$DEST" && cargo build --release) >"$LOG" 2>&1; then
  echo "BUILD_FAILED $SHORT (see $LOG)"
  tail -20 "$LOG" >&2
  exit 4
fi

if [ "$COMMIT" = 1 ]; then
  git add -A -- "$DEST"
  if git diff --cached --quiet -- "$DEST"; then
    echo "SYNCED $SHORT (no file changes)"
    exit 0
  fi
  subject=$(git -C "$CACHE" log -1 --format=%s)
  # Only this folder: other work in the tree (staged or not) stays out of the commit.
  git commit -q -m "appearance_menu: sync upstream $SHORT" -m "$subject" -- "$DEST"
fi
echo "SYNCED $SHORT"
