import os
import stat
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

from ...fixtures import contract
from ...types import Selection
from . import factory


def test_contract(monkeypatch):
    calls = []

    def run(command, **kwargs):
        calls.append(command)
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    contract.check(factory.new())
    assert calls == [
        ("cargo", "nextest", "run", "--locked", "--all-features", "--no-tests=pass", "-p", "demo", "--fail-fast")
    ]


def test_workspace_and_packages_commands():
    port = factory.new()
    assert port.command(Selection("workspace", (), (), "all"), ()) == (
        "cargo",
        "nextest",
        "run",
        "--workspace",
        "--locked",
        "--all-features",
        "--no-tests=fail",
    )
    assert port.command(Selection("packages", ("ryo-sdk", "ryo-store"), ("ryo-store",), "edit"), ()) == (
        "cargo",
        "nextest",
        "run",
        "--locked",
        "--all-features",
        "--no-tests=pass",
        "-p",
        "ryo-sdk",
        "-p",
        "ryo-store",
    )


COMMAND = [sys.executable, "-m", "ci.cli", "unit_test", "results"]


def _write_exe(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)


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
        [*COMMAND, "workspace", "--workspace", "--locked", "--", "--nocapture"],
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
        [*COMMAND, "workspace", "--workspace"],
        env={**base_env, "FAKE_MODE": "fail"},
        capture_output=True,
        text=True,
        check=False,
    )
    assert failed.returncode == 100
    assert len(ET.fromstring(failed.stdout).findall(".//failure")) == 1

    compile_err = subprocess.run(
        [*COMMAND, "workspace", "--workspace"],
        env={**base_env, "FAKE_MODE": "compile_error"},
        capture_output=True,
        text=True,
        check=False,
    )
    assert compile_err.returncode == 101
    assert compile_err.stdout == ""
    assert "runner stderr" in compile_err.stderr
