import json
import hashlib
from pathlib import Path
import tempfile
import unittest
from package_rwi_plugin import package, package_mcp_json, NAME


class PackagingTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.binary = self.root / "adapter with spaces"
        self.binary.write_text("offline fixture; never executed")
        self.binary.chmod(0o700)
        self.profile = self.root / "private-profile.json"
        self.profile.write_text('{"secret":"DO_NOT_COPY_PROFILE_CONTENTS"}')
        self.output = self.root / NAME

    def test_external_entry_three_skills_and_no_secret_copy(self):
        package(self.binary, self.profile, self.output)
        entry = json.loads((self.output / ".mcp.json").read_text())["mcpServers"]
        self.assertEqual(list(entry), ["real_world_interaction"])
        self.assertEqual(entry["real_world_interaction"]["args"], ["--profile", str(self.profile)])
        self.assertEqual(len(list((self.output / "skills").glob("*/SKILL.md"))), 3)
        for path in self.output.rglob("*"):
            if path.is_file():
                self.assertNotIn(b"DO_NOT_COPY_PROFILE_CONTENTS", path.read_bytes())
        self.assertFalse((self.output / "bin").exists())

    def test_existing_bundle_requires_explicit_replace_and_preserves_backup(self):
        package(self.binary, self.profile, self.output)
        with self.assertRaises(ValueError):
            package(self.binary, self.profile, self.output)
        result = package(self.binary, self.profile, self.output, replace=True)
        self.assertTrue((Path(result["backup"]) / ".mcp.json").is_file())

    def test_private_profile_cannot_be_inside_replaced_bundle(self):
        self.output.mkdir()
        profile = self.output / "private.json"
        profile.write_text("private")
        with self.assertRaises(ValueError):
            package(self.binary, profile, self.output, replace=True)
        self.assertEqual(profile.read_text(), "private")

    def test_symlink_output_rejected(self):
        target = self.root / "unrelated"
        target.mkdir()
        self.output.symlink_to(target, target_is_directory=True)
        with self.assertRaises(ValueError):
            package(self.binary, self.profile, self.output, replace=True)

    def test_binary_revision_is_explicit_and_stable_without_executing_runtime(self):
        result = package(self.binary, self.profile, self.output)
        entry = json.loads((self.output / ".mcp.json").read_text())["mcpServers"][
            "real_world_interaction"
        ]
        expected = hashlib.sha256(self.binary.read_bytes()).hexdigest()
        self.assertEqual(entry["env"]["RWI_MCP_BINARY_SHA256"], expected)
        self.assertEqual(result["binary_sha256"], expected)
        self.assertFalse(result["runtime_started"])
        package(self.binary, self.profile, self.output, replace=True)
        repeated = json.loads((self.output / ".mcp.json").read_text())["mcpServers"][
            "real_world_interaction"
        ]
        self.assertEqual(repeated["env"], entry["env"])

    def test_changed_binary_at_same_path_changes_only_its_revision(self):
        package(self.binary, self.profile, self.output)
        first = json.loads((self.output / ".mcp.json").read_text())["mcpServers"]["real_world_interaction"]
        self.binary.write_text("different offline fixture; never executed")
        package(self.binary, self.profile, self.output, replace=True)
        second = json.loads((self.output / ".mcp.json").read_text())["mcpServers"]["real_world_interaction"]
        self.assertNotEqual(first["env"], second["env"])
        self.assertEqual(first["command"], second["command"])
        self.assertEqual(first["args"], second["args"])

    def test_mcp_json_is_host_neutral_and_avoids_stale_env_hash(self):
        out = self.root / "mcp_config.json"
        result = package_mcp_json(self.binary, self.profile, out)
        self.assertEqual(result["format"], "mcp-json")
        self.assertFalse(result["credentials_copied"])
        self.assertFalse(result["runtime_started"])
        expected_hash = hashlib.sha256(self.binary.read_bytes()).hexdigest()
        self.assertEqual(result["binary_sha256"], expected_hash)
        parsed = json.loads(out.read_text())
        self.assertEqual(list(parsed["mcpServers"]), ["real_world_interaction"])
        server = parsed["mcpServers"]["real_world_interaction"]
        self.assertEqual(server["command"], str(self.binary))
        self.assertEqual(server["args"], ["--profile", str(self.profile)])
        self.assertNotIn("env", server)
        self.assertNotIn(b"DO_NOT_COPY_PROFILE_CONTENTS", out.read_bytes())

    def test_mcp_json_requires_replace_preserves_backup_and_rejects_symlinks(self):
        out = self.root / "mcp_config.json"
        package_mcp_json(self.binary, self.profile, out)
        with self.assertRaises(ValueError):
            package_mcp_json(self.binary, self.profile, out)
        replaced = package_mcp_json(self.binary, self.profile, out, replace=True)
        self.assertTrue(Path(replaced["backup"]).is_file())
        link = self.root / "link.json"
        link.symlink_to(out)
        with self.assertRaises(ValueError):
            package_mcp_json(self.binary, self.profile, link, replace=True)
        with self.assertRaises(ValueError):
            package_mcp_json(self.binary, self.profile, self.profile, replace=True)


if __name__ == "__main__":
    unittest.main()
