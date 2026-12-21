import subprocess
import sys
from pathlib import Path

from ...fixtures import contract
from . import factory

REPO_ROOT = Path(__file__).resolve().parents[9]


def test_contract(capsysbinary):
    contract.check(
        factory.new(),
        lambda: capsysbinary.readouterr().out,
        b'<?xml version="1.0" encoding="UTF-8"?>\n<testsuites name="nextest-run" tests="0" skipped="0" failures="0" errors="0"/>\n',
    )


def test_dry_run_against_real_ryo_workspace_wave_b1_skips_language_adapters(monkeypatch) -> None:
    monkeypatch.setenv("RUSTC_WRAPPER", "")  # Only resolve metadata, as in the root job.
    done = subprocess.run(
        [
            sys.executable,
            "-m",
            "ci.cli",
            "unit_test",
            "affected",
            "--dry-run",
            "--files",
            "projects/ryo/crates/kernel/plan/src/lib.rs",
            "projects/ryo/crates/kernel/programs/src/lib.rs",
            "projects/ryo/crates/engine/src/lib.rs",
            "projects/ryo/crates/workflows/query/src/lib.rs",
        ],
        cwd=REPO_ROOT / "projects/ryo",
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 0, done.stderr
    assert "idiomatic-sh-ryo-plan" in done.stdout
    assert "idiomatic-sh-ryo-engine" in done.stdout
    assert "idiomatic-sh-ryo-query" in done.stdout
    assert "idiomatic-sh-ryo-python" not in done.stdout
    assert "idiomatic-sh-ryo-rust" not in done.stdout
    assert "idiomatic-sh-ryo-typescript" not in done.stdout


def test_junit_flag_emits_valid_empty_xml_on_skip_and_routes_logs_to_stderr(monkeypatch) -> None:
    import xml.etree.ElementTree as ET

    monkeypatch.setenv("RUSTC_WRAPPER", "")  # Only resolve metadata, as in the root job.
    done = subprocess.run(
        [sys.executable, "-m", "ci.cli", "unit_test", "affected", "--junit", "--files", "projects/ryo/README.md"],
        cwd=REPO_ROOT / "projects/ryo",
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 0, done.stderr
    assert "skipping tests" in done.stderr
    assert "skipping tests" not in done.stdout
    root = ET.fromstring(done.stdout)
    assert root.tag == "testsuites"
    assert root.attrib.get("failures") == "0"
    assert root.attrib.get("errors") == "0"
