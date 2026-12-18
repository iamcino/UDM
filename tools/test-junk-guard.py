#!/usr/bin/env python3
import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location(
    "junk_guard", pathlib.Path(__file__).with_name("junk-guard.py"))
junk_guard = importlib.util.module_from_spec(spec)
spec.loader.exec_module(junk_guard)


class RootScratchNotes(unittest.TestCase):
    def test_census_note_at_root_is_junk(self):
        self.assertIsNotNone(junk_guard.junk_reason("THEMES-CENSUS.md"))

    def test_spec_and_notes_at_root_are_junk(self):
        self.assertIsNotNone(junk_guard.junk_reason("foo-spec.md"))
        self.assertIsNotNone(junk_guard.junk_reason("Foo-Notes.md"))

    def test_product_docs_are_not_junk(self):
        self.assertIsNone(junk_guard.junk_reason("README.md"))
        self.assertIsNone(junk_guard.junk_reason("CHANGELOG.md"))
        self.assertIsNone(junk_guard.junk_reason("docs/themes-census.md"))


if __name__ == "__main__":
    unittest.main()
