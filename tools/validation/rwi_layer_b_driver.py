#!/usr/bin/env python3
"""Explicit Layer B bridge contract.

This process is deliberately not an RWI implementation and never calls a
desktop API by itself. It is the external caller-side adapter: a configured
RWI_MCP_BRIDGE must perform the authorized RWI MCP calls and return an
attested JSON record. Without that bridge the result is SKIPPED_ENV, never a
synthetic pass.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import time
import unicodedata
from pathlib import Path
from typing import Any

FORBIDDEN = (
    "wechat",
    "weixin",
    "wxwork",
    "wework",
    "wecom",
    "微信",
    "企业微信",
    "企業微信",
    "com.tencent.xinwechat",
    "com.tencent.weworkmac",
)


def normalize(value: str) -> str:
    folded = unicodedata.normalize("NFKC", value).casefold()
    return "".join(ch for ch in folded if ch not in "\u200b\u200c\u200d\ufeff")


def forbidden(value: Any) -> bool:
    text = normalize(json.dumps(value, ensure_ascii=False) if not isinstance(value, str) else value)
    return any(token in text for token in FORBIDDEN)


def fail(message: str) -> int:
    print(json.dumps({"status": "FAIL", "message": message}, ensure_ascii=False))
    return 1


def skipped(scenario: dict[str, Any], evidence_dir: Path, reason: str) -> int:
    record = {
        "schema": "rwi.layer_b.driver-result.v1",
        "status": "SKIPPED_ENV",
        "scenario_id": scenario["id"],
        "scenario": scenario["feature"],
        "driver": "rwi_layer_b_driver.py",
        "recorded_unix_ms": int(time.time() * 1000),
        "reason": reason,
        "input_sent": False,
        "desktop_side_effects": False,
        "oracle": "No live RWI MCP bridge was configured; no pass is claimed.",
    }
    evidence_dir.mkdir(parents=True, exist_ok=True)
    path = evidence_dir / f"{scenario['id']}-driver-result.json"
    path.write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(record, ensure_ascii=False))
    return 0


def validate_live(record: dict[str, Any], scenario: dict[str, Any], evidence_dir: Path) -> int:
    if forbidden(record):
        return fail("forbidden application identity/token in live evidence")
    if record.get("schema") != "rwi.layer_b.driver-result.v1":
        return fail("bridge returned an unsupported result schema")
    if record.get("scenario_id") != scenario["id"]:
        return fail("bridge scenario_id does not match requested scenario")
    if record.get("status") not in {"PASS", "SKIPPED_ENV", "BLOCKED_ENV", "FAIL"}:
        return fail("bridge returned an invalid status")
    if record.get("input_sent") and not record.get("mutation_receipts"):
        return fail("input_sent=true without mutation receipts")
    if record.get("status") == "PASS":
        native = record.get("native_attestation")
        network = record.get("network_attestation")
        if scenario["id"] in {"X45", "X46", "X47", "X48"}:
            if not isinstance(network, dict) or network.get("attested") is not True:
                return fail("network PASS requires network_attestation.attested=true")
            required = ("controller", "relay", "agent", "transport")
            if any(not network.get(key) for key in required):
                return fail("network PASS requires controller/relay/agent/transport")
            if network.get("public_relay") is not False:
                return fail("network PASS requires public_relay=false for the local fixture")
        else:
            if not isinstance(native, dict) or native.get("attested") is not True:
                return fail("PASS requires native_attestation.attested=true")
            required = ("device_id", "platform", "target", "pid", "native_epoch")
            if any(not native.get(key) for key in required):
                return fail("PASS requires device/platform/target/pid/native_epoch")
        steps = record.get("steps")
        if not isinstance(steps, list) or not steps:
            return fail("PASS requires non-empty steps")
        for step in steps:
            if not isinstance(step, dict) or not step.get("oracle_readback"):
                return fail("PASS requires an independent oracle_readback per step")
        screenshots = record.get("screenshots", [])
        if not isinstance(screenshots, list) or not screenshots:
            return fail("PASS requires at least one screenshot path")
        for item in screenshots:
            path = Path(item)
            if not path.is_absolute() or not path.is_file():
                return fail(f"missing screenshot: {item}")
            if path.suffix.lower() not in {".jpg", ".jpeg"}:
                return fail(f"screenshot must be JPEG: {item}")
            if path.stat().st_size > 2_000_000:
                return fail(f"screenshot exceeds 2 MB: {item}")
        if not record.get("oracle"):
            return fail("PASS requires a top-level oracle")
    evidence_dir.mkdir(parents=True, exist_ok=True)
    path = evidence_dir / f"{scenario['id']}-driver-result.json"
    path.write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(record, ensure_ascii=False))
    return 0 if record["status"] in {"PASS", "SKIPPED_ENV", "BLOCKED_ENV"} else 1


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: rwi_layer_b_driver.py MANIFEST SCENARIO_ID", file=sys.stderr)
        return 2
    manifest = Path(sys.argv[1]).resolve()
    data = json.loads(manifest.read_text(encoding="utf-8"))
    scenarios = {item["id"]: item for item in data["scenarios"]}
    scenario_id = sys.argv[2]
    if scenario_id not in scenarios:
        return fail(f"unknown scenario: {scenario_id}")
    scenario = scenarios[scenario_id]
    if forbidden(scenario):
        return fail("forbidden application identity/token in manifest scenario")
    evidence_dir = Path(os.environ.get("RWI_LAYER_B_EVIDENCE_DIR", "/tmp/rwi-layer-b-evidence")).resolve()

    exported = os.environ.get("RWI_LAYER_B_EVIDENCE", "")
    if exported:
        path = Path(exported).resolve()
        if not path.is_file():
            return fail("RWI_LAYER_B_EVIDENCE does not exist")
        return validate_live(json.loads(path.read_text(encoding="utf-8")), scenario, evidence_dir)

    bridge = os.environ.get("RWI_MCP_BRIDGE", "")
    if not bridge:
        return skipped(
            scenario,
            evidence_dir,
            "RWI_MCP_BRIDGE 未配置；当前 Host 只提供交互式 MCP 工具，driver 不把静态清单或聊天回执冒充实机通过",
        )
    bridge_path = Path(bridge).resolve()
    if not bridge_path.is_file() or not os.access(bridge_path, os.X_OK):
        return fail("RWI_MCP_BRIDGE must be an executable absolute path")
    request = {
        "schema": "rwi.layer_b.bridge-request.v1",
        "manifest": str(manifest),
        "scenario": scenario,
        "safety": {
            "no_forbidden_app_family": True,
            "temporary_sandbox_only": True,
            "independent_oracle_required": True,
            "no_replay_after_uncertainty": True,
        },
    }
    result = subprocess.run(
        [str(bridge_path)],
        input=json.dumps(request, ensure_ascii=False) + "\n",
        text=True,
        capture_output=True,
        timeout=300,
        check=False,
    )
    if result.returncode != 0:
        return fail(f"RWI_MCP_BRIDGE exited {result.returncode}: {result.stderr[-1000:]}")
    try:
        record = json.loads(result.stdout)
    except json.JSONDecodeError as exc:
        return fail(f"RWI_MCP_BRIDGE returned non-JSON: {exc}")
    return validate_live(record, scenario, evidence_dir)


if __name__ == "__main__":
    raise SystemExit(main())
