"""Render a bounded priority list and reject reports missing the expected inventory."""
import argparse
from collections import Counter
from html import escape
import json
from pathlib import Path


PRIORITIES = {"CRITICAL": 0, "HIGH": 1, "MEDIUM": 2, "LOW": 3, "UNKNOWN": 3}


def cell(value):
    return escape(" ".join(str(value).split())).replace("|", "&#124;")[:180]


def summarize(component, report):
    if report.get("SchemaVersion") != 2:
        raise ValueError("Unexpected Trivy report format")
    results = report.get("Results") or []
    if component == "image":
        expected = [result for result in results if result.get("Class") == "os-pkgs"]
    else:
        package_type = {"rust": "cargo", "npm": "npm"}[component]
        expected = [result for result in results if result.get("Type") == package_type]
    inventory = sum(len(result.get("Packages") or []) for result in expected)
    if not inventory:
        raise ValueError(f"Expected {component} package inventory is missing")

    findings = [
        (result["Target"], advisory)
        for result in results
        for advisory in result.get("Vulnerabilities") or []
    ]
    findings.sort(key=lambda entry: (
        PRIORITIES.get(entry[1].get("Severity"), 3),
        not bool(entry[1].get("FixedVersion")),
        entry[1]["VulnerabilityID"],
        entry[1]["PkgName"],
        entry[0],
    ))
    totals = Counter(PRIORITIES.get(advisory.get("Severity"), 3) for _, advisory in findings)
    lines = [
        f"### {component.capitalize()} dependency scan",
        "",
        f"Packages inventoried in scope: {inventory}. Findings by priority: "
        + ", ".join(f"P{priority} {totals[priority]}" for priority in range(4)) + ".",
        "",
    ]
    operating_system = (report.get("Metadata") or {}).get("OS") or {}
    if component == "image" and operating_system.get("EOSL") is True:
        os_name = cell(f"{operating_system['Family']} {operating_system['Name']}")
        lines.extend([f"**P0 lifecycle** {os_name} is past upstream support.", ""])
    if findings:
        lines.extend([
            "| Priority | Severity | Target | Component | Installed | Advisory | Fixed version |",
            "| --- | --- | --- | --- | --- | --- | --- |",
        ])
        for target, advisory in findings[:25]:
            severity = advisory.get("Severity", "UNKNOWN")
            row = (
                f"P{PRIORITIES.get(severity, 3)}", severity, target, advisory["PkgName"],
                advisory.get("InstalledVersion", "Unknown"), advisory["VulnerabilityID"],
                advisory.get("FixedVersion") or "Pending upstream fix",
            )
            lines.append("| " + " | ".join(map(cell, row)) + " |")
        if len(findings) > 25:
            lines.extend(["", f"Showing 25 of {len(findings)} findings. Download the JSON for the full report."])
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("component", choices=("rust", "npm", "image"))
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    try:
        print(summarize(args.component, json.loads(args.report.read_text())), end="")
    except (ValueError, KeyError, TypeError, OSError) as error:
        parser.exit(1, f"Dependency report rejected: {error}\n")
