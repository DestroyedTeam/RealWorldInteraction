"""Offline tests for tools/sync_rwi_macos_prod.py (zero system/prod mutations)."""
import json
import os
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
        self.home = self.root / "home"
        self.prefix = self.root / "prefix"
        self.home.mkdir()
        self.prefix.mkdir()

    def tearDown(self):
        self._tmp.cleanup()

    def _seed_fake_harnesses(self):
        # Claude installed_plugins.json + plugin cache
        claude_cache = (
            self.home / ".claude" / "plugins" / "cache" / "destruction-era" / "real-world-interaction" / "0.2.1"
        )
        (claude_cache / "skills" / "rwi-windows").mkdir(parents=True)
        (claude_cache / "skills" / "rwi-windows" / "SKILL.md").write_text("stale", encoding="utf-8")
        (self.home / ".claude" / "plugins" / "installed_plugins.json").write_text(
            json.dumps(
                {
                    "plugins": {
                        "real-world-interaction@destruction-era": [
                            {"installPath": str(claude_cache)}
                        ]
                    }
                }
            ),
            encoding="utf-8",
        )
        # Claude local marketplace
        (
            self.home
            / ".claude"
            / "local-marketplaces"
            / "destruction-era"
            / "plugins"
            / "real-world-interaction"
            / "skills"
        ).mkdir(parents=True)
        # Codex plugin cache (active + backup ignored)
        codex_root = self.home / ".codex" / "plugins" / "cache" / "personal" / "real-world-interaction"
        (codex_root / "0.2.0" / "skills").mkdir(parents=True)
        (codex_root / ".rwi-cache-backup-old" / "skills").mkdir(parents=True)
        # Gemini CLI
        (self.home / ".gemini" / "config" / "plugins" / "migrated-codex-settings" / "skills").mkdir(
            parents=True
        )
        # T3 Code + unrelated skill that must remain untouched
        t3_unrelated = self.home / ".t3" / "skills" / "unrelated-skill"
        t3_unrelated.mkdir(parents=True)
        (t3_unrelated / "SKILL.md").write_text("keep-me", encoding="utf-8")
        # Antigravity provider
        (self.home / ".t3" / "userdata" / "providers" / "antigravity" / "abc123def456" / "config" / "skills").mkdir(
            parents=True
        )
        # Magpie Library
        (self.home / ".config" / "magpie" / "library" / "skills").mkdir(parents=True)

    def _make_fake_binary(self, path: Path, banner: str):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"#!/bin/sh\necho '{banner}'\n", encoding="utf-8")
        path.chmod(path.stat().st_mode | stat.S_IXUSR)

    def test_discovers_all_harnesses_detects_drift_and_syncs_atomically(self):
        self._seed_fake_harnesses()
        roots = syncer.discover_harness_skill_roots(self.home)
        harnesses = {r["harness"] for r in roots}
        self.assertIn("claude-plugin-cache", harnesses)
        self.assertIn("claude-local-marketplace", harnesses)
        self.assertIn("codex-plugin-cache:0.2.0", harnesses)
        self.assertIn("gemini-cli", harnesses)
        self.assertIn("t3-code", harnesses)
        self.assertIn("antigravity:abc123def456", harnesses)
        self.assertIn("magpie-library", harnesses)
        self.assertFalse(any("backup" in h for h in harnesses))

        # Before sync: verify_lockstep must report drift
        before = syncer.verify_lockstep(
            self.repo, self.prefix, self.home, check_codesign=False, check_binaries=False
        )
        self.assertFalse(before["ok"])
        self.assertTrue(any(d["kind"] == "skill_sha256_drift" for d in before["drifts"]))

        # Perform atomic sync
        syncer.sync_skills(self.repo, self.home, dry_run=False)
        after = syncer.verify_lockstep(
            self.repo, self.prefix, self.home, check_codesign=False, check_binaries=False
        )
        self.assertTrue(after["ok"], f"unexpected drifts: {after['drifts']}")
        self.assertEqual(after["drifts"], [])

        # Unrelated skill untouched
        self.assertEqual(
            (self.home / ".t3" / "skills" / "unrelated-skill" / "SKILL.md").read_text(encoding="utf-8"),
            "keep-me",
        )

    def test_binary_version_lockstep_detects_split_brain_and_passes_when_matched(self):
        self._seed_fake_harnesses()
        syncer.sync_skills(self.repo, self.home, dry_run=False)

        mcp = self.prefix / "client-v1" / "bin" / "rwi-mcp"
        agent = self.prefix / "agent-mac-v1" / "RWI Agent.app" / "Contents" / "MacOS" / "rwi-agent"

        self._make_fake_binary(mcp, "rwi-mcp 0.4.0-m3a.7 (git 2103f60673f2, protocol v2)")
        self._make_fake_binary(agent, "rwi-agent 0.4.0-m3a.7 (git 12a606a880ac, protocol v2)")
        drifted = syncer.verify_lockstep(
            self.repo, self.prefix, self.home, check_codesign=False, check_binaries=True
        )
        self.assertFalse(drifted["ok"])
        self.assertTrue(any(d["kind"] == "binary_version_drift" for d in drifted["drifts"]))

        self._make_fake_binary(mcp, "rwi-mcp 0.4.0-m3a.7 (git 0e359e986fba, protocol v2)")
        self._make_fake_binary(agent, "rwi-agent 0.4.0-m3a.7 (git 0e359e986fba, protocol v2)")
        matched = syncer.verify_lockstep(
            self.repo, self.prefix, self.home, check_codesign=False, check_binaries=True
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

    def test_claude_installed_plugins_rejects_path_outside_claude_plugins_root(self):
        escaped = self.root / "outside-target"
        escaped.mkdir(parents=True)
        plugins_dir = self.home / ".claude" / "plugins"
        plugins_dir.mkdir(parents=True)
        (plugins_dir / "installed_plugins.json").write_text(
            json.dumps(
                {
                    "plugins": {
                        "real-world-interaction@evil": [{"installPath": str(escaped)}],
                    }
                }
            ),
            encoding="utf-8",
        )
        roots = syncer.discover_harness_skill_roots(self.home)
        self.assertFalse(any(r["harness"] == "claude-plugin-cache" for r in roots))
        self.assertFalse(any("outside-target" in r["skills_root"] for r in roots))

    def test_atomic_replace_dir_rolls_back_on_rename_failure(self):
        src = self.root / "src_skill"
        src.mkdir()
        (src / "SKILL.md").write_text("new", encoding="utf-8")
        dst = self.root / "dst_skill"
        dst.mkdir()
        (dst / "SKILL.md").write_text("original", encoding="utf-8")

        real_rename = Path.rename

        def flaky_rename(self_path: Path, target: Path):
            if self_path.name.startswith(".rwi-sync-"):
                raise OSError("simulated rename failure")
            return real_rename(self_path, target)

        Path.rename = flaky_rename  # type: ignore[method-assign]
        try:
            with self.assertRaises(OSError):
                syncer.atomic_replace_dir(src, dst)
        finally:
            Path.rename = real_rename  # type: ignore[method-assign]

        self.assertEqual((dst / "SKILL.md").read_text(encoding="utf-8"), "original")
        leftovers = [p.name for p in self.root.iterdir() if p.name.startswith(".rwi-")]
        self.assertEqual(leftovers, [])

    def test_install_path_equal_to_plugins_root_and_symlink_escape_rejected(self) -> None:
        outside = self.root / "outside_escape"
        outside.mkdir(parents=True, exist_ok=True)
        # 1) installPath == ~/.claude/plugins itself must be rejected (must be a proper child).
        plugins_dir = self.home / ".claude" / "plugins"
        plugins_dir.mkdir(parents=True, exist_ok=True)
        (plugins_dir / "installed_plugins.json").write_text(
            json.dumps(
                {
                    "plugins": {
                        "real-world-interaction@root-self": [
                            {"installPath": str(plugins_dir)}
                        ]
                    }
                }
            ),
            encoding="utf-8",
        )
        # 2) Symlinked ~/.t3/skills pointing outside home must be rejected.
        t3_dir = self.home / ".t3"
        t3_dir.mkdir(parents=True, exist_ok=True)
        t3_skills = t3_dir / "skills"
        if t3_skills.exists() or t3_skills.is_symlink():
            if t3_skills.is_symlink():
                t3_skills.unlink()
            else:
                shutil.rmtree(t3_skills)
        t3_skills.symlink_to(outside)
        # 3) Legitimate in-home symlink (e.g. Antigravity config/skills -> ~/.gemini/config/skills)
        # MUST be allowed, resolved inside home, and synced cleanly.
        gemini_shared = self.home / ".gemini" / "config" / "skills"
        gemini_shared.mkdir(parents=True, exist_ok=True)
        ag_cfg = self.home / ".t3" / "userdata" / "providers" / "antigravity" / "inst-symlink" / "config"
        ag_cfg.mkdir(parents=True, exist_ok=True)
        (ag_cfg / "skills").symlink_to(gemini_shared)

        roots = syncer.discover_harness_skill_roots(self.home)
        root_paths = [Path(r["skills_root"]).resolve(strict=False) for r in roots]
        self.assertNotIn((plugins_dir / "skills").resolve(strict=False), root_paths)
        self.assertNotIn(outside.resolve(strict=False), root_paths)
        self.assertIn(gemini_shared.resolve(strict=False), root_paths)

    def test_verify_lockstep_cert_resolve_error_fails_closed(self) -> None:
        syncer.sync_skills(self.repo, self.home)
        report = syncer.verify_lockstep(
            self.repo,
            self.prefix,
            self.home,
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

    def test_sync_skills_preserves_magpie_managed_in_home_skill_symlinks(self) -> None:
        # Simulate real host layout: Antigravity config/skills -> ~/.gemini/config/skills,
        # whose individual skill dirs are Magpie-managed symlinks into ~/.config/magpie/library/skills/*.
        magpie_skills = self.home / ".config" / "magpie" / "library" / "skills"
        magpie_skills.mkdir(parents=True, exist_ok=True)
        gemini_skills = self.home / ".gemini" / "config" / "skills"
        gemini_skills.mkdir(parents=True, exist_ok=True)
        ag_cfg = (
            self.home
            / ".t3"
            / "userdata"
            / "providers"
            / "antigravity"
            / "inst-magpie-link"
            / "config"
        )
        ag_cfg.mkdir(parents=True, exist_ok=True)
        (ag_cfg / "skills").symlink_to(gemini_skills)
        for name in syncer.SKILL_NAMES:
            target = magpie_skills / name
            target.mkdir(parents=True, exist_ok=True)
            (target / "SKILL.md").write_text("stale", encoding="utf-8")
            (gemini_skills / name).symlink_to(target)

        sync_out = syncer.sync_skills(self.repo, self.home)
        for name in syncer.SKILL_NAMES:
            link_path = gemini_skills / name
            self.assertTrue(link_path.is_symlink(), f"must preserve Magpie symlink for {name}")
            self.assertEqual(
                link_path.resolve(strict=False),
                (magpie_skills / name).resolve(strict=False),
            )
        self.assertTrue(
            any(
                set(entry.get("preserved_symlinks", [])) == set(syncer.SKILL_NAMES)
                for entry in sync_out
            )
        )
        report = syncer.verify_lockstep(
            self.repo,
            self.prefix,
            self.home,
            check_binaries=False,
            check_codesign=False,
        )
        self.assertTrue(report["ok"], report)
        self.assertEqual(report["drifts"], [])


if __name__ == "__main__":
    unittest.main()
