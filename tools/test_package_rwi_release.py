import hashlib
import io
import json
import os
from pathlib import Path
import plistlib
import tarfile
import tempfile
import unittest
import zipfile

import package_rwi_release as release


class ReleasePackagingTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.out = self.root / "dist"

    def _bins(self, target, extra=None):
        spec = release.TARGETS[target]
        folder = self.root / f"bins-{target}"
        folder.mkdir()
        for name in spec["bins"]:
            path = folder / f"{name}{spec['exe_suffix']}"
            path.write_bytes(f"offline fixture {name}; never executed".encode())
            path.chmod(0o755)
        if extra:
            (folder / extra[0]).write_bytes(extra[1])
        return folder

    def test_cargo_args_cover_every_packaged_binary(self):
        for target, spec in release.TARGETS.items():
            args = release.cargo_args(target)
            self.assertEqual(args[:5], ["build", "--release", "--locked", "--target", target])
            for name in spec["bins"]:
                self.assertIn(name, args)
        self.assertNotIn("rwi-link-provision", release.cargo_args("x86_64-pc-windows-msvc"))

    def test_macos_tarball_has_app_bundle_manifest_and_valid_sums(self):
        target = "aarch64-apple-darwin"
        result = release.package_release(target, self._bins(target), self.out,
                                         commit="a" * 40, version="9.9.9-test")
        archive = Path(result["archive"])
        self.assertTrue(archive.name.endswith("rwi-9.9.9-test-aarch64-apple-darwin.tar.gz"))
        sidecar = Path(result["sha256_file"]).read_text().split()
        self.assertEqual(sidecar, [hashlib.sha256(archive.read_bytes()).hexdigest(), archive.name])
        with tarfile.open(archive) as tar:
            names = tar.getnames()
            prefix = "rwi-9.9.9-test-aarch64-apple-darwin/"
            agent = tar.getmember(prefix + "RWI Agent.app/Contents/MacOS/rwi-agent")
            self.assertEqual(agent.mode, 0o755)
            self.assertEqual(tar.getmember(prefix + "bin/rwi-mcp").mode, 0o755)
            self.assertEqual(tar.getmember(prefix + "INSTALL.md").mode, 0o644)
            self.assertEqual(tar.getmember(prefix + "install-macos.sh").mode, 0o755)
            self.assertNotIn(prefix + "bin/rwi-agent", names)
            info = plistlib.loads(tar.extractfile(prefix + "RWI Agent.app/Contents/Info.plist").read())
            self.assertEqual(info["CFBundleIdentifier"], release.APP_BUNDLE_ID)
            self.assertEqual(info["CFBundleExecutable"], "rwi-agent")
            manifest = json.loads(tar.extractfile(prefix + "MANIFEST.json").read())
            self.assertEqual(manifest["commit"], "a" * 40)
            self.assertFalse(manifest["git_tag_created"])
            self.assertFalse(manifest["github_release_published"])
            sums = tar.extractfile(prefix + "SHA256SUMS").read().decode().splitlines()
            self.assertEqual(len(sums), len(manifest["files"]))
            for line in sums:
                digest, relative = line.split("  ", 1)
                data = tar.extractfile(prefix + relative).read()
                self.assertEqual(hashlib.sha256(data).hexdigest(), digest)
            for required in ("templates/com.destroyedteam.real-world-interaction.agent.plist.template",
                             "tools/sign_rwi_macos_app.sh", "integrations/macos/assets/RWI.icns",
                             "tools/package_rwi_plugin.py", "LICENSE",
                             "integrations/codex/skills/real-world-interaction/SKILL.md"):
                self.assertIn(prefix + required, names)
            self.assertFalse(any("__pycache__" in n for n in names))

    def test_windows_zip_targets_are_exe_only_and_platform_specific(self):
        for target in ("x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"):
            result = release.package_release(target, self._bins(target), self.out, version="1.0.0")
            with zipfile.ZipFile(result["archive"]) as zf:
                names = zf.namelist()
                prefix = f"rwi-1.0.0-{target}/"
                self.assertIn(prefix + "bin/rwi-mcp.exe", names)
                self.assertIn(prefix + "bin/rwi-agent.exe", names)
                self.assertIn(prefix + "install-windows.ps1", names)
                self.assertNotIn(prefix + "install-macos.sh", names)
                self.assertFalse(any("RWI Agent.app" in n or "sign_rwi_macos_app" in n for n in names))
                self.assertIsNone(zf.testzip())

    def test_archives_are_reproducible_for_same_inputs(self):
        target = "aarch64-apple-darwin"
        bins = self._bins(target)
        first = release.package_release(target, bins, self.out, version="1.0.0", epoch=1700000000)
        second = release.package_release(target, bins, self.out, version="1.0.0",
                                         epoch=1700000000, replace=True)
        self.assertEqual(first["sha256"], second["sha256"])

    def test_refuses_missing_binary_existing_archive_and_bad_commit(self):
        target = "x86_64-pc-windows-msvc"
        bins = self._bins(target)
        (bins / "rwi-agent.exe").unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            release.package_release(target, bins, self.out, version="1.0.0")
        (bins / "rwi-agent.exe").write_bytes(b"fixture")
        release.package_release(target, bins, self.out, version="1.0.0")
        with self.assertRaisesRegex(ValueError, "--replace"):
            release.package_release(target, bins, self.out, version="1.0.0")
        with self.assertRaisesRegex(ValueError, "commit"):
            release.package_release(target, bins, self.out, version="1.0.1", commit="HEAD")
        with self.assertRaises(ValueError):
            release.package_release("x86_64-unknown-linux-gnu", bins, self.out)
        self.assertEqual([p.name for p in self.out.iterdir() if p.name.startswith(".rwi-release-")], [])

    def test_private_key_material_is_never_packaged(self):
        target = "x86_64-pc-windows-msvc"
        bins = self._bins(target)
        (bins / "rwi-mcp.exe").write_bytes(b"MZ...-----BEGIN PRIVATE KEY-----...")
        with self.assertRaisesRegex(ValueError, "private key"):
            release.package_release(target, bins, self.out, version="1.0.0")
        self.assertFalse(any(p.suffix == ".zip" for p in self.out.iterdir()))

    def test_workspace_version_matches_cargo_manifest(self):
        self.assertRegex(release.workspace_version(), r"^\d+\.\d+\.\d+")


if __name__ == "__main__":
    unittest.main()
