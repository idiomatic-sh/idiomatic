"""Build artifacts and mandatory quality remain independent CI verdicts."""
import os
import subprocess
import sys
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
PRODUCTS = ("ryo", "tastemaker", "asymptote")


def tool(product, identity):
    data = tomllib.loads((ROOT / "projects" / product / "asymptote.toml").read_text())
    return next(item for item in data["tools"] if item["id"] == identity)


@pytest.mark.parametrize("product", PRODUCTS)
def test_compilation_preserves_diagnostics_and_failure_before_following_stages(tmp_path, product):
    command = tool(product, "build")["run"]
    assert command[:2] == ["bash", "-c"]
    fake = 'cargo() { printf "%s\\n" "$*" >> cargo-calls; printf "compiler stdout\\n"; printf "error: exact denied diagnostic\\n" >&2; return 101; }; '
    result = subprocess.run([*command[:2], fake + command[2]], cwd=tmp_path, capture_output=True, text=True, check=False)
    assert result.returncode == 101
    assert (tmp_path / "cargo-calls").read_text().splitlines() == ["check --workspace --all-targets --all-features --locked"]
    diagnostic = (tmp_path / "target/checks/build/compile.log").read_text()
    assert "compiler stdout" in diagnostic
    assert "error: exact denied diagnostic" in diagnostic
    assert not (tmp_path / "target/checks/build/test.log").exists()
    assert not (tmp_path / "target/checks/build/doc.log").exists()


@pytest.mark.parametrize("product", PRODUCTS)
def test_style_failure_has_its_own_mandatory_quality_group(product):
    data = tomllib.loads((ROOT / "projects" / product / "asymptote.toml").read_text())
    build = tool(product, "build")
    quality = tool(product, "cargo-clippy")
    pr_quality = next(item for item in data["tools"] if "pr-clippy" in item["groups"])
    assert "cargo clippy" not in build["run"][2]
    assert "clippy" in quality["groups"]
    assert quality["output"] == "sarif"
    assert "cargo clippy --workspace --all-targets --all-features" in " ".join(quality["run"])
    assert "pr" in pr_quality["groups"]
    assert "cargo clippy" in " ".join(pr_quality["run"])
    workflow = (ROOT / ".github/workflows/check.yml").read_text()
    assert "suite: [clippy, release-clippy, release-hack, release-resolution]" in workflow
    assert 'CHECK_GROUPS: ${{ matrix.suite }}' in workflow
    assert 'CHECK_GROUPS: ${{ matrix.groups }},test-benches,test-bdd' in {line.strip() for line in workflow.splitlines()}
    assert '--groups "$CHECK_GROUPS"' in workflow
    assert "'pr-perf --diff \"origin/$BASE_REF\"' || 'pr-perf-main'" in workflow
    for line in workflow.splitlines():
        if line.lstrip().startswith("run:"):
            assert "github.base_ref" not in line, line
            assert "inputs.product" not in line, line
            assert "matrix.product" not in line, line
            assert "matrix.crate" not in line, line


def test_ci_tests_runs_the_workspace_templates_pytest_line():
    data = tomllib.loads((ROOT / "asymptote.toml").read_text())
    ci_tests = next(item for item in data["tools"] if item["id"] == "ci-tests")
    assert ci_tests["output"] == "junit"
    assert ci_tests["run"] == [
        "python3",
        "ci/scripts/checks/junit_run.py",
        "pytest",
        "--quiet",
        "-p",
        "no:cacheprovider",
        "--import-mode=importlib",
        "-o",
        "pythonpath=.",
        "-o",
        "python_files=*_test.py",
        "-o",
        "python_classes=",
        "-o",
        "norecursedirs=.* __pycache__",
        "ci",
    ]


@pytest.mark.parametrize("status", [0, 101])
def test_bdd_retains_both_streams_and_exit_status(tmp_path, status, monkeypatch):
    data = tomllib.loads((ROOT / "projects/ryo/asymptote.toml").read_text())
    expected = ["cargo", "test", "--workspace", "--locked", "--all-features", "--test", "bdd"]
    output = tmp_path / "target/checks/bdd"
    command = next(item for item in data["tools"] if item["id"] == "test-bdd")["run"]
    cargo = tmp_path / "cargo"
    cargo.write_text(
        "#!/bin/sh\n"
        'printf "%s\\0" "$@" > child-arguments\n'
        'echo "underlying failed scenario"\n'
        'echo "child stderr" >&2\n'
        f"exit {status}\n"
    )
    cargo.chmod(0o755)
    monkeypatch.delenv("CI_PACKAGES", raising=False)
    monkeypatch.setenv("PATH", f"{tmp_path}{os.pathsep}{os.environ['PATH']}")
    script = (ROOT / "projects/ryo" / command[1]).resolve()
    result = subprocess.run([sys.executable, script, *command[2:]], cwd=tmp_path, capture_output=True, text=True)
    assert result.returncode == status
    assert (tmp_path / "child-arguments").read_bytes().split(b"\0")[:-1] == [arg.encode() for arg in expected[1:]]
    assert (output / "stdout.log").read_text() == result.stdout == "underlying failed scenario\n"
    assert (output / "stderr.log").read_text() == result.stderr == "child stderr\n"
    assert (output / "status").read_text() == f"{status}\n"
