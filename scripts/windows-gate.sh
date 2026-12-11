#!/usr/bin/env bash
# windows-gate.sh <viper.exe> [--host NAME]
#
# The publish gate: runs the exact launcher about to be uploaded on a real Windows PC and refuses it
# unless it passes. publish.sh / publish-beta.sh run it before any upload.
#   * the file there has the same SHA-256 as the local one;
#   * Microsoft Defender finds nothing in it;
#   * `viper.exe --self-test` passes;
#   * `viper.exe --self-test-ui` passes: the launcher page renders in WebView2 (a blank page, like
#     0.2.26-beta.3's, fails here).
# The Windows PCs come from a private hosts file (never in the repository): $VIPER_GATE_HOSTS, or
# ~/.config/viper-gate/hosts, one per line: `NAME USER@ADDRESS SSH_KEY GATE_FOLDER` (the folder, in
# forward slashes, holds the gate's private copy and profile; it is removed afterwards).
# Without --host it tries them in order and uses the first that answers over ssh.
# Exits 0 only when the gate passes. See docs/releasing.md.
set -uo pipefail

EXE="${1:-}"
[ -f "$EXE" ] || { echo "usage: windows-gate.sh <viper.exe> [--host NAME]" >&2; exit 2; }
shift
HOSTS_FILE="${VIPER_GATE_HOSTS:-$HOME/.config/viper-gate/hosts}"
[ -f "$HOSTS_FILE" ] || { echo "windows-gate: no hosts file at $HOSTS_FILE (NAME USER@ADDRESS SSH_KEY GATE_FOLDER per line)" >&2; exit 2; }
HOSTS=()
while read -r n _; do
  case "$n" in ""|\#*) continue ;; esac
  HOSTS+=("$n")
done < "$HOSTS_FILE"
[ ${#HOSTS[@]} -gt 0 ] || { echo "windows-gate: $HOSTS_FILE lists no PCs" >&2; exit 2; }
if [ "${1:-}" = "--host" ]; then
  [ -n "${2:-}" ] || { echo "windows-gate: --host needs a name" >&2; exit 2; }
  HOSTS=("$2")
fi
HERE="$(cd "$(dirname "$0")" && pwd -P)"

# name -> "user@address key folder", from the hosts file.
host_info() {
  local n rest
  while read -r n rest; do
    [ "$n" = "$1" ] && { echo "${rest/#\~/$HOME}" | sed "s#~/#$HOME/#g"; return 0; }
  done < "$HOSTS_FILE"
  return 1
}

SHA="$(shasum -a 256 "$EXE" | cut -c1-64)"
SIZE="$(wc -c < "$EXE" | tr -d ' ')"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
for name in "${HOSTS[@]}"; do
  info="$(host_info "$name")" || { echo "windows-gate: $name is not in $HOSTS_FILE" >&2; exit 2; }
  read -r target key base <<<"$info"
  SSH=(ssh -i "$key" -o BatchMode=yes -o ConnectTimeout=15 -o ServerAliveInterval=15 "$target")
  if ! "${SSH[@]}" "echo ok" >/dev/null 2>&1; then
    echo "windows-gate: $name ($target) does not answer; trying the next PC" >&2
    continue
  fi
  dir="$base/$STAMP"
  win="${dir//\//\\}"
  echo "windows-gate: $name, $EXE ($SIZE bytes, sha256 $SHA)"
  "${SSH[@]}" "powershell -NoProfile -Command \"New-Item -ItemType Directory -Force '$win' | Out-Null\"" >/dev/null || { echo "windows-gate: cannot create $dir on $name" >&2; exit 1; }
  scp -q -i "$key" "$EXE" "$target:/$dir/viper.exe" &&
    scp -q -i "$key" "$HERE/windows-gate.ps1" "$HERE/windows-gate-ui.ps1" "$target:/$dir/" ||
    { echo "windows-gate: copy to $name failed" >&2; exit 1; }
  "${SSH[@]}" "powershell -NoProfile -ExecutionPolicy Bypass -File \"$win\\windows-gate.ps1\" -Dir \"$win\" -Sha $SHA"
  rc=$?
  # The gate's copy and private profile go; the result is what counts.
  "${SSH[@]}" "powershell -NoProfile -Command \"Start-Sleep 2; Remove-Item -Recurse -Force '$win' -ErrorAction SilentlyContinue\"" >/dev/null 2>&1
  if [ $rc -eq 0 ]; then
    echo "windows-gate: PASS on $name"
  else
    echo "windows-gate: FAIL on $name (exit $rc): do not publish this build" >&2
  fi
  exit $rc
done
echo "windows-gate: no Windows PC answered (${HOSTS[*]}); the gate did not run: do not publish" >&2
exit 1
