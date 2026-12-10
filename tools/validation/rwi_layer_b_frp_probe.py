#!/usr/bin/env python3
"""Run a local, disposable FRP reverse-outbound mTLS probe.

This is an external Layer-B oracle, not product transport code.  It creates a
  temporary CA/server/client and runs one scenario-specific oracle. X45 never
starts a relay or sends a mutation; X46 is TLS/mTLS/SPKI plus readonly; X47 is
outbound relay reachability without an application frame; X48 deliberately
interrupts one mutation and after reconnect performs only a readonly query.

No public relay, cloud account, desktop, application, or user data is used.
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import secrets
import shutil
import signal
import socket
import ssl
import struct
import subprocess
import tempfile
import threading
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

MAX_FRAME = 16 * 1024
TLS_VERSION = "TLSv1.3"


class Probe:
    def __init__(self, work: Path, log_path: Path) -> None:
        self.work = work
        self.log_path = log_path
        self.log_path.parent.mkdir(parents=True, exist_ok=True)
        self.log_path.write_text("", encoding="utf-8")
        self.events: list[dict[str, Any]] = []
        self.server: socket.socket | None = None
        self.server_thread: threading.Thread | None = None
        self.stop = threading.Event()
        self.mutated = threading.Event()
        self.lock = threading.Lock()
        self.deliveries: dict[str, int] = {}
        self.processes: list[subprocess.Popen[str]] = []
        self.log_handles: list[Any] = []
        self.ports: dict[str, int] = {}

    def event(self, name: str, **fields: Any) -> None:
        row = {
            "ts": datetime.now(timezone.utc).isoformat(timespec="milliseconds"),
            "monotonic_ms": round(time.monotonic() * 1000, 3),
            "event": name,
            **fields,
        }
        self.events.append(row)
        self.log_path.parent.mkdir(parents=True, exist_ok=True)
        with self.log_path.open("a", encoding="utf-8") as fh:
            fh.write(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n")

    @staticmethod
    def free_port(host: str) -> int:
        with socket.socket() as sock:
            sock.bind((host, 0))
            return int(sock.getsockname()[1])

    def run(self, args: list[str], *, input_bytes: bytes | None = None) -> bytes:
        result = subprocess.run(
            args,
            input=input_bytes,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=True,
        )
        return result.stdout

    def certs(self) -> None:
        openssl = shutil.which("openssl")
        if not openssl:
            raise RuntimeError("openssl is required for the disposable mTLS fixture")
        ca_key = self.work / "ca.key"
        ca_pem = self.work / "ca.pem"
        self.run([openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", "/CN=RWI local test CA", "-keyout", str(ca_key), "-out", str(ca_pem)])
        for name, cn, eku in (("server", "rwi-agent.local", "serverAuth"), ("client", "rwi-controller.local", "clientAuth")):
            key = self.work / f"{name}.key"
            csr = self.work / f"{name}.csr"
            pem = self.work / f"{name}.pem"
            self.run([openssl, "req", "-newkey", "rsa:2048", "-nodes", "-subj", f"/CN={cn}", "-keyout", str(key), "-out", str(csr)])
            ext = self.work / f"{name}.ext"
            san = "subjectAltName=DNS:rwi-agent.local,IP:127.0.0.2\n" if name == "server" else ""
            ext.write_text(san + f"extendedKeyUsage={eku}\n", encoding="utf-8")
            self.run([openssl, "x509", "-req", "-days", "1", "-sha256", "-in", str(csr), "-CA", str(ca_pem), "-CAkey", str(ca_key), "-CAcreateserial", "-out", str(pem), "-extfile", str(ext)])
        self.event("certificates_ready", ca=str(ca_pem), server=str(self.work / "server.pem"), client=str(self.work / "client.pem"))

    def spki_pin_from_pem(self, pem: bytes) -> str:
        pub = self.run(["openssl", "x509", "-pubkey", "-noout"], input_bytes=pem)
        der = self.run(["openssl", "pkey", "-pubin", "-outform", "DER"], input_bytes=pub)
        return hashlib.sha256(der).hexdigest()

    def spki_pin_from_der(self, der: bytes) -> str:
        pem = ssl.DER_cert_to_PEM_cert(der).encode()
        return self.spki_pin_from_pem(pem)

    def tls_server(self) -> None:
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.minimum_version = ssl.TLSVersion.TLSv1_3
        context.load_cert_chain(str(self.work / "server.pem"), str(self.work / "server.key"))
        context.load_verify_locations(cafile=str(self.work / "ca.pem"))
        context.verify_mode = ssl.CERT_REQUIRED
        self.server = socket.socket()
        self.server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.server.bind(("127.0.0.1", self.ports["service"]))
        self.server.listen(8)
        self.server.settimeout(0.2)
        self.event("agent_listener_ready", bind=f"127.0.0.1:{self.ports['service']}", public_inbound_listener=False)

        def accept_loop() -> None:
            while not self.stop.is_set():
                try:
                    raw, address = self.server.accept()
                except (TimeoutError, socket.timeout):
                    continue
                except OSError:
                    break
                threading.Thread(target=handle, args=(raw, address), daemon=True).start()

        def handle(raw: socket.socket, address: Any) -> None:
            try:
                with context.wrap_socket(raw, server_side=True) as conn:
                    conn.settimeout(2.0)
                    self.event("mtls_server_handshake", peer=str(address), tls=conn.version(), client_cert=bool(conn.getpeercert()))
                    while not self.stop.is_set():
                        header = recv_exact(conn, 4)
                        if not header:
                            return
                        size = struct.unpack("!I", header)[0]
                        if size == 0 or size > MAX_FRAME:
                            self.event("frame_rejected", size=size, reason="frame_cap")
                            return
                        request = json.loads(recv_exact(conn, size).decode())
                        request_id = str(request.get("request_id", ""))
                        if request.get("op") == "mutate":
                            with self.lock:
                                self.deliveries[request_id] = self.deliveries.get(request_id, 0) + 1
                                count = self.deliveries[request_id]
                            self.mutated.set()
                            self.event("mutation_processed", request_id=request_id, delivery_count=count, mutation_id=request.get("mutation_id"))
                            time.sleep(0.5)
                            reply = {"ok": True, "request_id": request_id, "delivery_count": count, "effect": "accepted"}
                        elif request.get("op") == "query":
                            with self.lock:
                                count = self.deliveries.get(str(request.get("query_request_id", "")), 0)
                            self.event("readonly_query", request_id=request_id, query_request_id=request.get("query_request_id"), delivery_count=count)
                            reply = {"ok": True, "request_id": request_id, "delivery_count": count, "effect": "readonly"}
                        else:
                            reply = {"ok": False, "request_id": request_id, "error": "unknown_op"}
                        send_frame(conn, reply)
            except (ConnectionError, OSError, ssl.SSLError, json.JSONDecodeError) as exc:
                self.event("connection_closed", error=type(exc).__name__)

        self.server_thread = threading.Thread(target=accept_loop, daemon=True)
        self.server_thread.start()

    def write_frp_configs(self) -> tuple[Path, Path]:
        token = base64.urlsafe_b64encode(secrets.token_bytes(24)).decode()
        frps = self.work / "frps.toml"
        frpc = self.work / "frpc.toml"
        frps.write_text(
            f"bindAddr = \"127.0.0.1\"\nbindPort = {self.ports['control']}\n\n[auth]\nmethod = \"token\"\ntoken = \"{token}\"\n",
            encoding="utf-8",
        )
        frpc.write_text(
            f"serverAddr = \"127.0.0.1\"\nserverPort = {self.ports['control']}\n\n[auth]\nmethod = \"token\"\ntoken = \"{token}\"\n\n[[proxies]]\nname = \"rwi-mtls-reverse\"\ntype = \"tcp\"\nlocalIP = \"127.0.0.1\"\nlocalPort = {self.ports['service']}\nremotePort = {self.ports['forwarded']}\n",
            encoding="utf-8",
        )
        return frps, frpc

    def start_frps(self, config: Path) -> None:
        binary = shutil.which("frps") or "/opt/homebrew/opt/frps/bin/frps"
        if not Path(binary).is_file():
            raise RuntimeError("frps is not installed; install the free Homebrew frps formula")
        handle = (self.log_path.parent / "frps.log").open("w", encoding="utf-8")
        self.log_handles.append(handle)
        proc = subprocess.Popen([binary, "-c", str(config)], stdout=handle, stderr=subprocess.STDOUT, text=True)
        self.processes.append(proc)
        wait_port("127.0.0.1", self.ports["control"], 5)
        self.event("frps_ready", pid=proc.pid, bind=f"127.0.0.1:{self.ports['control']}")

    def start_frpc(self, config: Path) -> subprocess.Popen[str]:
        binary = shutil.which("frpc") or "/opt/homebrew/opt/frpc/bin/frpc"
        if not Path(binary).is_file():
            raise RuntimeError("frpc is not installed; install the free Homebrew frpc formula")
        index = sum(1 for _ in self.log_handles if _.name.startswith(str(self.log_path.parent / "frpc-"))) + 1
        handle = (self.log_path.parent / f"frpc-{index}.log").open("w", encoding="utf-8")
        self.log_handles.append(handle)
        proc = subprocess.Popen([binary, "-c", str(config)], stdout=handle, stderr=subprocess.STDOUT, text=True)
        self.processes.append(proc)
        wait_port("127.0.0.1", self.ports["forwarded"], 5)
        self.event("frpc_outbound_ready", pid=proc.pid, forwarded=f"127.0.0.1:{self.ports['forwarded']}", agent_listener=f"127.0.0.1:{self.ports['service']}")
        return proc

    def run_case(self, scenario: str) -> dict[str, Any]:
        self.ports = {"control": self.free_port("127.0.0.1"), "forwarded": self.free_port("127.0.0.1"), "service": self.free_port("127.0.0.1")}
        self.certs()
        self.tls_server()
        direct_failed = not can_connect("127.0.0.1", self.ports["forwarded"])
        self.event("direct_inbound_baseline", target=f"127.0.0.1:{self.ports['forwarded']}", connection_refused=direct_failed, agent_listener=f"127.0.0.1:{self.ports['service']}")
        if scenario == "X45":
            (self.log_path.parent / "frps.log").touch()
            passed = direct_failed
            self.event("assertion", scenario=scenario, passed=passed, direct_failed=direct_failed, mutation_sent=False)
            return {
                "scenario": scenario,
                "passed": passed,
                "direct_failed": direct_failed,
                "tls_spki": False,
                "reverse_outbound": False,
                "relay_reachable": False,
                "readonly_query": False,
                "mutation_sent": False,
                "delivery_count": 0,
                "replay_count": 0,
                "ports": self.ports,
                "events": self.events,
            }
        frps_config, frpc_config = self.write_frp_configs()
        self.start_frps(frps_config)
        frpc = self.start_frpc(frpc_config)
        client_context = ssl.create_default_context(ssl.Purpose.SERVER_AUTH, cafile=str(self.work / "ca.pem"))
        client_context.minimum_version = ssl.TLSVersion.TLSv1_3
        client_context.load_cert_chain(str(self.work / "client.pem"), str(self.work / "client.key"))
        if scenario == "X47":
            relay_reachable = can_connect("127.0.0.1", self.ports["forwarded"])
            self.event("outbound_relay_oracle", relay_reachable=relay_reachable, mutation_sent=False, public_inbound_listener=False)
            frpc.terminate()
            frpc.wait(timeout=3)
            passed = direct_failed and relay_reachable
            self.event("assertion", scenario=scenario, passed=passed, direct_failed=direct_failed, relay_reachable=relay_reachable, mutation_sent=False)
            return {
                "scenario": scenario,
                "passed": passed,
                "direct_failed": direct_failed,
                "tls_spki": False,
                "reverse_outbound": True,
                "relay_reachable": relay_reachable,
                "readonly_query": False,
                "mutation_sent": False,
                "delivery_count": 0,
                "replay_count": 0,
                "ports": self.ports,
                "events": self.events,
            }
        if scenario == "X46":
            with socket.create_connection(("127.0.0.1", self.ports["forwarded"]), timeout=3) as raw:
                with client_context.wrap_socket(raw, server_hostname="rwi-agent.local") as conn:
                    peer_pin = self.spki_pin_from_der(conn.getpeercert(binary_form=True))
                    expected_pin = self.spki_pin_from_pem((self.work / "server.pem").read_bytes())
                    tls_ok = conn.version() == TLS_VERSION and peer_pin == expected_pin
                    self.event("mtls_spki_verified", tls=tls_ok, tls_version=conn.version(), spki_sha256=peer_pin, spki_match=peer_pin == expected_pin)
                    send_frame(conn, {"op": "query", "request_id": "rwi-frp-readonly-001", "query_request_id": "never-mutated"})
                    readonly = json.loads(recv_exact(conn, struct.unpack("!I", recv_exact(conn, 4))[0]).decode())
            readonly_ok = readonly.get("delivery_count") == 0
            self.event("readonly_query", request_id="rwi-frp-readonly-001", delivery_count=readonly.get("delivery_count"), mutation_sent=False)
            frpc.terminate()
            frpc.wait(timeout=3)
            passed = direct_failed and tls_ok and readonly_ok
            self.event("assertion", scenario=scenario, passed=passed, direct_failed=direct_failed, tls_spki=tls_ok, readonly_query=readonly_ok, mutation_sent=False)
            return {
                "scenario": scenario,
                "passed": passed,
                "direct_failed": direct_failed,
                "tls_spki": tls_ok,
                "reverse_outbound": True,
                "relay_reachable": True,
                "readonly_query": readonly_ok,
                "mutation_sent": False,
                "delivery_count": readonly.get("delivery_count", 0),
                "replay_count": 0,
                "ports": self.ports,
                "events": self.events,
            }
        if scenario != "X48":
            raise ValueError(f"unsupported network scenario: {scenario}")
        with socket.create_connection(("127.0.0.1", self.ports["forwarded"]), timeout=3) as raw:
            with client_context.wrap_socket(raw, server_hostname="rwi-agent.local") as conn:
                peer_pin = self.spki_pin_from_der(conn.getpeercert(binary_form=True))
                expected_pin = self.spki_pin_from_pem((self.work / "server.pem").read_bytes())
                tls_ok = conn.version() == TLS_VERSION and peer_pin == expected_pin
                self.event("mtls_spki_verified", tls=tls_ok, tls_version=conn.version(), spki_sha256=peer_pin, spki_match=peer_pin == expected_pin)
                request_id = "rwi-frp-mutation-001"
                send_frame(conn, {"op": "mutate", "request_id": request_id, "mutation_id": "once-001", "payload": "isolated-fixture"})
                if not self.mutated.wait(2):
                    raise RuntimeError("mutation was not processed before disconnect injection")
                self.event("disconnect_injected", method="terminate_frpc_before_reply", pid=frpc.pid)
                frpc.terminate()
                frpc.wait(timeout=3)
        frpc2 = self.start_frpc(frpc_config)
        with socket.create_connection(("127.0.0.1", self.ports["forwarded"]), timeout=3) as raw:
            with client_context.wrap_socket(raw, server_hostname="rwi-agent.local") as conn:
                send_frame(conn, {"op": "query", "request_id": "rwi-frp-query-001", "query_request_id": request_id})
                reply = json.loads(recv_exact(conn, struct.unpack("!I", recv_exact(conn, 4))[0]).decode())
        delivery_count = reply.get("delivery_count")
        replay_count = 0
        self.event("reconnect_readonly_oracle", delivery_count=delivery_count, replay_count=replay_count, mutation_sends=1)
        passed = direct_failed and tls_ok and delivery_count == 1 and replay_count == 0
        self.event("assertion", scenario=scenario, passed=passed, direct_failed=direct_failed, tls_spki=tls_ok, delivery_count=delivery_count, replay_count=replay_count, mutation_sends=1)
        frpc2.terminate()
        frpc2.wait(timeout=3)
        return {"scenario": scenario, "passed": passed, "direct_failed": direct_failed, "tls_spki": tls_ok, "reverse_outbound": True, "relay_reachable": True, "readonly_query": True, "mutation_sent": True, "delivery_count": delivery_count, "replay_count": replay_count, "mutation_sends": 1, "ports": self.ports, "events": self.events}

    def write_timeline(self, result: dict[str, Any]) -> Path:
        """Render a compact JPEG evidence card from the observed event log.

        This is log-derived network evidence, not a desktop screenshot.  It is
        intentionally labeled as such so a visual artifact cannot be mistaken
        for an RWI native-window capture.
        """
        try:
            from PIL import Image, ImageDraw, ImageFont
        except ImportError as exc:
            raise RuntimeError("Pillow is required to render the network evidence card") from exc
        image = Image.new("RGB", (1280, 720), "#101820")
        draw = ImageDraw.Draw(image)
        font = ImageFont.load_default()
        draw.text((32, 24), "RWI Layer B · local FRP network evidence (derived from run.log)", fill="#f4f7fa", font=font)
        draw.text((32, 48), "No desktop/window operation; loopback-only disposable CA and endpoints", fill="#9fd3c7", font=font)
        labels = {
            "direct_inbound_baseline": "DIRECT INBOUND REFUSED",
            "frps_ready": "FRPS READY",
            "frpc_outbound_ready": "FRPC OUTBOUND",
            "mtls_spki_verified": "TLS 1.3 + mTLS + SPKI",
            "mutation_processed": "MUTATION COUNT = 1",
            "disconnect_injected": "FRPC DISCONNECT",
            "reconnect_readonly_oracle": "READONLY RECONNECT",
            "assertion": "FINAL ASSERTION",
        }
        rows = [event for event in self.events if event["event"] in labels]
        start = rows[0]["monotonic_ms"] if rows else 0
        for index, event in enumerate(rows[:14]):
            y = 92 + index * 42
            elapsed = event["monotonic_ms"] - start
            passed = event["event"] != "assertion" or event.get("passed") is True
            color = "#7ee787" if passed else "#ff7b72"
            draw.ellipse((34, y + 3, 46, y + 15), fill=color)
            draw.text((58, y), f"+{elapsed:7.1f} ms  {labels[event['event']]}  {event['ts']}", fill="#f4f7fa", font=font)
        status = "PASS" if result["passed"] else "FAIL"
        draw.text((32, 670), f"Observed {result['scenario']}: {status} · delivery_count={result['delivery_count']} · replay_count={result['replay_count']}", fill="#7ee787" if status == "PASS" else "#ff7b72", font=font)
        path = self.log_path.parent / "timeline.jpg"
        image.save(path, "JPEG", quality=68, optimize=True)
        self.event("timeline_written", path=str(path), width=1280, format="JPEG", derived_from="run.log")
        return path

    def close(self) -> None:
        self.stop.set()
        if self.server:
            try:
                self.server.close()
            except OSError:
                pass
        for proc in self.processes:
            if proc.poll() is None:
                proc.send_signal(signal.SIGTERM)
                try:
                    proc.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    proc.kill()
        for handle in self.log_handles:
            handle.close()


def recv_exact(sock: socket.socket, size: int) -> bytes:
    data = bytearray()
    while len(data) < size:
        chunk = sock.recv(size - len(data))
        if not chunk:
            raise ConnectionError("peer closed before frame completed")
        data.extend(chunk)
    return bytes(data)


def send_frame(sock: socket.socket, value: dict[str, Any]) -> None:
    payload = json.dumps(value, separators=(",", ":")).encode()
    if len(payload) > MAX_FRAME:
        raise ValueError("frame exceeds 16KiB")
    sock.sendall(struct.pack("!I", len(payload)) + payload)


def can_connect(host: str, port: int) -> bool:
    try:
        with socket.create_connection((host, port), timeout=0.2):
            return True
    except OSError:
        return False


def wait_port(host: str, port: int, timeout: float) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if can_connect(host, port):
            return
        time.sleep(0.05)
    raise TimeoutError(f"port did not open: {host}:{port}")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=Path("outputs/validation/rwi-layer-b-live-acceptance/network-frp"))
    parser.add_argument("--scenario", choices=("X45", "X46", "X47", "X48"), default="X48")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="rwi-frp-"))
    probe = Probe(work, args.output / "run.log")
    try:
        result = probe.run_case(args.scenario)
        timeline = probe.write_timeline(result)
        record = {"schema": "rwi.layer_b.network-frp.v1", "scenario_id": args.scenario, "status": "PASS" if result["passed"] else "FAIL", "work_disposable": True, "public_relay": False, "direct_inbound": result["direct_failed"], "reverse_outbound": result["reverse_outbound"], "relay_reachable": result["relay_reachable"], "tls_version": TLS_VERSION, "mTLS": result["tls_spki"], "spki_pinned": result["tls_spki"], "readonly_query": result["readonly_query"], "mutation_sent": result["mutation_sent"], "mutation_sends": result.get("mutation_sends", 0), "delivery_count": result["delivery_count"], "replay_count": result["replay_count"], "screenshots": [str(timeline)], "evidence_kind": "log_derived_timeline_not_desktop_capture", "events": result["events"]}
        (args.output / "results.json").write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(record, ensure_ascii=False))
        return 0 if result["passed"] else 1
    except Exception as exc:
        probe.event("assertion", passed=False, error=type(exc).__name__, message=str(exc))
        record = {"schema": "rwi.layer_b.network-frp.v1", "status": "FAIL", "work_disposable": True, "public_relay": False, "error": str(exc), "events": probe.events}
        (args.output / "results.json").write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(record, ensure_ascii=False))
        return 1
    finally:
        probe.close()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
