"""Unit tests for `ci/scripts/checks/junit_run.py`."""

from __future__ import annotations

import os
import stat
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

SCRIPT = Path(__file__).with_name("junit_run.py")


def _write_exe(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)


def test_pytest_mode_emits_pure_junit_xml_on_stdout_and_forwards_exit_code(tmp_path: Path) -> None:
    test_file = tmp_path / "sample_test.py"
    test_file.write_text("def test_ok():\n    assert True\n\ndef test_boom():\n    assert 1 == 2\n", encoding="utf-8")

    passing = subprocess.run(
        [sys.executable, str(SCRIPT), "pytest", "--quiet", "-p", "no:cacheprovider", "-k", "test_ok", str(test_file)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert passing.returncode == 0, passing.stderr
    root = ET.fromstring(passing.stdout)
    assert root.tag in ("testsuite", "testsuites")
    assert root.findall(".//failure") == []

    failing = subprocess.run(
        [sys.executable, str(SCRIPT), "pytest", "--quiet", "-p", "no:cacheprovider", str(test_file)],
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


def test_nextest_mode_injects_tool_config_before_dashdash_and_forwards_exit_codes(tmp_path: Path) -> None:
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    args_log = tmp_path / "cargo-args.txt"
    fake_cargo = bin_dir / "cargo"
    _write_exe(
        fake_cargo,
        f"""#!{sys.executable}
import os, sys, tomllib
from pathlib import Path

args = sys.argv[1:]
Path({str(args_log)!r}).write_text("\\n".join(args), encoding="utf-8")
print("noisy runner stdout that must go to stderr")
print("runner stderr", file=sys.stderr)

mode = os.environ["FAKE_MODE"]
if mode == "compile_error":
    sys.exit(101)

idx = args.index("--tool-config-file")
_, cfg_path = args[idx + 1].split(":", 1)
cfg = tomllib.loads(Path(cfg_path).read_text(encoding="utf-8"))
out_dir = Path(cfg["store"]["dir"]) / "ci"
out_dir.mkdir(parents=True, exist_ok=True)
if mode == "pass":
    (out_dir / "junit.xml").write_text('<?xml version="1.0" encoding="UTF-8"?><testsuites tests="1" failures="0" errors="0"/>\\n', encoding="utf-8")
    sys.exit(0)
(out_dir / "junit.xml").write_text(
    '<?xml version="1.0" encoding="UTF-8"?><testsuites tests="1" failures="1" errors="0">'
    '<testsuite name="pkg" tests="1" failures="1" errors="0">'
    '<testcase classname="pkg" name="boom"><failure message="failed">trace</failure></testcase>'
    '</testsuite></testsuites>\\n',
    encoding="utf-8",
)
sys.exit(100)
""",
    )
    base_env = {**os.environ, "PATH": f"{bin_dir}{os.pathsep}{os.environ.get('PATH', '')}"}

    ok = subprocess.run(
        [sys.executable, str(SCRIPT), "nextest", "--workspace", "--locked", "--", "--nocapture"],
        env={**base_env, "FAKE_MODE": "pass"},
        capture_output=True,
        text=True,
        check=False,
    )
    assert ok.returncode == 0
    assert ET.fromstring(ok.stdout).tag == "testsuites"
    assert "noisy runner stdout" in ok.stderr
    assert "noisy runner stdout" not in ok.stdout
    recorded = args_log.read_text(encoding="utf-8").splitlines()
    assert recorded[:4] == ["nextest", "run", "--workspace", "--locked"]
    assert recorded.index("--tool-config-file") < recorded.index("--")

    failed = subprocess.run(
        [sys.executable, str(SCRIPT), "nextest", "--workspace"],
        env={**base_env, "FAKE_MODE": "fail"},
        capture_output=True,
        text=True,
        check=False,
    )
    assert failed.returncode == 100
    assert len(ET.fromstring(failed.stdout).findall(".//failure")) == 1

    compile_err = subprocess.run(
        [sys.executable, str(SCRIPT), "nextest", "--workspace"],
        env={**base_env, "FAKE_MODE": "compile_error"},
        capture_output=True,
        text=True,
        check=False,
    )
    assert compile_err.returncode == 101
    assert compile_err.stdout == ""
    assert "runner stderr" in compile_err.stderr


def test_usage_error_exits_two() -> None:
    done = subprocess.run([sys.executable, str(SCRIPT), "unknown"], capture_output=True, text=True, check=False)
    assert done.returncode == 2
    assert "usage:" in done.stderr
