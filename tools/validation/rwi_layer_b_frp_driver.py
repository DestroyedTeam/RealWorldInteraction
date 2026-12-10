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
import shutil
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
    if case_dir.exists():
        shutil.rmtree(case_dir)
    case_dir.mkdir(parents=True, exist_ok=True)
    probe = root / "tools/validation/rwi_layer_b_frp_probe.py"
    result = subprocess.run(
        [sys.executable, str(probe), "--output", str(case_dir), "--scenario", scenario_id],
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
    relay_logs = sorted(case_dir.glob("frpc-*.log"))
    frps_log = case_dir / "frps.log"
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
            "relay": "not-started-direct-baseline" if scenario_id == "X45" else "frps-0.72.0-loopback",
            "agent": "not-started-direct-baseline" if scenario_id == "X45" else "frpc-0.72.0-outbound-fixture",
            "transport": "direct-private-port-baseline" if scenario_id == "X45" else "TCP-through-FRP-with-TLS1.3-mTLS-SPKI",
            "public_relay": False,
            "direct_inbound_failed": probe_result["direct_inbound"],
            "relay_reachable": probe_result["relay_reachable"],
            "mTLS": probe_result["mTLS"],
            "spki_pinned": probe_result["spki_pinned"],
            "mutation_sends": probe_result["mutation_sends"],
            "delivery_count": probe_result["delivery_count"],
            "replay_count": probe_result["replay_count"],
        },
        "steps": [],
        "oracle": "",
        "screenshots": [str(timeline)],
        "evidence": {
            "results": str((case_dir / "results.json").resolve()),
            "run_log": str((case_dir / "run.log").resolve()),
            "frps_log": None if scenario_id == "X45" else str(frps_log.resolve()),
            "frpc_logs": [] if scenario_id == "X45" else [str(path.resolve()) for path in relay_logs],
            "relay_logs_absent": scenario_id == "X45" and not frps_log.exists() and not relay_logs,
            "timeline_kind": "log_derived_timeline_not_desktop_capture",
        },
    }
    if scenario_id == "X45":
        result_record["steps"] = [{"name": "direct_inbound_baseline", "oracle_readback": probe_result["direct_inbound"] and not probe_result["mutation_sent"]}]
        result_record["oracle"] = "The forwarded endpoint is refused before any relay starts; this case sends no mutation."
    elif scenario_id == "X46":
        result_record["steps"] = [
            {"name": "frp_outbound_ready", "oracle_readback": probe_result["reverse_outbound"]},
            {"name": "frp_mtls_spki", "oracle_readback": probe_result["mTLS"] and probe_result["spki_pinned"]},
            {"name": "readonly_query", "oracle_readback": probe_result["readonly_query"] and probe_result["delivery_count"] == 0},
        ]
        result_record["oracle"] = "TLS 1.3, mTLS and SPKI are independently read back through pure TCP; the only application frame is readonly and delivery_count remains zero."
    elif scenario_id == "X47":
        result_record["steps"] = [
            {"name": "frp_outbound_ready", "oracle_readback": probe_result["reverse_outbound"]},
            {"name": "relay_reachable", "oracle_readback": probe_result["relay_reachable"]},
            {"name": "no_mutation", "oracle_readback": not probe_result["mutation_sent"] and probe_result["delivery_count"] == 0},
        ]
        result_record["oracle"] = "The outbound-only relay leg registers with local frps and reaches the private service; no mutation is sent and no public listener is opened."
    else:
        result_record["steps"] = [
            {"name": "direct_inbound_baseline", "oracle_readback": probe_result["direct_inbound"]},
            {"name": "frp_mtls_spki", "oracle_readback": probe_result["mTLS"] and probe_result["spki_pinned"]},
            {"name": "single_mutation_delivery", "oracle_readback": probe_result["mutation_sends"] == 1 and probe_result["delivery_count"] == 1},
            {"name": "reconnect_readonly_no_replay", "oracle_readback": probe_result["readonly_query"] and probe_result["replay_count"] == 0},
        ]
        result_record["oracle"] = "One mutation is delivered once; after frpc termination and restart, only a readonly query is sent, delivery_count remains one and replay_count is zero."
    output = evidence / f"{scenario_id}-driver-result.json"
    output.write_text(json.dumps(result_record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result_record, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
