"""Operator-only packaging; the MCP runtime and native execution remain Rust."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import tempfile
import uuid

NAME = "real-world-interaction"
SERVER_KEY = "real_world_interaction"
SOURCE = Path(__file__).resolve().parents[1] / "integrations/codex/plugin" / NAME


def _validate_runtime_paths(binary, profile):
    binary, profile = Path(binary), Path(profile)
    if not binary.is_absolute() or not profile.is_absolute():
        raise ValueError("Use explicit absolute installation paths")
    binary, profile = binary.resolve(strict=True), profile.resolve(strict=True)
    if not binary.is_file() or not os.access(binary, os.X_OK) or not profile.is_file():
        raise ValueError("An executable Rust adapter and an existing private profile are required")
    binary_hash = hashlib.sha256()
    with binary.open("rb") as stream:
        for chunk in iter(lambda: stream.read(65536), b""):
            binary_hash.update(chunk)
    return binary, profile, binary_hash.hexdigest()


def package_mcp_json(binary, profile, output, *, replace=False):
    """Emit a host-neutral mcpServers JSON file for non-Codex MCP hosts
    (T3 Code / Antigravity, Claude Code, OpenCode, Cursor, Zed). Omits
    Codex-specific env hashes so binary upgrades at a stable install path
    do not leave stale config metadata behind."""
    output = Path(output)
    if not output.is_absolute():
        raise ValueError("Use explicit absolute installation paths")
    binary, profile, revision = _validate_runtime_paths(binary, profile)
    if output.is_symlink() or output.suffix != ".json":
        raise ValueError("Output must be a regular .json file path, not a symlink")
    output = output.parent.resolve(strict=True) / output.name
    if output in (binary, profile):
        raise ValueError("MCP JSON output must not overwrite the binary or private profile")
    if output.exists():
        if not replace or not output.is_file():
            raise ValueError("Refusing to replace an existing file without --replace")
    entry = {
        "mcpServers": {
            SERVER_KEY: {
                "command": str(binary),
                "args": ["--profile", str(profile)],
            }
        }
    }
    payload = json.dumps(entry, indent=2) + "\n"
    fd, tmp_name = tempfile.mkstemp(prefix=".rwi-mcp-", suffix=".json", dir=output.parent)
    tmp_path = Path(tmp_name)
    backup = None
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(payload)
        if output.exists():
            backup = output.with_name(output.name + ".backup-" + uuid.uuid4().hex)
            output.rename(backup)
        try:
            tmp_path.rename(output)
        except BaseException:
            if backup is not None:
                backup.rename(output)
            raise
    finally:
        if tmp_path.exists():
            tmp_path.unlink()
    return {
        "format": "mcp-json",
        "config": str(output),
        "backup": str(backup) if backup else None,
        "credentials_copied": False,
        "runtime_started": False,
        "binary_sha256": revision,
    }


def package(binary, profile, output, *, source=SOURCE, replace=False):
    output = Path(output)
    if not output.is_absolute():
        raise ValueError("Use explicit absolute installation paths")
    binary, profile, revision = _validate_runtime_paths(binary, profile)
    if output.name != NAME or output.is_symlink():
        raise ValueError("Output must be a real directory named real-world-interaction")
    output = output.parent.resolve(strict=True) / output.name
    source = Path(source).resolve(strict=True)
    if output == source or output.is_relative_to(source) or source.is_relative_to(output):
        raise ValueError("Installation must be separate from canonical source")
    if binary.is_relative_to(output) or profile.is_relative_to(output):
        raise ValueError("Binary, profile and identity stay outside the plugin bundle")
    for p in source.rglob("*"):
        if p.is_symlink():
            raise ValueError("Plugin source must not contain symlinks")
    if output.exists():
        if not replace or json.loads((output / ".codex-plugin/plugin.json").read_text())["name"] != NAME:
            raise ValueError("Refusing to replace an unrelated or unapproved directory")
    staging = Path(tempfile.mkdtemp(prefix=".rwi-plugin-", dir=output.parent))
    backup = None
    try:
        shutil.copytree(source, staging, dirs_exist_ok=True)
        entry = {"mcpServers": {SERVER_KEY: {
            "command": str(binary), "args": ["--profile", str(profile)],
            # Configuration identity, not authorization or an automatic-reload guarantee.
            "env": {"RWI_MCP_BINARY_SHA256": revision}}}}
        (staging / ".mcp.json").write_text(json.dumps(entry, indent=2) + "\n")
        if output.exists():
            backup = output.with_name(".rwi-plugin-backup-" + uuid.uuid4().hex)
            output.rename(backup)
        try:
            staging.rename(output)
        except BaseException:
            if backup is not None:
                backup.rename(output)
            raise
    finally:
        if staging.exists():
            shutil.rmtree(staging)
    return {"plugin": str(output), "backup": str(backup) if backup else None,
            "credentials_copied": False, "runtime_started": False,
            "binary_sha256": revision}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("binary", "profile", "output"):
        parser.add_argument("--" + key, required=True, type=Path)
    parser.add_argument(
        "--format",
        choices=("codex-plugin", "mcp-json"),
        default="codex-plugin",
        help="Packaging format: Codex plugin bundle (default) or host-neutral mcpServers JSON.",
    )
    parser.add_argument("--replace", action="store_true")
    args = parser.parse_args()
    if args.format == "mcp-json":
        print(json.dumps(package_mcp_json(args.binary, args.profile, args.output, replace=args.replace)))
    else:
        print(json.dumps(package(args.binary, args.profile, args.output, replace=args.replace)))
