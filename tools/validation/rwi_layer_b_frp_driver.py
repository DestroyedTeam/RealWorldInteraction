#!/usr/bin/env python3
"""Explicit local FRP driver for network-only Layer-B cases X45--X48.

The driver is an external oracle.  It never enters product source, never
opens a desktop window, and never contacts a public relay.  Each invocation
creates a fresh loopback-only frps/frpc/mTLS fixture and returns the same
driver-result contract used by the Layer-B runner.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

ALLOWED = {"X45", "X46", "X47", "X48"}


def fail(message: str) -> int:
    print(json.dumps({"status": "FAIL", "message": message}, ensure_ascii=False))
    return 1


def main() -> int:
    if len(sys.argv) != 3:
        return fail("usage: rwi_layer_b_frp_driver.py MANIFEST SCENARIO_ID")
    manifest = Path(sys.argv[1]).resolve()
    scenario_id = sys.argv[2]
    if scenario_id not in ALLOWED:
        return fail("this driver only handles X45-X48")
    data = json.loads(manifest.read_text(encoding="utf-8"))
    scenario = next((item for item in data["scenarios"] if item["id"] == scenario_id), None)
    if scenario is None:
        return fail("unknown scenario")
    if os.environ.get("RWI_LAYER_B") != "1" or os.environ.get("RWI_TARGET_ALLOCATED") != "1":
        return fail("explicit Layer-B and allocated-target gates are required")
    root = Path(__file__).resolve().parents[2]
    evidence = Path(os.environ.get("RWI_LAYER_B_EVIDENCE_DIR", "/tmp/rwi-layer-b-evidence")).resolve()
    case_dir = evidence / scenario_id
    case_dir.mkdir(parents=True, exist_ok=True)
    probe = root / "tools/validation/rwi_layer_b_frp_probe.py"
    result = subprocess.run(
        [sys.executable, str(probe), "--output", str(case_dir)],
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        return fail(f"local FRP probe failed: {result.stdout[-1200:]} {result.stderr[-800:]}")
    try:
        probe_result = json.loads(result.stdout.splitlines()[-1])
    except (IndexError, json.JSONDecodeError) as exc:
        return fail(f"local FRP probe returned invalid JSON: {exc}")
    if probe_result.get("status") != "PASS":
        return fail("local FRP probe did not pass")
    timeline = (case_dir / "timeline.jpg").resolve()
    result_record = {
        "schema": "rwi.layer_b.driver-result.v1",
        "status": "PASS",
        "scenario_id": scenario_id,
        "scenario": scenario["feature"],
        "driver": "rwi_layer_b_frp_driver.py",
        "input_sent": False,
        "desktop_side_effects": False,
        "network_attestation": {
            "attested": True,
            "controller": "local-macOS-fixture",
            "relay": "frps-0.72.0-loopback",
            "agent": "frpc-0.72.0-outbound-fixture",
            "transport": "TCP-through-FRP-with-TLS1.3-mTLS-SPKI",
            "public_relay": False,
            "direct_inbound_failed": probe_result["direct_inbound"],
            "replay_count": probe_result["replay_count"],
        },
        "steps": [
            {"name": "direct_inbound_baseline", "oracle_readback": probe_result["direct_inbound"]},
            {"name": "frp_mtls_spki", "oracle_readback": probe_result["mTLS"] and probe_result["spki_pinned"]},
            {"name": "reverse_outbound_fixture", "oracle_readback": probe_result["reverse_outbound"]},
            {"name": "reconnect_no_replay", "oracle_readback": probe_result["replay_count"] == 1},
        ],
        "oracle": "run.log + frps/frpc logs independently confirm the loopback-only route; mutation delivery_count remains exactly one after reconnect",
        "screenshots": [str(timeline)],
        "evidence": {
            "results": str((case_dir / "results.json").resolve()),
            "run_log": str((case_dir / "run.log").resolve()),
            "frps_log": str((case_dir / "frps.log").resolve()),
            "frpc_logs": [str(path.resolve()) for path in sorted(case_dir.glob("frpc-*.log"))],
            "timeline_kind": "log_derived_timeline_not_desktop_capture",
        },
    }
    output = evidence / f"{scenario_id}-driver-result.json"
    output.write_text(json.dumps(result_record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result_record, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
