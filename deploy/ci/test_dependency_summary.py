import importlib.util
from pathlib import Path
import unittest


spec = importlib.util.spec_from_file_location(
    "summary", Path(__file__).with_name("dependency-summary.py")
)
summary = importlib.util.module_from_spec(spec)
spec.loader.exec_module(summary)


def report(result):
    return {"SchemaVersion": 2, "Results": [result]}


class DependencySummaryTest(unittest.TestCase):
    def test_sorts_priority_and_fix_and_escapes_text(self):
        def advisory(identifier, severity, fixed=None):
            return {
                "VulnerabilityID": identifier, "Severity": severity, "PkgName": "fixture|<pkg>",
                "InstalledVersion": "1.0", "FixedVersion": fixed,
            }

        value = report({"Target": "Cargo.lock", "Type": "cargo", "Packages": [{"Name": "fixture"}],
                        "Vulnerabilities": [
                            advisory("TEST-HIGH", "HIGH", "1.1"),
                            advisory("TEST-CRITICAL-OPEN", "CRITICAL"),
                            advisory("TEST-CRITICAL-FIX", "CRITICAL", "1.2"),
                        ]})
        result = summary.summarize("rust", value)
        self.assertIn("P0 2, P1 1, P2 0, P3 0", result)
        self.assertLess(result.index("TEST-CRITICAL-FIX"), result.index("TEST-CRITICAL-OPEN"))
        self.assertLess(result.index("TEST-CRITICAL-OPEN"), result.index("TEST-HIGH"))
        self.assertIn("fixture&#124;&lt;pkg&gt;", result)
        self.assertIn("Pending upstream fix", result)

    def test_clean_image_and_unexpected_or_missing_inventory(self):
        clean = report({"Target": "appmon-scan", "Class": "os-pkgs", "Packages": [{"Name": "os"}]})
        self.assertIn("P0 0, P1 0, P2 0, P3 0", summary.summarize("image", clean))
        clean["Metadata"] = {"OS": {"EOSL": True, "Family": "alpine", "Name": "fixture"}}
        self.assertIn("P0 lifecycle", summary.summarize("image", clean))
        for value in ({}, report({"Class": "lang-pkgs", "Packages": [{"Name": "npm"}]}), report({})):
            with self.assertRaises(ValueError):
                summary.summarize("image", value)
        with self.assertRaises(ValueError):
            summary.summarize("npm", clean)

    def test_bounds_markdown_without_losing_counts(self):
        result = summary.summarize("npm", report({
            "Target": "package-lock.json",
            "Type": "npm",
            "Packages": [{"Name": "fixture"}],
            "Vulnerabilities": [
                {"VulnerabilityID": f"TEST-{index:02}", "PkgName": "fixture", "Severity": "LOW"}
                for index in range(30)
            ],
        }))
        self.assertIn("P3 30", result)
        self.assertIn("Showing 25 of 30 findings", result)
        self.assertNotIn("TEST-29", result)


if __name__ == "__main__":
    unittest.main()
