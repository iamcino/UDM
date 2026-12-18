#!/usr/bin/env python3
import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location(
    "leak_guard", pathlib.Path(__file__).with_name("leak-guard.py"))
leak_guard = importlib.util.module_from_spec(spec)
spec.loader.exec_module(leak_guard)


class PathRules(unittest.TestCase):
    def test_scratch_note_at_root_is_refused(self):
        self.assertIsNotNone(leak_guard.path_reason("THEMES-CENSUS.md"))
        self.assertIsNotNone(leak_guard.path_reason("handoff.md"))
        self.assertIsNotNone(leak_guard.path_reason("notes.txt"))

    def test_new_top_level_directory_is_refused(self):
        self.assertIsNotNone(
            leak_guard.path_reason("review-artifacts/agent-dispatch.md"))
        self.assertIsNotNone(leak_guard.path_reason("evidence/run.log"))

    def test_secret_material_is_refused_anywhere(self):
        self.assertIsNotNone(leak_guard.path_reason("tools/.env"))
        self.assertIsNotNone(leak_guard.path_reason("packaging/sign.pfx"))
        self.assertIsNotNone(leak_guard.path_reason("docs/key.pem"))

    def test_agent_material_is_refused_anywhere(self):
        for path in (".agents/skills/x/SKILL.md",
                     ".claude/settings.json",
                     "docs/.claude/notes.md",
                     "note_for_agents.md",
                     "docs/note_for_agent.md",
                     "tools/Note_For_Agents.txt"):
            reason = leak_guard.path_reason(path)
            self.assertIsNotNone(reason, path)
            self.assertIn("agent", reason, path)

    def test_deliberate_paths_pass(self):
        self.assertIsNone(leak_guard.path_reason("README.md"))
        self.assertIsNone(leak_guard.path_reason("docs/themes-census.md"))
        self.assertIsNone(
            leak_guard.path_reason("docs/regression-notes.md"))
        self.assertIsNone(leak_guard.path_reason("tools/.env.example"))
        self.assertIsNone(
            leak_guard.path_reason("docs/signing/UDM-codesign.cer"))


class ContentRules(unittest.TestCase):
    def rules(self, text, path="crates/core/src/lib.rs"):
        return {rule for rule, _ in leak_guard.content_findings(path, text)}

    def test_private_key_and_tokens(self):
        self.assertIn("private-key", self.rules(
            "-----BEGIN RSA PRIVATE KEY-----"))
        self.assertIn("token", self.rules("ghp_" + "A" * 24))
        self.assertIn("token", self.rules("glpat-" + "b" * 18))

    def test_private_and_tailnet_addresses(self):
        self.assertIn("private-address", self.rules("host 100.99.100.21"))
        self.assertIn("private-address", self.rules("host 192.168.1.20"))
        self.assertNotIn("private-address", self.rules("host 8.8.8.8"))
        self.assertNotIn("private-address", self.rules("version 100.20.1.2"))

    def test_real_user_paths(self):
        self.assertIn("user-path", self.rules(r"C:\Users\Garen\Downloads"))
        self.assertIn("user-path", self.rules("/home/hatch/workspace"))
        self.assertNotIn("user-path", self.rules(r"C:\Users\u\Downloads"))
        self.assertNotIn("user-path", self.rules(r"C:\Users\Cino\Downloads"))
        self.assertNotIn("user-path", self.rules(r"C:\Users\RUNNER\work"))

    def test_internal_machine_names(self):
        self.assertIn("internal-machine", self.rules("measured on garen-pc"))
        self.assertNotIn("internal-machine", self.rules("measured on the PC"))

    def test_preserved_evidence_exemption_is_scoped(self):
        text = r"C:\Users\Garen\Temp"
        self.assertEqual(
            leak_guard.content_findings(
                "docs/transport-flake/investigation/run.log", text), [])
        self.assertIn("user-path", self.rules(text, "docs/other.md"))
        # The exemption covers the account path only, never secrets.
        self.assertIn("token", self.rules(
            "ghp_" + "A" * 24, "docs/transport-flake/investigation/run.log"))


if __name__ == "__main__":
    unittest.main()
