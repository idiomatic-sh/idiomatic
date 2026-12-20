"""LLVM summary validation and the per-package coverage command contract."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from ci.scripts.checks.coverage_bmf import coverage_target, report


def summary(lines, regions):
    return {"data": [{"totals": {"lines": {"count": 10, "percent": lines}, "regions": {"count": 20, "percent": regions}}}]}


def test_coverage_accepts_both_endpoints():
    assert report(summary(0, 100), "demo") == {
        "demo": {"line-percent": {"value": 0.0}, "region-percent": {"value": 100.0}}
    }


@pytest.mark.parametrize("unit", ["line", "region"])
@pytest.mark.parametrize("count", [0, -1, True, None, "10", 1.5])
def test_invalid_counts_cannot_report_full_coverage(unit, count):
    data = summary(100, 100)
    data["data"][0]["totals"][unit + "s"]["count"] = count
    with pytest.raises(ValueError, match=f"{unit} count"):
        report(data, "demo")


def test_overlapping_runs_isolate_targets_and_reuse_the_package_build(tmp_path, monkeypatch):
    monkeypatch.setenv("CARGO_TARGET_DIR", str(tmp_path))
    monkeypatch.delenv("CARGO_LLVM_COV_TARGET_DIR", raising=False)
    with coverage_target("demo-core") as core, coverage_target("demo-values") as values:
        assert core == tmp_path / "llvm-cov-target" / "demo-core"
        assert values == tmp_path / "llvm-cov-target" / "demo-values"
        with coverage_target("demo-core") as concurrent:
            assert concurrent not in (core, values)
        assert not concurrent.exists()
    with coverage_target("demo-core") as repeat:
        assert repeat == core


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
target = Path(os.environ["CARGO_LLVM_COV_TARGET_DIR"])
assert target == Path(__file__).parent / "shared" / "demo-values"
assert target == Path(os.environ["CARGO_LLVM_COV_BUILD_DIR"])
assert os.environ["RUSTC_WRAPPER"] == "sccache"
if "SUMMARY" in os.environ:
    path.write_text(os.environ["SUMMARY"])
sys.exit(int(os.environ["STATUS"]))
"""
    )
    cargo.chmod(0o755)
    monkeypatch.setenv("PATH", str(tmp_path) + os.pathsep + os.environ["PATH"])
    monkeypatch.setenv("CI_PACKAGES", "unrelated")
    monkeypatch.setenv("RUSTC_WRAPPER", "sccache")
    monkeypatch.setenv("CARGO_LLVM_COV_TARGET_DIR", str(tmp_path / "shared"))
    monkeypatch.setenv("CARGO_LLVM_COV_BUILD_DIR", str(tmp_path / "build"))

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
