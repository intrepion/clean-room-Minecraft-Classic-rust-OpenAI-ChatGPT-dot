"""Test footprint report helpers without building artifacts."""
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
import unittest

report = runpy.run_path(str(Path(__file__).with_name("report-release-footprint.py")))


class FootprintTests(unittest.TestCase):
    def test_normal_graph_deduplicates_versions_and_excludes_workspace(self):
        tree = """client v0.1.0 (/tmp/client)
island-core v0.1.0 (/tmp/core)
sample v1.1.0 (proc-macro)
sample v1.1.0 (proc-macro) (*)
sample v2.0.0
"""
        self.assertEqual(report["package_versions"](tree, {("client", "0.1.0"), ("island-core", "0.1.0")}),
                         [("sample", "1.1.0"), ("sample", "2.0.0")])
        with self.assertRaises(ValueError):
            report["package_versions"]("not a Cargo tree", set())

    def test_static_scope_counts_nested_files_and_requires_html_and_wasm(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "index.html").write_bytes(b"html")
            with self.assertRaises(ValueError):
                report["file_sizes"](root)
            (root / "game.wasm").write_bytes(b"wasm")
            (root / "_astro").mkdir()
            (root / "_astro" / "view.js").write_bytes(b"script")
            self.assertEqual(report["file_sizes"](root),
                             {"index.html": 4, "game.wasm": 4, "_astro/view.js": 6})


if __name__ == "__main__":
    unittest.main()
