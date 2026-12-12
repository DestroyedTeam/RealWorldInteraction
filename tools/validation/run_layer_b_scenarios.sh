#!/usr/bin/env bash
set -euo pipefail

# Layer B is an explicit caller/driver contract. This runner never discovers,
# focuses, activates, captures, or injects input by itself.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MANIFEST="$ROOT/tools/validation/rwi_layer_b_scenarios.json"

usage() {
  cat <<'EOF'
Usage:
  run_layer_b_scenarios.sh --validate
  run_layer_b_scenarios.sh --list [macOS|Windows|cross-platform]
  run_layer_b_scenarios.sh --run SCENARIO_ID

Default behavior is manifest-only and has no desktop side effects.
--run additionally requires:
  RWI_LAYER_B=1
  RWI_TARGET_ALLOCATED=1
  RWI_LAYER_B_DRIVER=/absolute/path/to/authorized-driver
EOF
}

case "${1:-}" in
  --validate|--list|--run) ;;
  *) usage; exit 2 ;;
esac

python3 - "$MANIFEST" "$@" <<'PY'
import json
import os
import subprocess
import sys
import unicodedata
from pathlib import Path

manifest_path = Path(sys.argv[1])
command = sys.argv[2]
value = sys.argv[3] if len(sys.argv) > 3 else None
data = json.loads(manifest_path.read_text(encoding="utf-8"))
scenarios = data["scenarios"]
ids = {item["id"] for item in scenarios}
FORBIDDEN_APP_TOKENS = (
    "wechat", "weixin", "wxwork", "wework", "wecom", "微信", "企业微信", "企業微信",
    "com.tencent.xinwechat", "com.tencent.weworkmac",
)

def normalized(value):
    value = unicodedata.normalize("NFKC", value).casefold()
    return "".join(ch for ch in value if ch not in "\u200b\u200c\u200d\ufeff")

def contains_forbidden(value):
    value = normalized(value)
    return any(token in value for token in FORBIDDEN_APP_TOKENS)

# Offline negative checks keep the fixed guard live even if a manifest is edited.
assert contains_forbidden("w\u200beixin")
assert contains_forbidden("COM.TENCENT.WEWORKMAC")
assert not contains_forbidden("Nexusoid Debugging")
assert data["schema"] == "rwi.layer_b.scenarios.v1"
assert data["layer"] == "B"
assert data["count"] == len(scenarios) == len(ids)
assert data["safety"]["requires_explicit_trigger"] is True
assert data["safety"]["requires_allocated_target"] is True
assert data["safety"]["default_cargo_test_runs"] is False
for item in scenarios:
    for field in ("id", "platform", "controller_platform", "target_platform",
                  "tier", "app_family", "application", "ui_stack",
                  "feature", "preconditions", "action", "oracle", "isolation"):
        assert isinstance(item[field], str) and item[field].strip(), (item["id"], field)
    assert isinstance(item["route"], list) and item["route"]
    assert item["tier"] in {"G", "P", "H"}
    assert isinstance(item["debug_session"], bool)
    assert item["destructive"] is False
    assert not contains_forbidden(json.dumps(item, ensure_ascii=False)), item["id"]

if command == "--validate":
    print(f"Layer B manifest valid: {len(scenarios)} scenarios; no desktop action")
elif command == "--list":
    selected = scenarios if value is None else [x for x in scenarios if x["platform"] == value]
    if value is not None and not selected:
        raise SystemExit(f"unknown platform: {value}")
    for item in selected:
        print(f'{item["id"]}\t{item["platform"]}\t{item["application"]}\t{item["feature"]}')
elif command == "--run":
    if value not in ids:
        raise SystemExit(f"unknown scenario: {value}")
    if os.environ.get("RWI_LAYER_B") != "1":
        raise SystemExit("refusing live Layer B run: set RWI_LAYER_B=1 explicitly")
    if os.environ.get("RWI_TARGET_ALLOCATED") != "1":
        raise SystemExit("refusing live Layer B run: set RWI_TARGET_ALLOCATED=1 for an allocated target")
    driver = os.environ.get("RWI_LAYER_B_DRIVER", "")
    if not driver or not Path(driver).is_absolute() or not os.access(driver, os.X_OK):
        raise SystemExit("refusing live Layer B run: RWI_LAYER_B_DRIVER must be an executable absolute path")
    # The driver owns target selection, native actions, independent oracle
    # readback, and cleanup. No implicit retry or fallback is added here.
    subprocess.run([driver, str(manifest_path), value], check=True)
PY
