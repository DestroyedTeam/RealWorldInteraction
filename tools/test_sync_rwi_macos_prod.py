"""Offline tests for tools/sync_rwi_macos_prod.py (zero system/prod mutations)."""
from pathlib import Path
import stat
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sync_rwi_macos_prod as syncer


class SyncRwiMacosProdTest(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.repo = Path(__file__).resolve().parents[1]
        self.prefix = self.root / "prefix"
        self.prefix.mkdir()

    def tearDown(self):
        self._tmp.cleanup()

    def _make_fake_binary(self, path: Path, banner: str):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"#!/bin/sh\necho '{banner}'\n", encoding="utf-8")
        path.chmod(path.stat().st_mode | stat.S_IXUSR)

    def test_no_external_harness_or_magpie_skill_writes_exist(self):
        # Governance boundary (RWI-TICKET-20261213-023): Magpie owns all cross-harness
        # Skills & MCP distribution; sync_rwi_macos_prod.py must never discover or write
        # into external harness/Magpie skill directories.
        for forbidden in (
            "sync_skills",
            "discover_harness_skill_roots",
            "atomic_replace_dir",
            "_is_preserved_in_home_skill_symlink",
        ):
            self.assertFalse(hasattr(syncer, forbidden), f"unexpected helper {forbidden}")

        source = (self.repo / "tools" / "sync_rwi_macos_prod.py").read_text(encoding="utf-8")
        for forbidden_dir in (
            ".claude",
            ".codex",
            ".gemini",
            ".t3",
            "library/skills",
            "--skills-only",
        ):
            self.assertNotIn(forbidden_dir, source, f"unexpected external harness reference: {forbidden_dir}")

        report = syncer.verify_lockstep(
            self.repo, self.prefix, check_codesign=False, check_binaries=False
        )
        self.assertTrue(report["ok"], f"unexpected drifts: {report['drifts']}")
        self.assertEqual(report["skills_distribution"]["owner"], "magpie")
        self.assertNotIn("harnesses", report)

    def test_verify_lockstep_reports_missing_canonical_source_skill(self):
        fake_repo = self.root / "fake_repo"
        (fake_repo / "integrations" / "codex" / "plugin" / "real-world-interaction" / "skills").mkdir(
            parents=True
        )
        report = syncer.verify_lockstep(
            fake_repo, self.prefix, check_codesign=False, check_binaries=False
        )
        self.assertFalse(report["ok"])
        kinds = [d["kind"] for d in report["drifts"]]
        self.assertIn("canonical_skill_missing", kinds)
        self.assertIn("standalone_skill_missing", kinds)

        # AUDIT-20261213-020 P3-1: --dry-run must exit non-zero on missing canonical source skills.
        rc = syncer.main(["--repo-root", str(fake_repo), "--prefix", str(self.prefix), "--dry-run"])
        self.assertEqual(rc, 1)

    def test_verify_lockstep_catches_symlink_inside_canonical_skill_dir_as_drift(self):
        fake_repo = self.root / "fake_repo_symlink"
        src_root = (
            fake_repo / "integrations" / "codex" / "plugin" / "real-world-interaction" / "skills"
        )
        for name in syncer.SKILL_NAMES:
            d = src_root / name
            d.mkdir(parents=True)
            (d / "SKILL.md").write_text("---\ndescription: test\n---\n", encoding="utf-8")
        standalone = (
            fake_repo / "integrations" / "codex" / "skills" / "real-world-interaction" / "SKILL.md"
        )
        standalone.parent.mkdir(parents=True)
        standalone.write_text("---\ndescription: test\n---\n", encoding="utf-8")
        outside = self.root / "outside.txt"
        outside.write_text("secret", encoding="utf-8")
        (src_root / "rwi-macos" / "evil-link").symlink_to(outside)

        report = syncer.verify_lockstep(
            fake_repo, self.prefix, check_codesign=False, check_binaries=False
        )
        self.assertFalse(report["ok"])
        kinds = [d["kind"] for d in report["drifts"]]
        self.assertIn("canonical_skill_symlink_rejected", kinds)
        rc = syncer.main(["--repo-root", str(fake_repo), "--prefix", str(self.prefix), "--dry-run"])
        self.assertEqual(rc, 1)

        # Root skill dir itself being a symlink must also be rejected as drift (`AUDIT-20261213-022` P3).
        (src_root / "rwi-macos" / "evil-link").unlink()
        (src_root / "rwi-macos" / "SKILL.md").unlink()
        (src_root / "rwi-macos").rmdir()
        outside_dir = self.root / "outside_skill_dir"
        outside_dir.mkdir()
        (outside_dir / "SKILL.md").write_text("---\ndescription: x\n---\n", encoding="utf-8")
        (src_root / "rwi-macos").symlink_to(outside_dir)
        report_root = syncer.verify_lockstep(
            fake_repo, self.prefix, check_codesign=False, check_binaries=False
        )
        self.assertFalse(report_root["ok"])
        self.assertIn("canonical_skill_symlink_rejected", [d["kind"] for d in report_root["drifts"]])

        # --verify-only and --dry-run must be mutually exclusive CLI flags.
        with self.assertRaises(SystemExit) as cm:
            syncer.main(["--verify-only", "--dry-run"])
        self.assertEqual(cm.exception.code, 2)

    def test_binary_version_lockstep_detects_split_brain_and_passes_when_matched(self):
        mcp = self.prefix / "client-v1" / "bin" / "rwi-mcp"
        agent = self.prefix / "agent-mac-v1" / "RWI Agent.app" / "Contents" / "MacOS" / "rwi-agent"

        self._make_fake_binary(mcp, "rwi-mcp 0.4.0-m3a.7 (git 2103f60673f2, protocol v2)")
        self._make_fake_binary(agent, "rwi-agent 0.4.0-m3a.7 (git 12a606a880ac, protocol v2)")
        drifted = syncer.verify_lockstep(
            self.repo, self.prefix, check_codesign=False, check_binaries=True
        )
        self.assertFalse(drifted["ok"])
        self.assertTrue(any(d["kind"] == "binary_version_drift" for d in drifted["drifts"]))

        self._make_fake_binary(mcp, "rwi-mcp 0.4.0-m3a.7 (git 0e359e986fba, protocol v2)")
        self._make_fake_binary(agent, "rwi-agent 0.4.0-m3a.7 (git 0e359e986fba, protocol v2)")
        matched = syncer.verify_lockstep(
            self.repo, self.prefix, check_codesign=False, check_binaries=True
        )
        self.assertTrue(matched["ok"], f"unexpected drifts: {matched['drifts']}")

    def test_canonical_skills_include_bilingual_triggers_and_new_parameters(self):
        root = syncer.canonical_skills_root(self.repo)
        for name in syncer.SKILL_NAMES:
            text = (root / name / "SKILL.md").read_text(encoding="utf-8")
            self.assertTrue(text.startswith("---\n"), f"{name} missing YAML frontmatter")
            fm = text.split("---\n", 2)[1]
            self.assertIn("description:", fm)
            # Bilingual Chinese + English high-hit triggers
            self.assertTrue(any("\u4e00" <= ch <= "\u9fff" for ch in fm), f"{name} missing Chinese triggers")
            self.assertIn("JPEG", text)
            self.assertIn("1280", text)
            self.assertIn("diff_from", text)
            self.assertIn("max_element_bytes", text)
            self.assertIn("version_drift_warnings", text)

    def test_verify_lockstep_cert_resolve_error_fails_closed(self) -> None:
        report = syncer.verify_lockstep(
            self.repo,
            self.prefix,
            check_binaries=True,
            check_codesign=True,
            expected_cert=None,
            cert_resolve_error="No RWI signing certificate found",
        )
        self.assertFalse(report["ok"])
        kinds = [d["kind"] for d in report["drifts"]]
        self.assertIn("expected_cert_unavailable", kinds)

    def test_atomic_swap_mcp_and_app_rolls_back_both_on_app_failure(self) -> None:
        prod_mcp = self.prefix / "client-v1" / "bin" / "rwi-mcp"
        prod_app = self.prefix / "agent-mac-v1" / "RWI Agent.app"
        built_mcp = self.root / "new-rwi-mcp"
        staged_app = self.prefix / "agent-mac-v1" / ".rwi-agent-stage-test" / "RWI Agent.app"

        prod_mcp.parent.mkdir(parents=True, exist_ok=True)
        prod_mcp.write_text("old-mcp-bin", encoding="utf-8")
        (prod_app / "Contents").mkdir(parents=True, exist_ok=True)
        (prod_app / "Contents" / "marker").write_text("old-app-bundle", encoding="utf-8")

        built_mcp.write_text("new-mcp-bin", encoding="utf-8")
        (staged_app / "Contents").mkdir(parents=True, exist_ok=True)
        (staged_app / "Contents" / "marker").write_text("new-app-bundle", encoding="utf-8")

        real_rename = Path.rename

        def fail_on_staged_app(self_path: Path, target: Path):
            if self_path == staged_app:
                raise OSError("simulated app rename failure")
            return real_rename(self_path, target)

        Path.rename = fail_on_staged_app  # type: ignore[method-assign]
        try:
            with self.assertRaises(OSError):
                syncer.atomic_swap_mcp_and_app(built_mcp, prod_mcp, staged_app, prod_app)
        finally:
            Path.rename = real_rename  # type: ignore[method-assign]

        # Both rwi-mcp AND RWI Agent.app must be restored to their original versions (zero split-brain).
        self.assertEqual(prod_mcp.read_text(encoding="utf-8"), "old-mcp-bin")
        self.assertEqual(
            (prod_app / "Contents" / "marker").read_text(encoding="utf-8"),
            "old-app-bundle",
        )


if __name__ == "__main__":
    unittest.main()
