#!/usr/bin/env python3
"""Operator-only atomic macOS production deploy & multi-harness RWI Skills lockstep sync.

Keeps local `rwi-mcp`, signed `RWI Agent.app`, and all installed AI harness RWI Skills
(Claude Code, Codex, Gemini CLI, T3 Code, Antigravity, Magpie Library) aligned from the
same commit with SHA-256 and `--version` closed-loop verification.

Not product runtime and never an OS automation bridge; never alters TCC permissions,
never touches unrelated skills/plugins/credentials, never wakes VMs, never touches WeChat.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import uuid

SKILL_NAMES = ("real-world-interaction", "rwi-macos", "rwi-windows")
APP_BUNDLE_NAME = "RWI Agent.app"
APP_BUNDLE_ID = "com.destroyedteam.real-world-interaction.agent"
LAUNCHD_LABEL = "com.destroyedteam.real-world-interaction.rwi-agent"
DEFAULT_CERT_CN = "RWI Local Development"
HEX40_RE = re.compile(r"^[0-9A-Fa-f]{40}$")
VERSION_RE = re.compile(
    r"^(rwi-mcp|rwi-agent)\s+(\S+)\s+\(git\s+([0-9a-f]{7,40}|unknown),\s+protocol\s+v(\d+)\)$"
)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def collect_skill_tree_hashes(skill_dir: Path) -> dict[str, str]:
    """Return relative-path -> sha256 map for all regular files in one skill dir."""
    if not skill_dir.is_dir():
        return {}
    hashes: dict[str, str] = {}
    for item in sorted(skill_dir.rglob("*")):
        if item.name == ".DS_Store":
            continue
        if item.is_symlink():
            raise ValueError(f"Refusing symlink inside skill directory: {item}")
        if item.is_file():
            rel = item.relative_to(skill_dir).as_posix()
            hashes[rel] = sha256_file(item)
    return hashes


def canonical_skills_root(repo_root: Path) -> Path:
    return repo_root / "integrations" / "codex" / "plugin" / "real-world-interaction" / "skills"


def _is_strictly_inside(path: Path, root: Path) -> bool:
    return path != root and path.is_relative_to(root)


def discover_harness_skill_roots(home: Path) -> list[dict[str, str]]:
    """Discover all installed harness skill roots under `home` without touching unrelated dirs."""
    targets: list[dict[str, str]] = []
    seen: set[Path] = set()
    home_resolved = home.expanduser().resolve(strict=False)

    def add(harness: str, path: Path) -> None:
        expanded = path.expanduser()
        resolved = expanded.resolve(strict=False)
        # Allow legitimate in-home symlinks (e.g., Antigravity `config/skills -> ~/.gemini/config/skills`)
        # while strictly rejecting any symlink or traversal that escapes outside `home_resolved`.
        if not _is_strictly_inside(resolved, home_resolved):
            return
        if resolved not in seen:
            seen.add(resolved)
            targets.append({"harness": harness, "skills_root": str(resolved)})

    # 1. Claude Code installed plugin cache (authoritative installed_plugins.json,
    # strictly confined as a proper child under ~/.claude/plugins/ to reject root/traversal)
    claude_plugins_root = (home / ".claude" / "plugins").resolve(strict=False)
    claude_installed = claude_plugins_root / "installed_plugins.json"
    if _is_strictly_inside(claude_plugins_root, home_resolved) and claude_installed.is_file():
        try:
            data = json.loads(claude_installed.read_text(encoding="utf-8"))
            plugins = data.get("plugins", {}) if isinstance(data, dict) else {}
            if isinstance(plugins, dict):
                for key, entries in plugins.items():
                    if not isinstance(key, str) or not key.startswith("real-world-interaction@"):
                        continue
                    if isinstance(entries, list):
                        for entry in entries:
                            raw_path = entry.get("installPath") if isinstance(entry, dict) else None
                            if not isinstance(raw_path, str) or not raw_path.strip():
                                continue
                            candidate = Path(raw_path).expanduser().resolve(strict=False)
                            if _is_strictly_inside(candidate, claude_plugins_root):
                                add("claude-plugin-cache", candidate / "skills")
        except (OSError, ValueError):
            pass

    # 2. Claude Code local marketplace copy
    claude_mkt = (
        home
        / ".claude"
        / "local-marketplaces"
        / "destruction-era"
        / "plugins"
        / "real-world-interaction"
    )
    if claude_mkt.is_dir():
        add("claude-local-marketplace", claude_mkt / "skills")

    # 3. Codex plugin cache (active non-backup version directories)
    codex_cache = home / ".codex" / "plugins" / "cache" / "personal" / "real-world-interaction"
    if codex_cache.is_dir():
        for child in sorted(codex_cache.iterdir()):
            if child.is_dir() and not child.name.startswith(".") and "backup" not in child.name:
                add(f"codex-plugin-cache:{child.name}", child / "skills")

    # 4. Gemini CLI migrated plugin skills
    gemini_plugin = home / ".gemini" / "config" / "plugins" / "migrated-codex-settings"
    if gemini_plugin.is_dir():
        add("gemini-cli", gemini_plugin / "skills")

    # 5. T3 Code shared skills
    t3_dir = home / ".t3"
    if t3_dir.is_dir():
        add("t3-code", t3_dir / "skills")

    # 6. Antigravity provider instances under T3 Code
    ag_root = home / ".t3" / "userdata" / "providers" / "antigravity"
    if ag_root.is_dir():
        for inst in sorted(ag_root.iterdir()):
            cfg = inst / "config"
            if inst.is_dir() and cfg.is_dir():
                add(f"antigravity:{inst.name[:12]}", cfg / "skills")

    # 7. Magpie Library skills
    magpie_lib = home / ".config" / "magpie" / "library"
    if magpie_lib.is_dir():
        add("magpie-library", magpie_lib / "skills")

    return targets


def atomic_replace_dir(src_dir: Path, dst_dir: Path) -> None:
    """Atomically replace `dst_dir` with a fresh copy of `src_dir` inside `dst_dir.parent`."""
    dst_dir.parent.mkdir(parents=True, exist_ok=True)
    nonce = uuid.uuid4().hex[:10]
    staged = dst_dir.parent / f".rwi-sync-{dst_dir.name}-{nonce}"
    backup = dst_dir.parent / f".rwi-old-{dst_dir.name}-{nonce}"
    try:
        shutil.copytree(src_dir, staged, symlinks=False)
        if dst_dir.is_symlink():
            dst_dir.unlink()
        elif dst_dir.exists():
            dst_dir.rename(backup)
        try:
            staged.rename(dst_dir)
        except BaseException:
            if backup.exists() and not dst_dir.exists():
                backup.rename(dst_dir)
            raise
        if backup.exists():
            shutil.rmtree(backup)
    finally:
        if staged.exists():
            shutil.rmtree(staged, ignore_errors=True)


def atomic_replace_file(src_file: Path, dst_file: Path, mode: int = 0o755) -> None:
    dst_file.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(prefix=f".{dst_file.name}.tmp.", dir=dst_file.parent)
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(fd, "wb") as out_fh, src_file.open("rb") as in_fh:
            shutil.copyfileobj(in_fh, out_fh, 65536)
        os.chmod(tmp_path, mode)
        os.replace(tmp_path, dst_file)
    finally:
        if tmp_path.exists():
            tmp_path.unlink(missing_ok=True)


def atomic_swap_mcp_and_app(
    built_mcp: Path, prod_mcp: Path, staged_app: Path, prod_app: Path
) -> None:
    """Jointly swap `rwi-mcp` and `RWI Agent.app`, rolling back BOTH if either rename fails."""
    prod_mcp.parent.mkdir(parents=True, exist_ok=True)
    nonce = uuid.uuid4().hex[:10]
    staged_mcp = prod_mcp.parent / f".rwi-mcp-stage-{nonce}"
    old_mcp = prod_mcp.parent / f".rwi-mcp-old-{nonce}"
    old_app = prod_app.parent / f".rwi-agent-old-{nonce}"
    mcp_swapped = False
    had_old_mcp = False
    app_moved_out = False
    try:
        shutil.copy2(built_mcp, staged_mcp)
        os.chmod(staged_mcp, 0o755)
        if prod_mcp.exists() or prod_mcp.is_symlink():
            prod_mcp.rename(old_mcp)
            had_old_mcp = True
        staged_mcp.rename(prod_mcp)
        mcp_swapped = True

        if prod_app.exists() or prod_app.is_symlink():
            prod_app.rename(old_app)
            app_moved_out = True
        staged_app.rename(prod_app)
    except BaseException:
        if app_moved_out and old_app.exists() and not prod_app.exists():
            try:
                old_app.rename(prod_app)
            except OSError:
                pass
        if mcp_swapped:
            try:
                if had_old_mcp and old_mcp.exists():
                    old_mcp.rename(prod_mcp)
                elif not had_old_mcp and prod_mcp.exists():
                    prod_mcp.unlink()
            except OSError:
                pass
        elif had_old_mcp and old_mcp.exists() and not prod_mcp.exists():
            try:
                old_mcp.rename(prod_mcp)
            except OSError:
                pass
        raise
    else:
        if old_mcp.exists():
            try:
                old_mcp.unlink()
            except OSError:
                pass
        if old_app.exists():
            shutil.rmtree(old_app, ignore_errors=True)
    finally:
        if staged_mcp.exists():
            try:
                staged_mcp.unlink()
            except OSError:
                pass


def parse_version_banner(output: str) -> dict[str, str | int] | None:
    line = output.strip().splitlines()[0].strip() if output.strip() else ""
    m = VERSION_RE.match(line)
    if not m:
        return None
    return {
        "component": m.group(1),
        "version": m.group(2),
        "git_sha": m.group(3),
        "protocol_version": int(m.group(4)),
        "raw": line,
    }


def probe_binary_version(binary: Path) -> dict[str, object]:
    if not binary.is_file():
        return {"exists": False, "path": str(binary)}
    digest = sha256_file(binary)
    proc = subprocess.run(
        [str(binary), "--version"],
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    parsed = parse_version_banner(proc.stdout) if proc.returncode == 0 else None
    return {
        "exists": True,
        "path": str(binary),
        "size": binary.stat().st_size,
        "sha256": digest,
        "version_ok": parsed is not None,
        "parsed": parsed,
        "stderr": proc.stderr.strip(),
    }


def resolve_signing_cert(explicit_cert: str | None) -> str:
    candidate = explicit_cert or os.environ.get("RWI_MACOS_SIGN_CERT")
    if candidate:
        if not HEX40_RE.match(candidate):
            raise ValueError("Signing certificate must be a 40-hex SHA-1 fingerprint.")
        return candidate.upper()
    proc = subprocess.run(
        ["security", "find-identity", "-v", "-p", "codesigning"],
        capture_output=True,
        text=True,
        timeout=10,
        check=True,
    )
    for line in proc.stdout.splitlines():
        if f'"{DEFAULT_CERT_CN}"' in line:
            m = re.search(r"\b([0-9A-Fa-f]{40})\b", line)
            if m:
                return m.group(1).upper()
    raise RuntimeError(
        f"No explicit --cert / RWI_MACOS_SIGN_CERT provided and '{DEFAULT_CERT_CN}' identity not found."
    )


def extract_app_cert_sha1(app_path: Path) -> str | None:
    """Extract leaf codesigning certificate DER via `codesign` and return uppercase SHA-1."""
    with tempfile.TemporaryDirectory(prefix=".rwi-cert-") as tmp:
        prefix = Path(tmp) / "cert"
        proc = subprocess.run(
            ["/usr/bin/codesign", "-d", f"--extract-certificates={prefix}", str(app_path)],
            capture_output=True,
            text=True,
            check=False,
        )
        leaf = Path(f"{prefix}0")
        if proc.returncode != 0 or not leaf.is_file():
            return None
        return hashlib.sha1(leaf.read_bytes()).hexdigest().upper()


def deploy_macos_binaries(
    repo_root: Path,
    prefix: Path,
    *,
    cert: str,
    skip_build: bool,
    restart_launchd: bool,
) -> dict[str, object]:
    if not skip_build:
        subprocess.run(
            ["cargo", "build", "--release", "--locked", "--offline", "-p", "rwi-mcp", "-p", "rwi-agent"],
            cwd=repo_root,
            check=True,
        )

    built_mcp = repo_root / "target" / "release" / "rwi-mcp"
    built_agent = repo_root / "target" / "release" / "rwi-agent"
    for b in (built_mcp, built_agent):
        if not b.is_file():
            raise FileNotFoundError(f"Built binary missing: {b}")

    prod_mcp = prefix / "client-v1" / "bin" / "rwi-mcp"
    agent_root = prefix / "agent-mac-v1"
    prod_app = agent_root / APP_BUNDLE_NAME
    existing_plist = prod_app / "Contents" / "Info.plist"
    if not existing_plist.is_file():
        raise FileNotFoundError(f"Existing production Info.plist not found: {existing_plist}")

    # 1. Stage clean 4-file RWI Agent.app, sign, strictly verify AND check cert SHA-1
    # BEFORE touching either live rwi-mcp or live RWI Agent.app (prevents split-brain on failure).
    stage_parent = Path(tempfile.mkdtemp(prefix=".rwi-agent-stage-", dir=agent_root))
    try:
        staged_app = stage_parent / APP_BUNDLE_NAME
        (staged_app / "Contents" / "MacOS").mkdir(parents=True)
        shutil.copy2(existing_plist, staged_app / "Contents" / "Info.plist")
        shutil.copy2(built_agent, staged_app / "Contents" / "MacOS" / "rwi-agent")
        os.chmod(staged_app / "Contents" / "MacOS" / "rwi-agent", 0o755)

        sign_script = repo_root / "tools" / "sign_rwi_macos_app.sh"
        subprocess.run([str(sign_script), str(staged_app), cert], cwd=repo_root, check=True)
        subprocess.run(
            ["/usr/bin/codesign", "--verify", "--strict", "--deep", str(staged_app)],
            check=True,
        )
        actual_cert = extract_app_cert_sha1(staged_app)
        if actual_cert != cert.upper():
            raise RuntimeError(f"Signed app cert SHA-1 mismatch: got {actual_cert}, expected {cert}")
        staged_files = sorted(
            p.relative_to(staged_app).as_posix() for p in staged_app.rglob("*") if p.is_file()
        )
        expected_files = [
            "Contents/Info.plist",
            "Contents/MacOS/rwi-agent",
            "Contents/Resources/RWI.icns",
            "Contents/_CodeSignature/CodeResources",
        ]
        if staged_files != expected_files:
            raise RuntimeError(f"Staged app bundle files mismatch: {staged_files}")

        # Archive prior .app bundle as tar.gz outside agent-mac-v1 so LaunchServices sees no duplicate.
        rollback_dir = prefix / "rollback" / datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        rollback_dir.mkdir(parents=True, exist_ok=True)
        rollback_tar = rollback_dir / "RWI-Agent-app.tar.gz"
        with tarfile.open(rollback_tar, "w:gz") as tar:
            tar.add(prod_app, arcname=APP_BUNDLE_NAME)

        # 2. Only after RWI Agent.app is verified and rollback is archived, jointly swap both.
        atomic_swap_mcp_and_app(built_mcp, prod_mcp, staged_app, prod_app)
    finally:
        shutil.rmtree(stage_parent, ignore_errors=True)

    launchd_status = None
    if restart_launchd:
        uid = os.getuid()
        subprocess.run(
            ["launchctl", "kickstart", "-k", f"gui/{uid}/{LAUNCHD_LABEL}"],
            check=True,
        )
        proc = subprocess.run(
            ["launchctl", "print", f"gui/{uid}/{LAUNCHD_LABEL}"],
            capture_output=True,
            text=True,
            check=False,
        )
        pid_match = re.search(r"\bpid\s*=\s*(\d+)", proc.stdout)
        state_match = re.search(r"\bstate\s*=\s*(\S+)", proc.stdout)
        launchd_status = {
            "state": state_match.group(1) if state_match else "unknown",
            "pid": int(pid_match.group(1)) if pid_match else None,
        }

    return {
        "rwi_mcp": str(prod_mcp),
        "rwi_agent_app": str(prod_app),
        "cert_sha1": cert,
        "launchd": launchd_status,
    }


def _is_preserved_in_home_skill_symlink(
    dst_skill: Path,
    skill_name: str,
    home_resolved: Path,
    discovered_roots: set[Path],
) -> bool:
    """Return True iff `dst_skill` is a symlink strictly inside `home_resolved` pointing to
    the same skill under another discovered harness root (e.g. Magpie-managed
    `~/.gemini/config/skills/<skill> -> ~/.config/magpie/library/skills/<skill>`)."""
    if not dst_skill.is_symlink():
        return False
    resolved = dst_skill.resolve(strict=False)
    return (
        _is_strictly_inside(resolved, home_resolved)
        and resolved.name == skill_name
        and resolved.parent in discovered_roots
    )


def sync_skills(
    repo_root: Path,
    home: Path,
    *,
    dry_run: bool = False,
) -> list[dict[str, object]]:
    src_root = canonical_skills_root(repo_root)
    for name in SKILL_NAMES:
        if not (src_root / name / "SKILL.md").is_file():
            raise FileNotFoundError(f"Canonical skill missing: {src_root / name / 'SKILL.md'}")
    targets = discover_harness_skill_roots(home)
    home_resolved = home.expanduser().resolve(strict=False)
    discovered_roots = {Path(t["skills_root"]).resolve(strict=False) for t in targets}
    written_resolved_skills: set[Path] = set()
    results: list[dict[str, object]] = []
    for target in targets:
        dst_root = Path(target["skills_root"])
        synced = []
        preserved_symlinks = []
        for name in SKILL_NAMES:
            src_skill = src_root / name
            dst_skill = dst_root / name
            if _is_preserved_in_home_skill_symlink(
                dst_skill, name, home_resolved, discovered_roots
            ):
                preserved_symlinks.append(name)
                synced.append(name)
                continue
            if dst_skill.is_symlink():
                resolved_link = dst_skill.resolve(strict=False)
                if not _is_strictly_inside(resolved_link, home_resolved):
                    raise ValueError(
                        f"Refusing symlinked skill dir escaping home: {dst_skill} -> {resolved_link}"
                    )
            resolved_dst = dst_skill.resolve(strict=False)
            if resolved_dst in written_resolved_skills:
                synced.append(name)
                continue
            if not dry_run:
                atomic_replace_dir(src_skill, dst_skill)
            written_resolved_skills.add(resolved_dst)
            synced.append(name)
        entry: dict[str, object] = {
            "harness": target["harness"],
            "skills_root": str(dst_root),
            "skills": synced,
            "written": not dry_run,
        }
        if preserved_symlinks:
            entry["preserved_symlinks"] = preserved_symlinks
        results.append(entry)
    return results


def verify_lockstep(
    repo_root: Path,
    prefix: Path,
    home: Path,
    *,
    check_codesign: bool = True,
    check_binaries: bool = True,
    expected_cert: str | None = None,
    cert_resolve_error: str | None = None,
) -> dict[str, object]:
    drifts: list[dict[str, object]] = []
    src_root = canonical_skills_root(repo_root)
    canonical_hashes: dict[str, dict[str, str]] = {}
    for name in SKILL_NAMES:
        canonical_hashes[name] = collect_skill_tree_hashes(src_root / name)
        if "SKILL.md" not in canonical_hashes[name]:
            drifts.append({"kind": "canonical_skill_missing", "skill": name})

    # Verify standalone codex skill mirror exists & carries bilingual frontmatter
    standalone_skill = repo_root / "integrations" / "codex" / "skills" / "real-world-interaction" / "SKILL.md"
    if not standalone_skill.is_file():
        drifts.append({"kind": "standalone_skill_missing", "path": str(standalone_skill)})

    # Verify every harness skill root
    harness_reports = []
    home_resolved = home.expanduser().resolve(strict=False)
    discovered_targets = discover_harness_skill_roots(home)
    for target in discovered_targets:
        dst_root = Path(target["skills_root"])
        skill_statuses = {}
        for name in SKILL_NAMES:
            dst_skill = dst_root / name
            if dst_skill.is_symlink() and not _is_strictly_inside(
                dst_skill.resolve(strict=False), home_resolved
            ):
                actual = {}
                drifts.append(
                    {
                        "kind": "skill_symlink_rejected",
                        "harness": target["harness"],
                        "skill": name,
                        "error": f"Skill dir symlink escapes home: {dst_skill}",
                    }
                )
            else:
                try:
                    actual = collect_skill_tree_hashes(dst_skill)
                except ValueError as err:
                    actual = {}
                    drifts.append(
                        {
                            "kind": "skill_symlink_rejected",
                            "harness": target["harness"],
                            "skill": name,
                            "error": str(err),
                        }
                    )
            expected = canonical_hashes[name]
            matched = actual == expected
            if not matched:
                drifts.append(
                    {
                        "kind": "skill_sha256_drift",
                        "harness": target["harness"],
                        "skills_root": str(dst_root),
                        "skill": name,
                        "expected_skill_md": expected.get("SKILL.md"),
                        "actual_skill_md": actual.get("SKILL.md"),
                    }
                )
            skill_statuses[name] = {
                "matched": matched,
                "skill_md_sha256": actual.get("SKILL.md"),
            }
        harness_reports.append(
            {
                "harness": target["harness"],
                "skills_root": str(dst_root),
                "skills": skill_statuses,
            }
        )

    binaries_report: dict[str, object] = {}
    if check_binaries:
        prod_mcp = prefix / "client-v1" / "bin" / "rwi-mcp"
        prod_app = prefix / "agent-mac-v1" / APP_BUNDLE_NAME
        prod_agent = prod_app / "Contents" / "MacOS" / "rwi-agent"

        mcp_info = probe_binary_version(prod_mcp)
        agent_info = probe_binary_version(prod_agent)
        binaries_report["rwi_mcp"] = mcp_info
        binaries_report["rwi_agent"] = agent_info

        if not mcp_info.get("exists"):
            drifts.append({"kind": "binary_missing", "component": "rwi-mcp", "path": str(prod_mcp)})
        if not agent_info.get("exists"):
            drifts.append({"kind": "binary_missing", "component": "rwi-agent", "path": str(prod_agent)})

        mcp_parsed = mcp_info.get("parsed") if isinstance(mcp_info, dict) else None
        agent_parsed = agent_info.get("parsed") if isinstance(agent_info, dict) else None
        if mcp_info.get("exists") and not mcp_parsed:
            drifts.append({"kind": "version_flag_unsupported", "component": "rwi-mcp"})
        if agent_info.get("exists") and not agent_parsed:
            drifts.append({"kind": "version_flag_unsupported", "component": "rwi-agent"})
        if isinstance(mcp_parsed, dict) and isinstance(agent_parsed, dict):
            if (
                mcp_parsed["version"] != agent_parsed["version"]
                or mcp_parsed["git_sha"] != agent_parsed["git_sha"]
                or mcp_parsed["protocol_version"] != agent_parsed["protocol_version"]
            ):
                drifts.append(
                    {
                        "kind": "binary_version_drift",
                        "rwi_mcp": mcp_parsed,
                        "rwi_agent": agent_parsed,
                    }
                )

        if check_codesign and prod_app.is_dir():
            app_files = sorted(
                p.relative_to(prod_app).as_posix() for p in prod_app.rglob("*") if p.is_file()
            )
            cs = subprocess.run(
                ["/usr/bin/codesign", "--verify", "--strict", "--deep", str(prod_app)],
                capture_output=True,
                text=True,
                check=False,
            )
            binaries_report["codesign_ok"] = cs.returncode == 0
            binaries_report["app_file_count"] = len(app_files)
            cert_sha1 = extract_app_cert_sha1(prod_app)
            binaries_report["cert_sha1"] = cert_sha1
            if cs.returncode != 0:
                drifts.append({"kind": "codesign_failed", "stderr": cs.stderr.strip()})
            if cert_resolve_error:
                drifts.append(
                    {"kind": "expected_cert_unavailable", "error": cert_resolve_error}
                )
            if cert_sha1 is None:
                drifts.append({"kind": "codesign_cert_missing"})
            elif expected_cert and cert_sha1 != expected_cert.upper():
                drifts.append(
                    {
                        "kind": "codesign_cert_mismatch",
                        "expected": expected_cert.upper(),
                        "actual": cert_sha1,
                    }
                )
            if len(app_files) != 4:
                drifts.append({"kind": "unexpected_app_files", "files": app_files})
        elif check_codesign and cert_resolve_error:
            drifts.append({"kind": "expected_cert_unavailable", "error": cert_resolve_error})

    return {
        "ok": len(drifts) == 0,
        "canonical_skill_md_sha256": {
            name: canonical_hashes[name].get("SKILL.md") for name in SKILL_NAMES
        },
        "binaries": binaries_report,
        "harnesses": harness_reports,
        "drifts": drifts,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parents[1],
        help="Repository root path.",
    )
    parser.add_argument(
        "--prefix",
        type=Path,
        default=Path.home() / "Library" / "Application Support" / "RealWorldInteraction",
        help="macOS production install root.",
    )
    parser.add_argument(
        "--home",
        type=Path,
        default=Path.home(),
        help="User home directory containing AI harness skill roots.",
    )
    parser.add_argument("--cert", type=str, default=None, help="40-hex macOS codesign SHA-1.")
    parser.add_argument("--skip-build", action="store_true", help="Use existing target/release binaries.")
    parser.add_argument("--skills-only", action="store_true", help="Sync and verify Skills only.")
    parser.add_argument("--verify-only", action="store_true", help="Read-only lockstep audit.")
    parser.add_argument("--dry-run", action="store_true", help="Show plan without writing.")
    parser.add_argument("--no-restart", action="store_true", help="Do not restart launchd agent.")
    args = parser.parse_args(argv)

    repo_root = args.repo_root.resolve()
    prefix = args.prefix.expanduser()
    home = args.home.expanduser()

    report: dict[str, object] = {
        "mode": (
            "verify_only"
            if args.verify_only
            else ("dry_run" if args.dry_run else ("skills_only" if args.skills_only else "full_sync"))
        )
    }

    if args.verify_only:
        expected_cert = None
        cert_resolve_error = None
        if sys.platform == "darwin" and not args.skills_only:
            try:
                expected_cert = resolve_signing_cert(args.cert)
            except (RuntimeError, ValueError, subprocess.SubprocessError) as err:
                cert_resolve_error = str(err)
        verification = verify_lockstep(
            repo_root,
            prefix,
            home,
            check_binaries=not args.skills_only,
            check_codesign=(sys.platform == "darwin" and not args.skills_only),
            expected_cert=expected_cert,
            cert_resolve_error=cert_resolve_error,
        )
        report["verification"] = verification
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 0 if verification["ok"] else 1

    resolved_cert = None
    if not args.skills_only and not args.dry_run:
        resolved_cert = resolve_signing_cert(args.cert)
        report["deploy"] = deploy_macos_binaries(
            repo_root,
            prefix,
            cert=resolved_cert,
            skip_build=args.skip_build,
            restart_launchd=not args.no_restart,
        )

    report["skills_sync"] = sync_skills(repo_root, home, dry_run=args.dry_run)
    verification = verify_lockstep(
        repo_root,
        prefix,
        home,
        check_binaries=not args.skills_only and not args.dry_run,
        check_codesign=(sys.platform == "darwin" and not args.skills_only and not args.dry_run),
        expected_cert=resolved_cert,
    )
    report["verification"] = verification
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if (args.dry_run or verification["ok"]) else 1


if __name__ == "__main__":
    raise SystemExit(main())
