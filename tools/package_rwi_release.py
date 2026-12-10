#!/usr/bin/env python3
"""Operator/CI-only release artifact packaging; MCP runtime and native execution remain Rust.

Assembles already-built Rust binaries for one target triple into a deterministic
archive (.tar.gz for macOS, .zip for Windows) with a MANIFEST.json, an in-bundle
SHA256SUMS, install/pairing templates, the Codex plugin source and a sidecar
``<archive>.sha256``. It never builds, signs, notarizes, installs, starts a
service, changes OS permissions, creates a Git tag or publishes a GitHub Release.
"""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import plistlib
import shutil
import stat
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
PRODUCT = "rwi"
APP_NAME = "RWI Agent.app"
APP_BUNDLE_ID = "com.destroyedteam.real-world-interaction.agent"

# Single source of truth for CI (`--print-cargo-args`) and packaging.
# Pairing/provisioning tools rely on Unix private-file support, so Windows
# bundles carry only the gateway and the device agent; a Windows agent imports
# a bundle produced on the Unix pairing host (rwi-agent-package).
TARGETS = {
    "aarch64-apple-darwin": {
        "platform": "macos",
        "archive": "tar.gz",
        "exe_suffix": "",
        "packages": ["rwi-mcp", "rwi-agent", "rwi-link-trust"],
        "bins": ["rwi-mcp", "rwi-agent", "rwi-agent-package",
                 "rwi-link-provision", "rwi-link-renew"],
        "app_bins": ["rwi-agent"],
        "installer": "install-macos.sh",
        "extras": ["com.destroyedteam.real-world-interaction.agent.plist.template"],
    },
    "x86_64-pc-windows-msvc": {
        "platform": "windows",
        "archive": "zip",
        "exe_suffix": ".exe",
        "packages": ["rwi-mcp", "rwi-agent"],
        "bins": ["rwi-mcp", "rwi-agent"],
        "app_bins": [],
        "installer": "install-windows.ps1",
        "extras": [],
    },
    "aarch64-pc-windows-msvc": {
        "platform": "windows",
        "archive": "zip",
        "exe_suffix": ".exe",
        "packages": ["rwi-mcp", "rwi-agent"],
        "bins": ["rwi-mcp", "rwi-agent"],
        "app_bins": [],
        "installer": "install-windows.ps1",
        "extras": [],
    },
}

# Source files copied with their repository-relative layout so bundled helper
# scripts (plugin packager, macOS signing) find their siblings unchanged.
SHARED_SOURCES = [
    "LICENSE",
    "tools/package_rwi_plugin.py",
    "integrations/codex/plugin/real-world-interaction",
    "integrations/codex/skills/real-world-interaction",
]
MACOS_SOURCES = ["tools/sign_rwi_macos_app.sh", "integrations/macos/assets/RWI.icns"]
FORBIDDEN_SUFFIXES = {".pem", ".key", ".p12", ".pfx", ".env", ".sqlite"}
FORBIDDEN_MARKERS = (b"-----BEGIN PRIVATE KEY", b"-----BEGIN RSA PRIVATE KEY",
                     b"-----BEGIN EC PRIVATE KEY", b"-----BEGIN ENCRYPTED PRIVATE KEY")
DEFAULT_EPOCH = 315532800  # 1980-01-01, the earliest ZIP timestamp.


def workspace_version(root=ROOT):
    manifest = tomllib.loads((Path(root) / "Cargo.toml").read_text(encoding="utf-8"))
    return manifest["workspace"]["package"]["version"]


def cargo_args(target):
    spec = TARGETS[target]
    args = ["build", "--release", "--locked", "--target", target]
    for package in spec["packages"]:
        args += ["-p", package]
    for binary in spec["bins"]:
        args += ["--bin", binary]
    return args


def _sha256(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _copy_source(relative, staging, root):
    source = Path(root) / relative
    if source.is_symlink() or not source.exists():
        raise ValueError(f"Release source missing or symlinked: {relative}")
    destination = staging / relative
    destination.parent.mkdir(parents=True, exist_ok=True)
    if source.is_dir():
        for path in source.rglob("*"):
            if path.is_symlink():
                raise ValueError(f"Release source must not contain symlinks: {path}")
        shutil.copytree(source, destination, ignore=shutil.ignore_patterns(
            "__pycache__", ".DS_Store", "*.pyc"))
    else:
        shutil.copy2(source, destination)


def _app_bundle(staging, binary, version, root):
    app = staging / APP_NAME / "Contents"
    (app / "MacOS").mkdir(parents=True)
    (app / "Resources").mkdir()
    shutil.copy2(binary, app / "MacOS" / binary.name)
    shutil.copy2(root / "integrations/macos/assets/RWI.icns", app / "Resources" / "RWI.icns")
    info = {
        "CFBundleIdentifier": APP_BUNDLE_ID,
        "CFBundleName": "RWI Agent",
        "CFBundleDisplayName": "Real World Interaction Agent",
        "CFBundleExecutable": binary.name,
        "CFBundleIconFile": "RWI.icns",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version.split("-", 1)[0],
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "13.0",
        "LSUIElement": True,
    }
    (app / "Info.plist").write_bytes(plistlib.dumps(info, sort_keys=True))


def _guard_secrets(staging):
    for path in staging.rglob("*"):
        if not path.is_file():
            continue
        if path.suffix.lower() in FORBIDDEN_SUFFIXES or path.name.startswith(".env"):
            raise ValueError(f"Refusing to package credential-like file: {path.name}")
        data = path.read_bytes()
        if any(marker in data for marker in FORBIDDEN_MARKERS):
            raise ValueError(f"Refusing to package private key material: {path.name}")


def _files(staging):
    return sorted(p for p in staging.rglob("*") if p.is_file())


def _is_executable(path, staging, _spec):
    relative = path.relative_to(staging).as_posix()
    return (relative.startswith("bin/") or "/Contents/MacOS/" in relative
            or relative.endswith(".sh"))


def _write_tar_gz(staging, archive, epoch, spec):
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as tar:
        directories = sorted({p.relative_to(staging.parent) for p in staging.rglob("*") if p.is_dir()}
                             | {Path(staging.name)})
        entries = [(d, None) for d in directories] + [
            (p.relative_to(staging.parent), p) for p in _files(staging)]
        for name, path in sorted(entries, key=lambda item: item[0].as_posix()):
            info = tarfile.TarInfo(name.as_posix())
            info.mtime, info.uid, info.gid, info.uname, info.gname = epoch, 0, 0, "", ""
            if path is None:
                info.type, info.mode = tarfile.DIRTYPE, 0o755
                tar.addfile(info)
                continue
            data = path.read_bytes()
            info.size = len(data)
            info.mode = 0o755 if _is_executable(path, staging, spec) else 0o644
            tar.addfile(info, io.BytesIO(data))
    with archive.open("wb") as handle:
        with gzip.GzipFile(filename="", mode="wb", fileobj=handle, mtime=epoch, compresslevel=9) as gz:
            gz.write(raw.getvalue())


def _write_zip(staging, archive, epoch, spec):
    import time
    stamp = time.gmtime(max(epoch, DEFAULT_EPOCH))[:6]
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for path in _files(staging):
            name = path.relative_to(staging.parent).as_posix()
            info = zipfile.ZipInfo(name, date_time=stamp)
            mode = 0o755 if _is_executable(path, staging, spec) else 0o644
            info.external_attr = (stat.S_IFREG | mode) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(info, path.read_bytes())


def package_release(target, bin_dir, out_dir, *, commit=None, version=None,
                    replace=False, root=ROOT, epoch=None):
    if target not in TARGETS:
        raise ValueError(f"Unsupported target {target!r}; expected one of {sorted(TARGETS)}")
    spec = TARGETS[target]
    root = Path(root).resolve(strict=True)
    bin_dir = Path(bin_dir).resolve(strict=True)
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    out_dir = out_dir.resolve(strict=True)
    version = version or workspace_version(root)
    if commit is not None and not (len(commit) in (40, 64) and all(c in "0123456789abcdef" for c in commit)):
        raise ValueError("--commit must be a full lowercase Git object id")
    if epoch is None:
        epoch = int(os.environ.get("SOURCE_DATE_EPOCH", DEFAULT_EPOCH))
    stem = f"{PRODUCT}-{version}-{target}"
    archive = out_dir / f"{stem}.{spec['archive']}"
    sidecar = out_dir / f"{archive.name}.sha256"
    for existing in (archive, sidecar):
        if existing.exists() and not replace:
            raise ValueError(f"Refusing to replace existing {existing.name} without --replace")
    binaries = []
    for name in spec["bins"]:
        path = bin_dir / f"{name}{spec['exe_suffix']}"
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"Required release binary missing: {path.name}")
        binaries.append(path)
    work = Path(tempfile.mkdtemp(prefix=".rwi-release-", dir=out_dir))
    try:
        staging = work / stem
        (staging / "bin").mkdir(parents=True)
        for path in binaries:
            stem_name = path.name[: -len(spec["exe_suffix"])] if spec["exe_suffix"] else path.name
            if stem_name in spec["app_bins"]:
                _app_bundle(staging, path, version, root)
            else:
                shutil.copy2(path, staging / "bin" / path.name)
        sources = SHARED_SOURCES + (MACOS_SOURCES if spec["platform"] == "macos" else [])
        for relative in sources:
            _copy_source(relative, staging, root)
        templates = root / "tools/release"
        shutil.copy2(templates / spec["installer"], staging / spec["installer"])
        shutil.copy2(templates / "INSTALL.md", staging / "INSTALL.md")
        shutil.copy2(templates / "THIRD_PARTY_NOTICES.md", staging / "THIRD_PARTY_NOTICES.md")
        for extra in spec["extras"]:
            (staging / "templates").mkdir(exist_ok=True)
            shutil.copy2(templates / extra, staging / "templates" / extra)
        _guard_secrets(staging)
        files = [{"path": p.relative_to(staging).as_posix(), "size": p.stat().st_size,
                  "sha256": _sha256(p)} for p in _files(staging)]
        manifest = {
            "schema": "rwi-release-manifest.v1", "product": "Real World Interaction",
            "version": version, "target": target, "platform": spec["platform"],
            "commit": commit, "binaries": spec["bins"], "files": files,
            "signed": False, "notarized": False, "git_tag_created": False,
            "github_release_published": False, "credentials_included": False,
            "note": "Development candidate artifact; operator signing/pairing required.",
        }
        (staging / "MANIFEST.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
        sums = "".join(f"{f['sha256']}  {f['path']}\n" for f in files)
        (staging / "SHA256SUMS").write_text(sums)
        temporary = work / archive.name
        if spec["archive"] == "tar.gz":
            _write_tar_gz(staging, temporary, epoch, spec)
        else:
            _write_zip(staging, temporary, epoch, spec)
        digest = _sha256(temporary)
        os.replace(temporary, archive)
        sidecar.write_text(f"{digest}  {archive.name}\n")
    finally:
        shutil.rmtree(work, ignore_errors=True)
    return {"archive": str(archive), "sha256": digest, "sha256_file": str(sidecar),
            "target": target, "version": version, "commit": commit,
            "file_count": len(files) + 2, "signed": False,
            "git_tag_created": False, "github_release_published": False}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True, choices=sorted(TARGETS))
    parser.add_argument("--print-cargo-args", action="store_true",
                        help="Print the cargo build arguments for --target and exit.")
    parser.add_argument("--bin-dir", type=Path)
    parser.add_argument("--out-dir", type=Path)
    parser.add_argument("--commit")
    parser.add_argument("--version")
    parser.add_argument("--replace", action="store_true")
    args = parser.parse_args(argv)
    if args.print_cargo_args:
        print(" ".join(cargo_args(args.target)))
        return 0
    if args.bin_dir is None or args.out_dir is None:
        parser.error("--bin-dir and --out-dir are required unless --print-cargo-args is used")
    print(json.dumps(package_release(args.target, args.bin_dir, args.out_dir, commit=args.commit,
                                     version=args.version, replace=args.replace), indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
