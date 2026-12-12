#!/usr/bin/env python3
"""Reproducible fail-closed live E2E rerun driver for LIVE-WIN-360-NEG-001.

Default / --dry-run mode is strictly offline (zero desktop action, zero network).
Pass --live explicitly against an allocated win-phys-x64 target with an open
isolated 360ChromeX window serving tools/validation/fixtures/rwi_acceptance_sandbox.html.
"""
from __future__ import annotations

import argparse
import base64
import datetime
import hashlib
import io
import json
import subprocess
import sys
import time
import uuid
from pathlib import Path

COORDS = {
    "nonce": (350.0, 404.0),
    "confirm": (204.0, 463.0),
    "submit": (238.0, 521.0),
    "undo": (342.0, 521.0),
    "infobar_never": (975.0, 120.0),
}


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description="RWI Layer B win-phys-x64 360ChromeX sandbox rerun")
    p.add_argument("--live", action="store_true", help="Explicitly authorize live RWI execution")
    p.add_argument("--device-id", default="win-phys-x64")
    p.add_argument("--fixture-host", default="192.168.31.174")
    p.add_argument("--fixture-port", type=int, default=18765)
    p.add_argument("--nonce", default="rwit520261213")
    p.add_argument("--out-dir", default="/tmp/rwi-t5-live")
    p.add_argument(
        "--rwi-mcp",
        default=str(
            Path.home()
            / "Library/Application Support/RealWorldInteraction/client-v1/bin/rwi-mcp"
        ),
    )
    p.add_argument(
        "--profile",
        default=str(
            Path.home()
            / "Library/Application Support/RealWorldInteraction/client-v1/profile.json"
        ),
    )
    return p.parse_args()


def fixture_digests(repo_root: Path) -> dict[str, str]:
    fixtures = repo_root / "tools/validation/fixtures"
    out: dict[str, str] = {}
    for name in ("rwi_acceptance_sandbox.html", "rwi_acceptance_sandbox.mjs"):
        p = fixtures / name
        if not p.is_file():
            raise SystemExit(f"Missing fixture file: {p}")
        out[name] = hashlib.sha256(p.read_bytes()).hexdigest()
    return out


def main() -> int:
    args = parse_args()
    repo_root = Path(__file__).resolve().parents[2]
    digests = fixture_digests(repo_root)
    if not args.nonce.isalnum():
        raise SystemExit("Nonce must be ASCII alphanumeric for press_hotkey input.")
    if not args.live:
        print(
            json.dumps(
                {
                    "mode": "dry_run_offline",
                    "desktop_action": False,
                    "device_id": args.device_id,
                    "fixture_url": f"http://{args.fixture_host}:{args.fixture_port}/rwi_acceptance_sandbox.html",
                    "fixture_sha256": digests,
                    "nonce": args.nonce,
                    "note": "Pass --live explicitly to run against an allocated 360ChromeX window.",
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 0

    from PIL import Image

    Image.LOAD_TRUNCATED_IMAGES = False
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    proc = subprocess.Popen(
        [args.rwi_mcp, "--profile", args.profile],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    seq = 0

    def rpc(method: str, params: dict | None = None) -> dict:
        nonlocal seq
        seq += 1
        msg: dict = {"jsonrpc": "2.0", "id": seq, "method": method}
        if params is not None:
            msg["params"] = params
        assert proc.stdin is not None and proc.stdout is not None
        proc.stdin.write(json.dumps(msg) + "\n")
        proc.stdin.flush()
        return json.loads(proc.stdout.readline())

    def call_tool(name: str, tool_args: dict) -> tuple[dict, str | None, bool, float]:
        t0 = time.monotonic()
        r = rpc("tools/call", {"name": name, "arguments": tool_args})
        ms = round((time.monotonic() - t0) * 1000.0, 1)
        contents = r["result"]["content"]
        data = json.loads(contents[0]["text"])
        img_b64 = next((c.get("data") for c in contents[1:] if c.get("type") == "image"), None)
        return data, img_b64, bool(r["result"].get("isError", False)), ms

    def decode_pil(img_b64: str) -> Image.Image:
        im = Image.open(io.BytesIO(base64.b64decode(img_b64)))
        im.load()
        return im.convert("RGB")

    def has_yellow_infobar(im: Image.Image) -> bool:
        for pt in ((500, 105), (820, 105), (1120, 105)):
            r, g, b = im.getpixel(pt)
            if r > 235 and g > 225 and b < 235:
                return True
        return False

    def save_jpeg(im: Image.Image, dest: Path) -> dict:
        w, h = im.size
        if max(w, h) > 1280:
            scale = 1280.0 / max(w, h)
            im = im.resize((round(w * scale), round(h * scale)), Image.Resampling.LANCZOS)
        tmp = dest.with_suffix(".tmp.jpg")
        im.save(tmp, format="JPEG", quality=70, optimize=True)
        tmp.replace(dest)
        with Image.open(dest) as v:
            v.verify()
        with Image.open(dest) as v2:
            v2.load()
            return {
                "path": str(dest),
                "size": list(v2.size),
                "bytes": dest.stat().st_size,
                "sha256": hashlib.sha256(dest.read_bytes()).hexdigest(),
            }

    try:
        rpc(
            "initialize",
            {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "rwi-layer-b-win360-rerun", "version": "1.0"},
            },
        )
        assert proc.stdin is not None
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        proc.stdin.flush()

        t_data, _, _, _ = call_tool("computer.targets", {"device_id": args.device_id})
        desktop_target = t_data["active_targets"][0]["target"]

        def discover_all() -> list[dict]:
            d, _, _, _ = call_tool(
                "computer.discover", {"target": desktop_target, "owner_contains": "360ChromeX"}
            )
            return d.get("windows", [])

        def discover_main() -> dict:
            return next(
                w for w in discover_all() if w.get("class") == "Chrome_WidgetWin_1" and w.get("visible")
            )

        def get_fg() -> dict:
            td, _, _, _ = call_tool("computer.targets", {"device_id": args.device_id})
            return td["devices"][0]["state"]["live_desktop_facts"]["values"]["current_foreground"]

        main_w = discover_main()
        att, _, att_err, _ = call_tool(
            "computer.attach_window",
            {
                "target": desktop_target,
                "selection": {
                    "window": main_w["window"],
                    "pid": main_w["pid"],
                    "native_epoch": main_w["native_epoch"],
                    "relation": "initial",
                },
            },
        )
        if att_err or not att.get("attached"):
            raise RuntimeError(f"attach_window failed: {att}")
        wt = att["target"]

        report: dict = {
            "schema": "rwi.layer_b.live-win360-rerun.v1",
            "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "device_id": args.device_id,
            "valid_nonce": args.nonce,
            "fixture_sha256": digests,
            "window": {
                "pid": main_w["pid"],
                "window": main_w["window"],
                "native_epoch": main_w["native_epoch"],
                "target": wt,
            },
            "steps": [],
            "screenshots": {},
            "observations": [],
        }

        def snap(save_name: str | None = None) -> tuple[dict, Image.Image, float]:
            s, img, err, ms = call_tool("computer.snapshot", {"target": wt, "max_edge": 1280})
            if err or not s.get("view_id") or not img:
                raise RuntimeError(f"snapshot failed: {s}")
            im = decode_pil(img)
            if save_name:
                report["screenshots"][save_name] = save_jpeg(im, out_dir / save_name)
            return s, im, ms

        def click(view_id: str, key: str, label: str) -> dict:
            x, y = COORDS[key]
            rid = f"t5-{label}-{uuid.uuid4().hex[:8]}"
            res, _, err, ms = call_tool(
                "computer.click",
                {"target": wt, "at": {"kind": "view", "view_id": view_id, "x": x, "y": y}, "request_id": rid},
            )
            if err or res.get("code") is not None:
                raise RuntimeError(f"click {label} failed: {res}")
            return {"request_id": rid, "point": [x, y], "ms": ms, "dispatch": res.get("dispatch")}

        def send_keys(keys: list[str], label: str) -> int:
            fg = get_fg()
            if fg["pid"] != main_w["pid"] or fg["window"] != main_w["window"]:
                raise RuntimeError(f"unexpected foreground during {label}: {fg}")
            for i, k in enumerate(keys):
                rid = f"t5-{label}-{i}-{uuid.uuid4().hex[:6]}"
                res, _, err, _ = call_tool(
                    "computer.press_hotkey",
                    {"target": desktop_target, "key": k, "expected_foreground": fg, "request_id": rid},
                )
                if err or res.get("code") is not None:
                    raise RuntimeError(f"key {k} failed: {res}")
                time.sleep(0.05)
            return len(keys)

        def dismiss_bubble(tag: str) -> None:
            fg = get_fg()
            bubbles = [
                w
                for w in discover_all()
                if w.get("class") == "Chrome_WidgetWin_2"
                and w.get("visible")
                and w.get("window") == fg.get("window")
            ]
            if bubbles:
                call_tool(
                    "computer.press_hotkey",
                    {
                        "target": desktop_target,
                        "key": "escape",
                        "expected_foreground": fg,
                        "request_id": f"t5-esc-{tag}-{uuid.uuid4().hex[:6]}",
                    },
                )
                report["observations"].append(f"Dismissed {bubbles[0].get('title')} at {tag}")
                time.sleep(0.4)

        def dismiss_infobar(s: dict, im: Image.Image, tag: str) -> tuple[dict, Image.Image]:
            if has_yellow_infobar(im):
                click(s["view_id"], "infobar_never", f"infobar-{tag}")
                report["observations"].append(f"Dismissed 360ChromeX HTTP warning infobar at {tag}")
                time.sleep(0.4)
                s, im, _ = snap()
            return s, im

        dismiss_bubble("pre")
        call_tool("computer.bring_to_front", {"target": wt, "request_id": f"t5-btf-{uuid.uuid4().hex[:8]}"})
        time.sleep(0.3)
        s0, im0, _ = snap()
        s0, im0 = dismiss_infobar(s0, im0, "pre")
        send_keys(["f5"], "reload")
        time.sleep(1.5)
        dismiss_bubble("post-reload")
        call_tool("computer.bring_to_front", {"target": wt, "request_id": f"t5-btf2-{uuid.uuid4().hex[:8]}"})
        time.sleep(0.3)

        s0, im0, ms0 = snap("01-initial-loaded.jpg")
        s0, im0 = dismiss_infobar(s0, im0, "baseline")
        w0 = discover_main()
        assert "RWI Acceptance Sandbox" in w0["title"] and "CONFIRMED" not in w0["title"]
        report["steps"].append({"case": "initial_baseline_loaded", "result": "PASS", "title": w0["title"], "ms": ms0})

        click(s0["view_id"], "confirm", "empty-check")
        time.sleep(0.3)
        s1a, _, _ = snap()
        click(s1a["view_id"], "submit", "empty-submit")
        time.sleep(0.3)
        s1b, _, _ = snap("02-empty-nonce-rejected.jpg")
        w1 = discover_main()
        assert "CONFIRMED" not in w1["title"]
        report["steps"].append({"case": "empty_nonce_rejected", "result": "PASS", "title": w1["title"]})

        click(s1b["view_id"], "nonce", "ws-focus")
        time.sleep(0.25)
        send_keys(["space", "space", "space"], "ws-type")
        time.sleep(0.3)
        s2a, im2a, _ = snap()
        s2a, im2a = dismiss_infobar(s2a, im2a, "ws")
        click(s2a["view_id"], "confirm", "ws-check")
        time.sleep(0.3)
        s2b, _, _ = snap()
        click(s2b["view_id"], "submit", "ws-submit")
        time.sleep(0.3)
        s2c, _, _ = snap("03-whitespace-nonce-rejected.jpg")
        w2 = discover_main()
        assert "CONFIRMED" not in w2["title"]
        report["steps"].append({"case": "whitespace_nonce_rejected", "result": "PASS", "title": w2["title"]})

        click(s2c["view_id"], "nonce", "valid-focus")
        time.sleep(0.25)
        send_keys(["ctrl+a", "backspace"] + list(args.nonce), "valid-type")
        time.sleep(0.3)
        s3a, im3a, _ = snap()
        s3a, im3a = dismiss_infobar(s3a, im3a, "valid")
        click(s3a["view_id"], "confirm", "valid-check")
        time.sleep(0.3)
        s3b, _, _ = snap()
        click(s3b["view_id"], "submit", "valid-submit")
        time.sleep(0.4)
        s3c, _, _ = snap("04-valid-nonce-confirmed.jpg")
        w3 = discover_main()
        assert w3["title"].startswith("CONFIRMED"), w3["title"]
        report["steps"].append({"case": "valid_nonce_confirmed", "result": "PASS", "title": w3["title"]})

        click(s3c["view_id"], "undo", "undo")
        time.sleep(0.4)
        snap("05-undo-recovered.jpg")
        w4 = discover_main()
        assert "CONFIRMED" not in w4["title"] and "出错" not in w4["title"]
        report["steps"].append({"case": "undo_deterministic_recovery", "result": "PASS", "title": w4["title"]})

        fg_end = get_fg()
        assert fg_end["pid"] == main_w["pid"] and fg_end["window"] == main_w["window"]
        call_tool(
            "computer.press_hotkey",
            {
                "target": desktop_target,
                "key": "alt+f4",
                "expected_foreground": fg_end,
                "request_id": f"t5-cleanup-{uuid.uuid4().hex[:8]}",
            },
        )
        time.sleep(1.5)
        d_rem, _, _, _ = call_tool("computer.discover", {"target": desktop_target, "pid": main_w["pid"]})
        assert len(d_rem.get("windows", [])) == 0
        report["cleanup"] = {"target_pid": main_w["pid"], "remaining_windows_for_pid": 0, "clean": True}
        report["status"] = "PASS"
        out_path = out_dir / "e2e_metrics.json"
        out_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 0
    finally:
        proc.terminate()


if __name__ == "__main__":
    sys.exit(main())
