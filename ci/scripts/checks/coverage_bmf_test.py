"""LLVM summary validation and the per-package coverage command contract."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from ci.scripts.checks.coverage_bmf import report


def summary(lines, regions):
    return {"data": [{"totals": {"lines": {"percent": lines}, "regions": {"percent": regions}}}]}


def test_coverage_accepts_both_endpoints():
    assert report(summary(0, 100), "demo") == {
        "demo": {"line-percent": {"value": 0.0}, "region-percent": {"value": 100.0}}
    }


@pytest.mark.parametrize("bad", [-0.001, 100.001, float("nan"), float("inf"), -float("inf"), True, None, "90"])
def test_invalid_percentages_fail_before_rounding(bad):
    with pytest.raises(ValueError, match="line-percent"):
        report(summary(bad, 80), "demo")
    with pytest.raises(ValueError, match="region-percent"):
        report(summary(80, bad), "demo")


@pytest.fixture
def coverage(tmp_path, monkeypatch):
    cargo = tmp_path / "cargo"
    cargo.write_text(
        """#!/usr/bin/env python3
import os
import sys
from pathlib import Path

print("cargo output")
print("cargo diagnostic", file=sys.stderr)
assert sys.argv[1:-1] == [
    "llvm-cov", "nextest", "-p", "demo-values", "--all-features", "--locked",
    "--json", "--summary-only", "--output-path",
]
path = Path(sys.argv[-1])
assert path.name == "cov.json" and not path.exists()
if "SUMMARY" in os.environ:
    path.write_text(os.environ["SUMMARY"])
sys.exit(int(os.environ["STATUS"]))
"""
    )
    cargo.chmod(0o755)
    monkeypatch.setenv("PATH", str(tmp_path) + os.pathsep + os.environ["PATH"])
    monkeypatch.setenv("CI_PACKAGES", "unrelated")

    def run(contents, status=0):
        monkeypatch.setenv("STATUS", str(status))
        if contents is None:
            monkeypatch.delenv("SUMMARY", raising=False)
        else:
            monkeypatch.setenv("SUMMARY", contents)
        return subprocess.run(
            [
                sys.executable, str(Path(__file__).with_name("coverage_bmf.py")),
                "--package", "demo-values", "--benchmark", "values",
            ],
            text=True,
            capture_output=True,
        )

    return run


def test_only_rounded_bmf_reaches_stdout(coverage):
    result = coverage(json.dumps(summary(91.234, 83.678)))
    assert result.returncode == 0, result.stderr
    assert "cargo output" in result.stderr and "cargo diagnostic" in result.stderr
    assert json.loads(result.stdout) == {
        "values": {"line-percent": {"value": 91.23}, "region-percent": {"value": 83.68}}
    }


@pytest.mark.parametrize("contents", [
    None, "{", "null", '{"data":[]}', '{"data":[{"totals":{"lines":{"percent":50}}}]}',
    json.dumps(summary(99, float("nan"))), json.dumps(summary(101, 55)),
])
def test_missing_or_invalid_report_produces_no_bmf(coverage, contents):
    result = coverage(contents)
    assert result.returncode != 0
    assert not result.stdout
    assert "demo-values:" in result.stderr and "Traceback" not in result.stderr


def test_failed_cargo_cannot_publish_a_valid_report(coverage):
    result = coverage(json.dumps(summary(100, 100)), status=7)
    assert result.returncode != 0
    assert not result.stdout
    assert "exit status 7" in result.stderr and "Traceback" not in result.stderr
