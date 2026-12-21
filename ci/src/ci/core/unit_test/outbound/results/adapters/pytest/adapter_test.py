import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

from ...fixtures import contract
from . import factory


def test_contract(monkeypatch):
    def run(command, **kwargs):
        assert command[-1] == "-q"
        Path(command[3].split("=", 1)[1]).write_bytes(b"<testsuites/>")
        return subprocess.CompletedProcess(command, 1)

    monkeypatch.setattr(subprocess, "run", run)
    contract.check(factory.new())


COMMAND = [sys.executable, "-m", "ci.cli", "unit_test", "results"]


def test_pytest_mode_emits_pure_junit_xml_on_stdout_and_forwards_exit_code(tmp_path: Path) -> None:
    test_file = tmp_path / "sample_test.py"
    test_file.write_text("def test_ok():\n    assert True\n\ndef test_boom():\n    assert 1 == 2\n", encoding="utf-8")

    passing = subprocess.run(
        [*COMMAND, "python", "--quiet", "-p", "no:cacheprovider", "-k", "test_ok", str(test_file)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert passing.returncode == 0, passing.stderr
    root = ET.fromstring(passing.stdout)
    assert root.tag in ("testsuite", "testsuites")
    assert root.findall(".//failure") == []

    failing = subprocess.run(
        [*COMMAND, "python", "--quiet", "-p", "no:cacheprovider", str(test_file)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert failing.returncode == 1
    root = ET.fromstring(failing.stdout)
    failures = root.findall(".//testcase[failure]")
    assert len(failures) == 1
    assert failures[0].attrib.get("name") == "test_boom"
    assert failures[0].attrib.get("file")


def test_usage_error_exits_two() -> None:
    done = subprocess.run([*COMMAND, "unknown"], capture_output=True, text=True, check=False)
    assert done.returncode == 2
    assert "usage:" in done.stderr
