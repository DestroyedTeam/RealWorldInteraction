#!/bin/bash
# Operator-only per-user installer template for a Real World Interaction macOS
# release bundle. It verifies SHA256SUMS and copies files under one user-owned
# prefix. It never uses sudo, changes TCC/privacy permissions, signs, clears
# quarantine, loads a LaunchAgent, creates pairing identities or edits Host MCP
# configuration; it prints those explicit next steps instead.
set -euo pipefail

usage() {
  cat >&2 <<'EOF'
Usage: install-macos.sh [--prefix ABSOLUTE_DIR] [--replace] [--dry-run]
  --prefix   Install root (default: "$HOME/Library/Application Support/RealWorldInteraction")
  --replace  Replace an existing installation; the old copy is moved to <prefix>/rollback/<UTC time>/
  --dry-run  Verify the bundle and print the plan without writing anything
EOF
  exit 2
}

prefix="$HOME/Library/Application Support/RealWorldInteraction"
replace=0
dry_run=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix) [[ $# -ge 2 ]] || usage; prefix=$2; shift 2 ;;
    --replace) replace=1; shift ;;
    --dry-run) dry_run=1; shift ;;
    -h|--help) usage ;;
    *) usage ;;
  esac
done
[[ "$prefix" = /* ]] || { echo 'Use an absolute --prefix.' >&2; exit 2; }
[[ "$(id -u)" -ne 0 ]] || { echo 'Run as the target user, not root.' >&2; exit 2; }
[[ "$(uname -s)" = Darwin ]] || { echo 'This bundle installs on macOS only.' >&2; exit 2; }

bundle=$(cd "$(dirname "$0")" && pwd)
cd "$bundle"
[[ -f SHA256SUMS && -f MANIFEST.json ]] || { echo 'Run from an extracted release bundle.' >&2; exit 2; }
/usr/bin/shasum -a 256 --check --quiet SHA256SUMS
echo "Bundle integrity verified: $(wc -l < SHA256SUMS | tr -d ' ') files."

app="RWI Agent.app"
items=(bin "$app")
for item in "${items[@]}"; do
  [[ -e "$item" ]] || { echo "Bundle is missing $item" >&2; exit 2; }
done

if [[ -e "$prefix/bin" || -e "$prefix/$app" ]]; then
  if [[ $replace -ne 1 ]]; then
    echo "An installation already exists under $prefix; re-run with --replace." >&2
    exit 3
  fi
fi

echo "Install prefix: $prefix"
if [[ $dry_run -eq 1 ]]; then
  echo 'Dry run: nothing written.'
  exit 0
fi

mkdir -p "$prefix"
chmod 700 "$prefix"
if [[ -e "$prefix/bin" || -e "$prefix/$app" ]]; then
  rollback="$prefix/rollback/$(date -u +%Y%m%dT%H%M%SZ)"
  mkdir -p "$rollback"
  for item in "${items[@]}"; do
    [[ -e "$prefix/$item" ]] && mv "$prefix/$item" "$rollback/"
  done
  echo "Previous installation moved to $rollback"
fi
staging=$(mktemp -d "$prefix/.install-XXXXXX")
trap 'rm -rf "$staging"' EXIT
cp -R bin "$staging/bin"
cp -R "$app" "$staging/$app"
mv "$staging/bin" "$prefix/bin"
mv "$staging/$app" "$prefix/$app"
cp MANIFEST.json "$prefix/MANIFEST.json"

cat <<EOF

Installed. Nothing was started and no permission was changed. Next steps (explicit, operator-run):
  1. Sign the agent with your stable certificate so macOS privacy grants persist:
       "$bundle/tools/sign_rwi_macos_app.sh" "$prefix/$app" <CERTIFICATE_SHA1>
  2. Create a private pairing profile directory (new, absolute, outside any repo):
       "$prefix/bin/rwi-link-provision" --profile-dir "\$HOME/.rwi/profile-<name>"
  3. Write the agent's private service config, then adapt and load the LaunchAgent template:
       "$bundle/templates/com.destroyedteam.real-world-interaction.agent.plist.template"
     (launchctl bootstrap gui/\$(id -u) <your plist>) — grant Accessibility / Screen Recording /
     Input Monitoring to "$app" yourself in System Settings when macOS asks.
  4. Register the MCP gateway with your Host (writes only the file you name):
       python3 "$bundle/tools/package_rwi_plugin.py" --format mcp-json \\
         --binary "$prefix/bin/rwi-mcp" --profile <ABS_PRIVATE_PROFILE_JSON> --output <ABS_HOST_MCP_JSON>
     or install the Codex plugin with --format codex-plugin.
  5. Start a fresh Host task and confirm computer.targets lists the paired device.
EOF
